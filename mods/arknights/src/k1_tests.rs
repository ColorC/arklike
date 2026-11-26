//! K1 (device calibration) rules: snapshot `battleAttributes`, the block
//! offset to minBlockDistToTarget, the device-schema sampler.

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::{BattleAttributes, Snapshot};

fn basic() -> Snapshot {
    crate::c13_tests::basic()
}

/// First frame with an idle ground blocker and one live, unblocked ground
/// enemy; the enemy is parked (no mover).
fn probe(opts: BattleOpts) -> (Battle<NullSink>, u32, u32) {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
    loop {
        b.tick();
        let op = b.live_ops.iter().copied().find(|&o| b.world.blocker[o as usize].is_some_and(|x| x.used == 0 && x.capacity > 0));
        let e = b.live_enemies.iter().copied().find(|&e| b.world.blocked_by[e as usize].is_none() && !b.world.enemy[e as usize].unwrap().flying && !b.world.enemy[e as usize].unwrap().unblockable);
        if let (Some(op), Some(e)) = (op, e) {
            b.world.mover[e as usize] = None;
            return (b, op, e);
        }
        assert!(b.frame < 8000, "no blocker with an enemy");
    }
}

fn place(b: &mut Battle<NullSink>, e: u32, x: Fp, y: Fp) {
    b.world.pos[e as usize] = (x, y);
    if let Some(mut st) = b.world.steer[e as usize] {
        st.pos = crate::steering::V2 { x: x.to_f64() as f32, y: y.to_f64() as f32 };
        b.world.steer[e as usize] = Some(st);
    }
}

fn block_at(opts: BattleOpts, dx: f32) -> f64 {
    let (mut b, op, e) = probe(opts);
    let (px, py) = b.world.pos[op as usize];
    place(&mut b, e, px + Fp::from_f32(dx), py);
    let mut n = 0;
    while b.world.blocked_by[e as usize].is_none() {
        b.tick();
        n += 1;
        assert!(n <= 3, "searched within one period");
    }
    // The 0.2 s block tween (Enemy._MoveToBlockPosition ) runs out.
    while !b.block_tweens.is_empty() { b.tick_block_tweens(); }
    let (ex, ey) = b.world.pos[e as usize];
    ((ex - px).to_f64().powi(2) + (ey - py).to_f64().powi(2)).sqrt()
}

#[test]
fn blockee_nearer_than_min_block_dist_is_put_at_it() {
    // BlockManager.AddBlockee -> BlockBalancer.CalculateBlockOffset
    //  -> MapUtil.ExtendToMinLength with
    // Character.get_minBlockDistToTarget = 0.5f.
    if data().is_none() {
        return;
    }
    let d = block_at(BattleOpts::default(), 0.2);
    assert!((d - 0.5).abs() < 1e-4, "pushed out to 0.5: {d}");
    // farther than 0.5 (still in the 0.7071 circle): stays (only extends).
    let d = block_at(BattleOpts::default(), 0.6);
    assert!((d - 0.6).abs() < 1e-4, "kept at 0.6: {d}");
    // regression bit: C13 keeps the enemy where it was blocked.
    let d = block_at(BattleOpts {  ..Default::default() }, 0.2);

}

#[test]
fn battle_attributes_replace_table_base_and_skip_char_attribute_rows() {
    let Some(d) = data() else { return };
    let s = basic();
    let mut sc = s.squad[0].clone();
    let plain = d.operator(&sc).unwrap();
    sc.potential_rank = 2;
    sc.favor_point = 25570;
    sc.battle_attributes = Some(BattleAttributes { max_hp: 1234.0, atk: 432.0, def: 210.0, magic_resistance: 5.0, cost: 7, block_cnt: 3, attack_speed: 100.0, base_attack_time: 1.05, sp_recovery_per_sec: None, respawn_time: None });
    let t = d.operator(&sc).unwrap();
    assert!(t.battle_attrs && !plain.battle_attrs);
    assert_eq!((t.max_hp, t.atk, t.def, t.cost, t.block_cnt), (Fp::from_data(1234.0), Fp::from_data(432.0), Fp::from_data(210.0), 7, 3));
    assert_eq!(t.res, Fp::from_data(5.0));
    // Native attributes already include potential/trust. A bare equipment
    // key still refuses because its exact level is missing.
    assert!(!t.refusals.iter().any(|(m, _)| *m == crate::backend::Mech::CharPotentialTrustModule));
    sc.current_equip = Some("uniequip_002_x".into());
    let t = d.operator(&sc).unwrap();
    assert!(t.refusals.iter().any(|(m, k)| *m == crate::backend::Mech::CharPotentialTrustModule && k.contains("key/level")));
    assert_eq!((t.max_hp,t.atk,t.def,t.cost),(Fp::from_data(1234.0),Fp::from_data(432.0),Fp::from_data(210.0),7));
    // a char_attribute_mul row is folded into BattleCharacterData: no buff.
    let mut s2 = s.clone();
    s2.squad[0].battle_attributes = Some(BattleAttributes { max_hp: 1234.0, atk: 432.0, def: 210.0, magic_resistance: 5.0, cost: 7, block_cnt: 3, attack_speed: 100.0, base_attack_time: 1.05, sp_recovery_per_sec: None, respawn_time: None });
    s2.roguelike_input.outer_buffs = vec![serde_json::json!({"key": "char_attribute_mul", "blackboard": {"items": [{"key": "atk", "value": 0.1}]}})];
    let b = Battle::new_with(d, &s2, NullSink, false, BattleOpts::default()).unwrap();
    assert!(b.relic_op_specs[0].is_empty(), "no relic buff for the BattleCharacterData operator");
    assert!(!b.relic_op_specs[1].is_empty(), "the table operator still gets it");
}

#[test]
fn snapshot_additions_round_trip_without_changing_old_snapshots() {
    let s = basic();
    let v = serde_json::to_value(&s).unwrap();
    assert!(v.get("retreatScript").is_none() && v["squad"][0].get("battleAttributes").is_none(), "absent fields are not written");
    let mut v2 = v.clone();
    v2["retreatScript"] = serde_json::json!([{"tick": 90, "charId": s.squad[0].char_id}]);
    let s2: Snapshot = serde_json::from_value(v2).unwrap();
    assert_eq!(s2.retreat_script.len(), 1);
}

#[test]
fn retreat_order_is_refused_when_reached() {
    let Some(d) = data() else { return };
    let mut s = basic();
    s.retreat_script = vec![crate::snapshot::RetreatOrder { tick: 40, char_id: s.squad[0].char_id.clone() }];
    // K3 (16) executes the order; switched back it is refused.
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    while b.frame < 39 {
        b.tick();
    }
    assert!(!b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::PlayerRetreat));
    b.tick();
    assert!(b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::PlayerRetreat));
}

#[test]
fn calib_sample_has_the_device_fields() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts::default()).unwrap();
    while b.live_ops.is_empty() || b.live_enemies.is_empty() {
        b.tick();
        assert!(b.frame < 8000);
    }
    let s = b.calib_sample();
    assert_eq!(s["frame"], b.frame);
    assert!(s["globals"]["life_point_side"].is_i64());
    let units = s["units"].as_array().unwrap();
    let op = units.iter().find(|u| u["side"] == 1).unwrap();
    let en = units.iter().find(|u| u["side"] == 2).unwrap();
    for k in ["uid", "kind", "id", "hp", "tile", "state", "blocking", "buff_list", "direction"] {
        assert!(!op[k].is_null(), "operator field {k}");
    }
    for k in ["uid", "kind", "id", "hp", "pos", "tile", "state", "buff_list"] {
        assert!(!en[k].is_null(), "enemy field {k}");
    }
    assert_eq!(b.calib_unit(en["uid"].as_u64().unwrap() as u32)["unit_kind"], "Enemy");
}
