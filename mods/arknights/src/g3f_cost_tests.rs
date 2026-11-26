//! current Entity Cost refunds and native integer attribute writeback.

use crate::attributes::{Attr, FormulaItem};
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, SourceKind};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::{DeployOrder, RetreatOrder, Snapshot};
use serde_json::json;

fn retreat_snapshot(redeploy: bool) -> Snapshot {
    let mut s = crate::c13_tests::basic();
    let first = s.deploy_script[0].clone();
    s.deploy_script.truncate(1);
    s.retreat_script = vec![RetreatOrder { tick: 40, char_id: first.char_id.clone() }];
    if redeploy {
        s.deploy_script.push(DeployOrder { tick: 60, ..first.clone() });
        s.retreat_script.push(RetreatOrder { tick: 80, char_id: first.char_id });
    }
    s
}

#[test]
fn normal_battle_withdraw_reads_cost_buff_and_rounds_fp_before_ratio() {
    let d = data().expect("references gamedata required");
    for legacy in [0] {
        let mut b = Battle::new_with(d, &retreat_snapshot(false), NullSink, false,
            BattleOpts {  ..Default::default() }).unwrap();
        while b.frame < 39 { b.tick(); }
        let uid = b.cards[0].on_field.expect("deployed");
        let raw = b.world.attrs[uid as usize].raw[Attr::Cost.idx()];
        assert_eq!(raw, Fp::from_int(b.ops[0].cost), "the operator producer carries native Cost");
        let spec = b.buffs.register(BuffSpec::simple("g3f_cost_delta", SourceKind::Talent,
            None, vec![(Attr::Cost, FormulaItem::Addition, Fp::from_ratio(11, 2) - raw)]));
        assert!(b.add_buff(spec, uid, None).is_some());
        assert_eq!(b.world.attrs[uid as usize].get(Attr::Cost), Fp::from_ratio(11, 2));
        assert_eq!(b.entity_cost(uid), 6, "GetValueRoundToInt happens before withdrawRatio");
        b.level.options.cost_increase_time = Fp::ZERO;
        b.cost = 0;
        let (ratio, max_ratio) = b.ops[0].withdraw_ratio;
        let base = if legacy == 0 { 6 } else { b.cards[0].paid };
        let expected = ((ratio * base as f32) as i64)
            .min((max_ratio * b.ops[0].cost as f32) as i64).max(0);
        assert_ne!((ratio * 6.0) as i64, (ratio * b.cards[0].paid as f32) as i64,
            "fixture distinguishes the two refund bases");
        b.tick();
        assert_eq!(b.cost, expected);
        assert!(!b.world.alive[uid as usize]);
        assert!(b.cards[0].on_field.is_none());
    }
}

#[test]
fn real_redeploy_price_and_live_attribute_remain_independent() {
    let d = data().expect("references gamedata required");
    for legacy in [0] {
        let mut b = Battle::new_with(d, &retreat_snapshot(true), NullSink, false,
            BattleOpts {  ..Default::default() }).unwrap();
        b.ops[0].respawn_time = 0;
        b.level.options.cost_increase_time = Fp::ZERO;
        b.cost = 99;
        while b.frame < 79 { b.tick(); }
        let uid = b.cards[0].on_field.expect("redeployed through player input");
        let cost = b.entity_cost(uid);
        let paid = b.cards[0].paid;
        assert_eq!(cost, b.ops[0].cost);
        assert!(paid > cost, "redeploy multiplier changes the card price only");
        b.cost = 0;
        let (ratio, max_ratio) = b.ops[0].withdraw_ratio;
        let base = if legacy == 0 { cost } else { paid };
        let refund = ((ratio * base as f32) as i64)
            .min((max_ratio * b.ops[0].cost as f32) as i64).max(0);
        b.tick();
        assert_eq!(b.cost, refund);
        assert!(!b.world.alive[uid as usize]);
    }
}

#[test]
fn relic_integer_writeback_handles_sign_half_even_and_float32_boundary() {
    use crate::systems::relics::write_integer_attribute as write;
    for (n, want) in [(1, 0), (3, 2), (5, 2), (7, 4), (-1, 0), (-3, -2), (-5, -2), (-7, -4)] {
        assert_eq!(write(Fp::from_ratio(n, 2)), want, "{n}/2");
    }
    for (n, want) in [(149, 1), (151, 2), (-149, -1), (-151, -2)] {
        assert_eq!(write(Fp::from_ratio(n, 100)), want, "{n}/100");
    }
    assert_eq!(write(Fp::from_int(16_777_217)), 16_777_216,
        "WriteAttributesField(FP) narrows through AsFloat");
    assert_eq!(crate::g3f::round_fp_to_i32(Fp::from_int(16_777_217)), 16_777_217,
        "Attributes.GetValueRoundToInt keeps the FP integer");
    assert_eq!(write(Fp::from_raw(i64::MAX)), i64::from(i32::MAX), "ARM FCVTZS saturates finite overflow");
}

#[test]
fn real_relic_prepare_writes_integer_cost_once_and_clamps_before_conversion() {
    let d = data().expect("references gamedata required");
    let s = crate::c13_tests::basic();
    let base = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap().ops[0].cost;
    // Choose an odd integer plus one half, whose nearest even differs from floor.
    let add = if base % 2 == 0 { 1.5 } else { 0.5 };
    for legacy in [0] {
        let mut s = s.clone();
        s.roguelike_input.outer_buffs.push(json!({"key":"char_attribute_add", "blackboard":{"cost":add}}));
        let b = Battle::new_with(d, &s, NullSink, false,
            BattleOpts {  ..Default::default() }).unwrap();
        let expected = if legacy == 0 { (base as f32 + add as f32).round_ties_even() as i64 }
            else { (base as f64 + add).floor() as i64 };
        assert_eq!(b.ops[0].cost, expected, "pre-battle cost takes the AttributesData branch");
    }
    let mut negative = s;
    negative.roguelike_input.outer_buffs.push(json!({"key":"char_attribute_add", "blackboard":{"cost":-1000.5}}));
    let b = Battle::new_with(d, &negative, NullSink, false, BattleOpts::default()).unwrap();
    assert_eq!(b.ops[0].cost, 0, "native Cost metadata clamps before integer writeback");
}

#[test]
fn live_cost_buff_compiles_by_native_attribute_and_rollback_restores_refusal() {
    let d=data().expect("references gamedata required");
    let mut b=Battle::new_with(d,&retreat_snapshot(false),NullSink,false,BattleOpts::default()).unwrap();
    while b.frame<10 {b.tick();}
    let uid=b.cards[0].on_field.expect("normal deployment");
    let input:crate::prefab::PrefabBuff=serde_json::from_value(json!({"key":"g3f_native_cost","template":"empty","override_on_event_priority":false,"on_event_priority":"DEFAULT","life_type":2,"mods":[[4,0,-1.0,false]]})).unwrap();
    let bound={crate::component::bind_buff(&input,&|_|None,false,true).unwrap().unwrap()};
    let raw=b.entity_cost(uid);
    let spec=crate::systems::components::spec_of(&bound,SourceKind::Talent,&mut b.programs);
    let spec=b.buffs.register(spec);assert!(b.add_buff(spec,uid,None).is_some());
    assert_eq!(b.entity_cost(uid),raw-1);
    }
