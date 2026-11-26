//! C53 (literal class 2, attack-count conditions): a fan row carrying its template body inline
//! (`eventToActions`, fan_buff.rs) on an operator, run by the operator's ON_OUTPUT_ATK_OR_HEAL
//! (Entity.OnOutputAttackOrHeal: buffs, then the SpController) and FilterByTargetSPType
//! , the parts rogue_3_SPChain[trigger_Attack] is made of.
use crate::c10o_tests::{data, top, B};
use crate::fp::Fp;
use crate::world::Uid;
use serde_json::{json, Value};

/// A buff_table row (INFINITY) with an inline body and blackboard.
pub(crate) fn inline_row(key: &str, body: Value, board: &[(&str, f64)]) -> Value {
    json!({"attributes": {"abnormalAntis": null, "abnormalComboImmunes": null, "abnormalCombos": null, "abnormalFlags": null, "abnormalImmunes": null, "attributeModifiers": []},
        "audioSignal": null, "blackboard": board.iter().map(|(k, v)| json!({"key": k, "value": v, "valueStr": null})).collect::<Vec<_>>(),
        "buffKey": key, "clearAllStackCntWhenTimeUp": false, "disableOverride": false, "durationKey": null, "enableInitDirectionFromSource": false,
        "firstTriggerInterval": -1.0, "independentCharacterSource": false, "isDamageMissable": false, "isDurableBuff": false, "isFreezable": false,
        "isGroundBoundable": false, "isLevitatable": false, "isSilenceable": false, "isStunnable": false, "lifeTime": 0.0, "lifeTimeType": 2,
        "loadFromDB": false, "maxStackCnt": 1, "maxValidStackCnt": -1, "onEventPriority": 0, "overrideEffectKey": null, "overrideKey": null,
        "overrideOnEventPriority": false, "overrideType": 0, "priority": -1, "priorityBBKeys": [], "refreshRemainingTimeWhenStackMax": false,
        "remainingTimeKey": null, "statusResistable": -254, "stripBlackboardParamsWithBuffKey": false, "takeSnapshotWhenExtend": false,
        "templateKey": null, "triggerCnt": 0, "triggerInterval": -1.0, "triggerLifeType": 0, "waitFirstTriggerInterval": true,
        "eventToActions": body})
}

/// A graph of content/limbus/design/operator_graphs.json (what the generator writes into the row).
pub(crate) fn design_graph(name: &str) -> Value {
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(crate::repo_root().join("content/limbus/design/operator_graphs.json")).unwrap()).unwrap();
    assert_eq!(doc["graphs"][name]["status"], "ok", "{name}");
    doc["graphs"][name]["eventToActions"].clone()
}

/// acc077 简历续页「攻击回复类技能每第4次攻击额外回复1点技力」: graph every_nth_attack_sp -- SPChain's
/// ON_BUFF_START gate, then a BlackboardAdd / FilterByExecuteBlackboardValue / ModifyBlackboard counter
/// and ModifySp.
fn every_fourth_attack_row() -> Value {
    inline_row("c53_every_fourth", design_graph("every_nth_attack_sp"), &[("cnt", 0.0), ("need", 4.0), ("sp", 1.0)])
}

fn battle(id: &str, skill: usize, row: Value) -> B {
    let d = data().expect("local gamedata");
    let mut s: crate::snapshot::Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000,
        "operatorBuffs": [{"char": id, "buffs": [row]}]
    })).unwrap();
    s.squad = vec![top(d, id, skill)];
    let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let b: B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    b
}

fn live(b: &B, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

/// Swire skill 2 (attack recovery, 45 SP; her talent gives no SP): the SP gained per attack runs
/// 1 1 1 2 1 1 1 2 -- the row's ModifySp lands in the same OnOutputAttackOrHeal as the native +1.
#[test]
fn inline_row_counts_attacks_and_adds_sp_every_fourth() {
    if data().is_none() {
        return;
    }
    let mut b = battle("char_308_swire", 1, every_fourth_attack_row());
    let mut gains = Vec::new();
    for _ in 0..36000 {
        let Some(u) = b.cards[0].on_field else { b.tick(); continue };
        let mut k = b.skill_state(u).unwrap();
        if k.sp > Fp::from_int(10) {
            k.sp = Fp::ZERO;
            b.set_skill_state(u, k);
        }
        let pre = b.skill_state(u).unwrap().sp;
        b.tick();
        if !b.world.alive[u as usize] || b.cards[0].on_field != Some(u) {
            break;
        }
        let post = b.skill_state(u).unwrap().sp;
        if post > pre {
            assert!(live(&b, u, "c53_every_fourth"));
            gains.push((post - pre).to_f64().round() as i64);
        }
        if gains.len() >= 12 {
            break;
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    println!("C53_GAINS {gains:?}");
    assert_eq!(gains, vec![1, 1, 1, 2, 1, 1, 1, 2, 1, 1, 1, 2]);
}

/// Texas's skill recovers with time: the row finishes on start (FilterByTargetSPType false -> IfNot ->
/// FinishBuff), so nothing counts.
#[test]
fn inline_row_finishes_on_a_time_recovery_skill() {
    if data().is_none() {
        return;
    }
    let mut b = battle("char_102_texas", 0, every_fourth_attack_row());
    let mut seen = false;
    for _ in 0..3000 {
        b.tick();
        if let Some(u) = b.cards[0].on_field {
            seen = true;
            assert!(!live(&b, u, "c53_every_fourth"), "row still live on a time-recovery skill");
        }
    }
    assert!(seen && b.refused.is_empty(), "{:?}", b.refused);
}

/// The first damage tick of Texas on the first enemy, with and without `row`: (hp drop, enemy magic res).
fn first_drop(row: Option<Value>) -> (f64, f64) {
    let d = data().expect("local gamedata");
    let id = "char_102_texas";
    let mut s: crate::snapshot::Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000,
        "operatorBuffs": match row { Some(r) => json!([{"char": id, "buffs": [r]}]), None => json!([]) }
    })).unwrap();
    s.squad = vec![top(d, id, 0)];
    let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b: B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    for _ in 0..36000 {
        let before: Vec<(Uid, Fp)> = b.live_enemies.iter().map(|&u| (u, b.world.hp[u as usize])).collect();
        b.tick();
        for (u, hp) in before {
            let now = b.world.hp[u as usize];
            if now < hp {
                let res = b.world.attrs[u as usize].get(crate::attributes::Attr::MagicResistance).to_f64();
                assert!(b.refused.is_empty(), "{:?}", b.refused);
                return ((hp - now).to_f64(), res);
            }
        }
    }
    panic!("no hit");
}

/// acc001 纠缠捆束「造成伤害时，额外造成50点法术伤害」: graph extra_magic_damage_fixed (value 50); the first
/// hit loses exactly 50 x (1 - res/100) more hp, and the extra (sourceless) damage does not trigger itself.
#[test]
fn extra_fixed_magic_damage_on_each_damage() {
    if data().is_none() {
        return;
    }
    let (base, res) = first_drop(None);
    let (with, _) = first_drop(Some(inline_row("c53_extra_magic", design_graph("extra_magic_damage_fixed"), &[("value", 50.0)])));
    println!("C53_EXTRA base {base} with {with} res {res}");
    let want = (50.0 * (1.0 - res / 100.0)).max(50.0 * 0.05);
    assert!((with - base - want).abs() < 0.01, "extra {} want {want}", with - base);
}

/// The operator's real attack interval: BASE_ATTACK_TIME x 100 / clamp(ATTACK_SPEED, 10, 600)
/// (BattleFormula.CalculateAttackInterval ).
fn real_interval(b: &B, u: Uid) -> f64 {
    let a = &b.world.attrs[u as usize];
    let bat = a.get(crate::attributes::Attr::BaseAttackTime).to_f64();
    let aspd = a.get(crate::attributes::Attr::AttackSpeed).to_f64().clamp(10.0, 600.0);
    bat * 100.0 / aspd
}

/// The first damage tick of `id` on the first enemy with and without `row`, and the operator's real
/// interval at that tick: (drop without, drop with, interval).
fn first_drops(id: &str, row: Value) -> (f64, f64, f64) {
    let one = |row: Option<Value>| -> (f64, f64) {
        let d = data().expect("local gamedata");
        let mut s: crate::snapshot::Snapshot = serde_json::from_value(json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
            "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_1", "seed": 1}},
            "squad": [], "deployScript": [], "maxTicks": 36000,
            "operatorBuffs": match row { Some(r) => json!([{"char": id, "buffs": [r]}]), None => json!([]) }
        })).unwrap();
        s.squad = vec![top(d, id, 0)];
        // enemies x100 max hp: no hit is cut short by a kill
        s.roguelike_input.outer_buffs = vec![json!({"key": "enemy_attribute_mul", "blackboard": [{"key": "max_hp", "value": 99.0, "valueStr": null}]})];
        let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
        let mut b: B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        for _ in 0..36000 {
            let before: Vec<(Uid, Fp)> = b.live_enemies.iter().map(|&u| (u, b.world.hp[u as usize])).collect();
            b.tick();
            assert!(b.refused.is_empty(), "{:?}", b.refused);
            for (u, hp) in before {
                let now = b.world.hp[u as usize];
                if now < hp {
                    let op = b.cards[0].on_field.expect("operator on field");
                    return ((hp - now).to_f64(), real_interval(&b, op));
                }
            }
        }
        panic!("no hit");
    };
    let (base, _) = one(None);
    let (with, itv) = one(Some(row));
    (base, with, itv)
}

fn interval_damage_row() -> Value {
    inline_row("p1_interval_damage", design_graph("attack_damage_by_interval"),
        &[("k_min_aspd", 10.0), ("k_max_aspd", 600.0), ("k10", 10.0), ("k1", 1.0), ("max_scale", 1.5)])
}

/// acc055 磨破的衣袖「每次攻击的伤害+（10%×实际攻击间隔秒数），最多+50%」: graph
/// attack_damage_by_interval: the first hit of Texas (1.0 s) and of Lava (a slower caster) is
/// x clamp(1 + 0.1 x real interval, 1, 1.5) of the same hit without the row.
#[test]
fn attack_damage_scales_with_the_real_interval() {
    if data().is_none() {
        return;
    }
    for id in ["char_102_texas", "char_121_lava"] {
        let (base, with, itv) = first_drops(id, interval_damage_row());
        let want = (1.0 + 0.1 * itv).clamp(1.0, 1.5);
        println!("P1_INTERVAL_DAMAGE {id} base {base} with {with} interval {itv} want x{want}");
        assert!(itv > 0.5, "{id} interval {itv}");
        assert!((with / base - want).abs() < 0.01, "{id}: x{} want x{want}", with / base);
    }
}

/// acc031 E型次元短剑「实际攻击间隔不低于2秒时，攻击力+20%」: graph
/// atk_up_when_attack_interval_at_least on a per-frame trigger clock: an operator whose real interval
/// is at least 2 s (Lava) has +20% attack two frames after deploying, a faster one (Texas) none.
#[test]
fn attack_up_only_while_the_real_interval_is_at_least_two_seconds() {
    if data().is_none() {
        return;
    }
    let row = |key: &str| {
        let mut r = inline_row(key, design_graph("atk_up_when_attack_interval_at_least"),
            &[("k_min_aspd", 10.0), ("k_max_aspd", 600.0), ("k100", 100.0), ("min_interval", 2.0), ("atk_on", 0.2), ("atk_off", 0.0)]);
        for (k, v) in design_graph_doc("atk_up_when_attack_interval_at_least")["trigger"].as_object().unwrap() {
            r[k] = v.clone();
        }
        r
    };
    for (id, slow) in [("char_121_lava", true), ("char_102_texas", false)] {
        let atk = |with: bool| -> (f64, f64) {
            let mut b = battle(id, 0, if with { row("p1_interval_atk") } else { inline_row("p1_none", json!({}), &[]) });
            for _ in 0..9000 {
                b.tick();
                if let Some(u) = b.cards[0].on_field {
                    b.tick();
                    b.tick();
                    return (b.world.attrs[u as usize].get(crate::attributes::Attr::Atk).to_f64(), real_interval(&b, u));
                }
            }
            panic!("{id} never deployed");
        };
        let (a0, itv) = atk(false);
        let (a1, _) = atk(true);
        println!("P1_INTERVAL_ATK {id} interval {itv} atk {a0} -> {a1}");
        assert_eq!(itv >= 2.0, slow, "{id} interval {itv}");
        let want = if slow { a0 * 1.2 } else { a0 };
        assert!((a1 - want).abs() < 1.0, "{id}: {a1} want {want}");
    }
}

pub(crate) fn design_graph_doc(name: &str) -> Value {
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(crate::repo_root().join("content/limbus/design/operator_graphs.json")).unwrap()).unwrap();
    doc["graphs"][name].clone()
}


/// Every output damage tick of the operator (tick, enemy, hp drop) and the tick it first took damage.
fn output_trace(id: &str, row: Option<Value>) -> (Vec<(u32, Uid, f64)>, Option<u32>) {
    output_trace_with(id, row.map(|r| json!([{"char": id, "buffs": [r]}])).unwrap_or(json!([])))
}

fn output_trace_with(id: &str, operator_buffs: Value) -> (Vec<(u32, Uid, f64)>, Option<u32>) {
    let d = data().expect("local gamedata");
    let mut s: crate::snapshot::Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000,
        "operatorBuffs": operator_buffs
    })).unwrap();
    s.squad = vec![top(d, id, 0)];
    s.roguelike_input.outer_buffs = vec![json!({"key": "enemy_attribute_mul", "blackboard": [{"key": "max_hp", "value": 99.0, "valueStr": null}]})];
    let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b: B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    let (mut out, mut taken) = (Vec::new(), None);
    for t in 0..4000u32 {
        let before: Vec<(Uid, Fp)> = b.live_enemies.iter().map(|&u| (u, b.world.hp[u as usize])).collect();
        let op = b.cards[0].on_field;
        let op_hp = op.map(|u| b.world.hp[u as usize]);
        b.tick();
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        if let (Some(u), Some(h)) = (op, op_hp) {
            if taken.is_none() && b.world.hp[u as usize] < h {
                taken = Some(t);
            }
        }
        for (u, hp) in before {
            if b.world.hp[u as usize] < hp {
                out.push((t, u, (hp - b.world.hp[u as usize]).to_f64()));
            }
        }
    }
    (out, taken)
}

/// acc044 口袋助记卡「受到攻击后，下一次攻击造成的伤害+25%（每3秒1次）」: graph next_attack_up_after_hit.
/// Up to the first hit after Texas first takes damage the run matches the run without the row; that hit is
/// x1.25 of the same hit there.
#[test]
fn next_attack_after_being_hit_is_up() {
    if data().is_none() {
        return;
    }
    let id = "char_102_texas";
    let (o0, t0) = output_trace(id, None);
    let (o1, t1) = output_trace(id, Some(inline_row("p1_next_attack", design_graph("next_attack_up_after_hit"), &[("armed", 0.0), ("scale", 1.25)])));
    let t = t1.expect("Texas never took damage");
    assert_eq!(t0, Some(t));
    let i = o1.iter().position(|o| o.0 > t).expect("no attack after the hit");
    println!("P1_NEXT_ATTACK taken {t} first boosted {:?} base {:?}", o1[i], o0.get(i));
    assert_eq!(o0[..i], o1[..i]);
    assert_eq!((o0[i].0, o0[i].1), (o1[i].0, o1[i].1));
    assert!((o1[i].2 / o0[i].2 - 1.25).abs() < 0.01, "x{}", o1[i].2 / o0[i].2);
}

/// acc068 单点打击逻辑电路「连续攻击同一目标时每次伤害+8%（最多+40%，换目标清空）」: the original
/// BuffWhenCastOnSameTarget (operator_buffs.rs) with graph attack_damage_stack (STACK, 5 layers, 0.08 a layer)
/// for the same target and graph finish_buffs_by_key (instant) to clear it on a switch. Cast after cast Lava's
/// damage goes x1.00, x1.08, x1.16,... on one target (its first cast is a switch: no layer), capped at x1.40,
/// back to x1.00 on a new target, unchanged after a cast of several targets.
#[test]
fn same_target_casts_stack_damage() {
    if data().is_none() {
        return;
    }
    let id = "char_121_lava";
    let mut stack = inline_row("rogue_limbus_p1_same_stack", design_graph("attack_damage_stack"), &[("damage_scale", 0.08)]);
    stack["overrideType"] = json!(1);
    stack["maxStackCnt"] = json!(5);
    let mut clear = inline_row("p1_same_switch", design_graph("finish_buffs_by_key"), &[]);
    clear["lifeTimeType"] = json!(0);
    clear["blackboard"] = json!([{"key": "buff_key", "value": 0.0, "valueStr": "rogue_limbus_p1_same_stack"}]);
    let ability = json!({"class": "BuffWhenCastOnSameTarget", "buffsWhenCastOnSameTarget": [stack], "buffsWhenSwitchTarget": [clear]});
    let (o0, _) = output_trace_with(id, json!([]));
    let (o1, _) = output_trace_with(id, json!([{"char": id, "buffs": [], "abilities": [ability]}]));
    // one ratio per cast tick (a splash hits several enemies in the cast's tick, all at the owner's scale); drops
    // of an enemy leaving the map (its whole hp) are skipped
    let mut ratios: Vec<(u32, f64)> = Vec::new();
    for (a, b) in o0.iter().zip(&o1) {
        assert_eq!((a.0, a.1), (b.0, b.1), "the runs part at {a:?} / {b:?}");
        if a.2 > 5000.0 || ratios.last().is_some_and(|r| r.0 == a.0) {
            continue;
        }
        ratios.push((a.0, b.2 / a.2));
    }
    println!("P1_SAME_TARGET {ratios:?}");
    assert!(ratios.len() >= 6 && (ratios[0].1 - 1.0).abs() < 0.01, "{ratios:?}");
    let mut grew = 0;
    for w in ratios.windows(2) {
        let (prev, now) = (w[0].1, w[1].1);
        let up = (prev + 0.08).min(1.40);
        // up a layer (same target), back to none (switch) or unchanged (a cast of more than one target: the
        // native returns without adding buffs)
        assert!((now - up).abs() < 0.01 || (now - 1.0).abs() < 0.01 || (now - prev).abs() < 0.01, "{prev} -> {now}: {ratios:?}");
        assert!(now < 1.41, "{ratios:?}");
        if (now - up).abs() < 0.01 && now > 1.0 {
            grew += 1;
        }
    }
    assert!(grew >= 2, "{ratios:?}");
}
