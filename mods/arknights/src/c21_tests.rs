//! C21: the run-time blackboard (writer nodes BlackboardAdd /
//! ModifyBlackboard / AssignValueToBB / CalculateBlackboardValueViaParams,
//! run-time FilterByBlackboardValue, CreateBuff copy, compile-time read

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{BbRef, Cmp, Op, Role};
use crate::systems::nodes::Ctx;
use serde_json::json;

const SAMI_2_1: &str = "Obt/Roguelike/RO3/level_rogue3_2-1";

fn node(class: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut v = fields;
    v["$type"] = json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
    v
}

/// Compile one ON_BUFF_START list inside a family writing `keys`; the probe
/// blackboard has cnt 2 and step 3.
fn compile_rt(_unused_config: u32, keys: &[&str], acts: Vec<serde_json::Value>) -> Result<crate::nodes::Graph, String> {

    let body = json!({ "eventToActions": { "ON_BUFF_START": acts } });
    let bb = |k: &str| match k {
        "cnt" => Some(2.0),
        "step" => Some(3.0),
        _ => None,
    };
    crate::nodes::with_rt_keys(keys, || crate::nodes::compile("c21_test", &body, &bb, &|k| (k == "key_name").then(|| "cnt".to_string())))
}

fn battle(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(SAMI_2_1, "rogue_3"), NullSink, false, BattleOpts {  ..Default::default() }).unwrap())
}

#[test]
fn writer_nodes_compile_in_current_runtime() {
    let add = node("BlackboardAdd", json!({"_blackboardKey": "cnt", "_blackboardKeyFromBb": null, "_addition": 1, "_additionKey": "step", "_isFloat": false, "_outputKey": null, "_maxKey": null}));
    let g = compile_rt(0, &["cnt"], vec![add.clone()]).unwrap();
    // The written key is a family slot; `step` is not written: bound.
    assert_eq!(g.events[0].1[0], Op::BbAdd { key: BbRef::Rt(0), add: Some(BbRef::Lit(Some(3.0))), addition: 1, max: None, out: 0, float: false });
    // A write outside the family refuses (the scan names every written key).
    assert!(compile_rt(0, &["other"], vec![add]).unwrap_err().contains("not a run-time blackboard key"));
    let m = node("ModifyBlackboard", json!({"_blackboardKeys": "cnt", "_fromBlackboardKeys": "step", "_value": 1.0, "_addBasedOriginValue": true, "_checkFromBlackboardValue": false}));
    assert_eq!(compile_rt(0, &["cnt"], vec![m]).unwrap().events[0].1[0], Op::BbModify { key: 0, from: Some(BbRef::Lit(Some(3.0))), value: 1.0, add_based: true, check_from: false });
    let a = node("AssignValueToBB", json!({"_blackboardKey": "cnt", "_value": 1.0, "_copyFromKey": null, "_assignString": false}));
    assert_eq!(compile_rt(0, &["cnt"], vec![a]).unwrap().events[0].1[0], Op::BbAssign { key: 0, copy: None, value: 1.0 });
    let s = node("AssignValueToBB", json!({"_blackboardKey": "cnt", "_value": 1.0, "_copyFromKey": "x", "_assignString": true}));
    assert!(matches!(compile_rt(0, &["cnt"], vec![s]).unwrap().events[0].1[0],Op::EmptyAnimated(_)));
    let c = node("CalculateBlackboardValueViaParams", json!({"_inputKey": "cnt", "_outputKey": "out", "_multiplyParamKey": "step", "_dividedParamKey": null, "_useRemainder": false, "_addParamKey": null, "_minusParamKey": null, "_minValueKey": null, "_maxValueKey": null, "_finalAbs": true, "_finalCeil": false, "_finalFloor": false, "_finalRound": false, "_useAbilityBlackboard": false, "_abilityName": ""}));
    let g = compile_rt(0, &["out"], vec![c]).unwrap();
    assert!(matches!(g.events[0].1[0], Op::BbCalc { input: BbRef::Lit(Some(2.0)), out: 0, mul: Some(BbRef::Lit(Some(3.0))), div: None, abs: true, .. }));
}

#[test]
fn filter_by_blackboard_value_reads_a_written_key_at_run_time() {
    let f = |key: &str, from: Option<&str>| node("FilterByBlackboardValue", json!({"_targetType": "BUFF_OWNER", "_anotherBuff": false, "_buffKey": null, "_blackboardKey": key, "_blackboardKeyFromBb": from, "_valueToCompare": 2, "_anotherKeyToCompare": null, "_condType": "GE"}));
    // A family key: the run-time form.
    let g = compile_rt(0, &["cnt"], vec![f("cnt", None)]).unwrap();
    assert_eq!(g.events[0].1[0], Op::FilterBbRt { at: Role::BuffOwner, left: BbRef::Rt(0), right: None, value: Fp::from_int(2), cmp: Cmp::Ge });
    // Not written: decided at compile as L1 did (cnt 2 >= 2).
    assert_eq!(compile_rt(0, &["other"], vec![f("cnt", None)]).unwrap().events[0].1[0], Op::FilterBbValue { at: Role::BuffOwner, pass: true });
    // `_blackboardKeyFromBb`: the key name is the string value (key_name -> cnt).
    assert_eq!(compile_rt(0, &["other"], vec![f("nope", Some("key_name"))]).unwrap().events[0].1[0], Op::FilterBbValue { at: Role::BuffOwner, pass: true });
}

#[test]
fn the_writer_nodes_run_on_the_buff_blackboard() {
    let Some(mut b) = battle(0) else { return };
    let pb = 0;
    // Slots: 0 cnt = 2, 1 out (missing), 2 cap = 4.
    b.rt_bb.insert(pb, vec![Some(2.0), None, Some(4.0)].into_boxed_slice());
    let cx = Ctx { buff: Some(pb), ..Default::default() };
    let get = |b: &Battle<NullSink>, i: u8| b.bb_get(pb, BbRef::Rt(i));
    // Int add with a cap: 2 + 3 = 5, capped at 4.
    assert!(b.run_list(&cx, &[Op::BbAdd { key: BbRef::Rt(0), add: Some(BbRef::Lit(Some(3.0))), addition: 1, max: Some(BbRef::Rt(2)), out: 0, float: false }]));
    assert_eq!(get(&b, 0), Some(4.0));
    // Float add into the output key; a missing addition key reads `_addition`.
    assert!(b.run_list(&cx, &[Op::BbAdd { key: BbRef::Rt(0), add: Some(BbRef::Rt(1)), addition: -1, max: None, out: 1, float: true }]));
    assert_eq!(get(&b, 1), Some(3.0));
    // ModifyBlackboard: from key present + add based (FP sum); from missing -> `_value`.
    assert!(b.run_list(&cx, &[Op::BbModify { key: 0, from: Some(BbRef::Rt(2)), value: 9.0, add_based: true, check_from: false }]));
    assert_eq!(get(&b, 0), Some(8.0));
    assert!(b.run_list(&cx, &[Op::BbModify { key: 0, from: Some(BbRef::Lit(None)), value: 9.0, add_based: true, check_from: false }]));
    assert_eq!(get(&b, 0), Some(9.0));
    assert!(!b.run_list(&cx, &[Op::BbModify { key: 0, from: Some(BbRef::Lit(None)), value: 1.0, add_based: false, check_from: true }]));
    assert_eq!(get(&b, 0), Some(9.0));
    // AssignValueToBB: copy key (default `_value`).
    assert!(b.run_list(&cx, &[Op::BbAssign { key: 1, copy: Some(BbRef::Rt(2)), value: 0.0 }]));
    assert_eq!(get(&b, 1), Some(4.0));
    // CalculateBlackboardValueViaParams: (9 x 3) / 4 - 1 = 5.75, floor 5,
    // clamped to [6, 10] -> 6; a missing input -> false.
    let calc = |input: BbRef| Op::BbCalc { input, out: 1, mul: Some(BbRef::Lit(Some(3.0))), div: Some(BbRef::Rt(2)), add: None, minus: Some(BbRef::Lit(Some(1.0))), min: Some(BbRef::Lit(Some(6.0))), max: Some(BbRef::Lit(Some(10.0))), rem: false, abs: false, ceil: false, floor: true, round: false };
    assert!(b.run_list(&cx, &[calc(BbRef::Rt(0))]));
    assert_eq!(get(&b, 1), Some(6.0));
    assert!(!b.run_list(&cx, &[calc(BbRef::Lit(None))]));
    // Division by a non-positive value assigns nothing, still true.
    b.rt_bb.get_mut(&pb).unwrap()[1] = None;
    assert!(b.run_list(&cx, &[Op::BbCalc { input: BbRef::Rt(0), out: 1, mul: None, div: Some(BbRef::Lit(Some(0.0))), add: None, minus: None, min: None, max: None, rem: false, abs: false, ceil: false, floor: false, round: false }]));
    assert_eq!(get(&b, 1), None);
    // FilterBbRt reads the written value (9 > 8; another key defaults to `_valueToCompare`).
    let u = b.world.alive.iter().position(|&a| a).unwrap_or(0) as u32;
    let cx2 = Ctx { buff: Some(pb), target: Some(u), ..Default::default() };
    assert!(b.run_list(&cx2, &[Op::FilterBbRt { at: Role::Target, left: BbRef::Rt(0), right: None, value: Fp::from_int(8), cmp: Cmp::Gt }]));
    assert!(!b.run_list(&cx2, &[Op::FilterBbRt { at: Role::Target, left: BbRef::Rt(0), right: Some(BbRef::Rt(1)), value: Fp::from_int(10), cmp: Cmp::Gt }]));
}

fn smcar_exp(own: bool) -> crate::prefab::PrefabBuff {
    // enemy_smcar_exp: ON_BUFF_START BlackboardAdd base_exp += -1.
    crate::prefab::PrefabBuff { override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)), key: "c21_exp".into(), template: "enemy_smcar_exp".into(), life_type: 2, bb: if own { vec![("base_exp".into(), 5.0, None)] } else { Vec::new() }, ..Default::default() }
}

#[test]
fn a_bound_family_starts_its_instances_from_the_bound_values() {
    let Some(_) = data() else { return };

    let cb = crate::component::bind_buff(&smcar_exp(true), &|_| None, true, true).unwrap().unwrap();
    let g = cb.graph.clone().unwrap();
    assert_eq!(g.rt, vec![crate::nodes::RtInit { init: Some(5.0), own: true }]);
    // Run: the instance starts at 5 and ON_BUFF_START adds -1; a CreateBuff
    // parent's value only fills a key the buff data does not carry.
    let Some(mut b) = battle(0) else { return };
    let u = b.world.alive.iter().position(|&a| a).map(|u| u as u32);
    let Some(u) = u.or_else(|| {
        for _ in 0..36000 {
            b.tick();
            if let Some(&e) = b.live_enemies.first() {
                return Some(e);
            }
        }
        None
    }) else {
        return;
    };
    let mut progs = Vec::new();
    let s = b.buffs.register(crate::systems::components::spec_of(&cb, crate::buff::SourceKind::EnemyTalent, &mut progs));
    b.rt_parent = Some(vec![Some(100.0)].into_boxed_slice());
    let x = b.add_buff(s, u, None).unwrap();
    assert_eq!(b.bb_get(x, BbRef::Rt(0)), Some(4.0));
    let cb2 = crate::component::bind_buff(&smcar_exp(false), &|_| None, true, true).unwrap().unwrap();
    assert_eq!(cb2.graph.as_ref().unwrap().rt, vec![crate::nodes::RtInit { init: None, own: false }]);
    let s2 = b.buffs.register(crate::systems::components::spec_of(&cb2, crate::buff::SourceKind::EnemyTalent, &mut progs));
    b.rt_parent = Some(vec![Some(100.0)].into_boxed_slice());
    let y = b.add_buff(s2, u, None).unwrap();
    assert_eq!(b.bb_get(y, BbRef::Rt(0)), Some(99.0));
    // Without a parent the missing key reads 0: 0 - 1.
    let z = b.add_buff(s2, u, None);
    if let Some(z) = z {
        if z != y {
            assert_eq!(b.bb_get(z, BbRef::Rt(0)), Some(-1.0));
        }
    }
    // 1 off: no family; a template of pure kinds only binds
    // as the C3 empty program (no graph), as before.
    }

#[test]
fn a_written_key_reaches_the_deferred_child_lifetime() {
    let Some((mut b,owner)) = battle_with_enemy() else { return };
    // Native enemy_mnctur_stun writes cooldown 1 + stun 2 before its child
    // reads that live value. A frozen one-second child would be incorrect.
    let pb = crate::prefab::PrefabBuff { override_on_event_priority:Some(true),on_event_priority:Some(json!("DEFAULT")),
        key: "c21_stun".into(), template: "enemy_mnctur_stun".into(), life_type: 2,
        bb: vec![("cooldown".into(), 1.0, None), ("stun".into(), 2.0, None)], ..Default::default() };
    let bound=crate::component::bind_buff(&pb,&|_|None,true,true).unwrap().unwrap();
    let spec=crate::systems::components::spec_of(&bound,crate::buff::SourceKind::EnemyTalent,&mut b.programs);
    let spec=b.buffs.register(spec);b.add_buff(spec,owner,Some(owner));
    let child=b.buffs.by_owner[owner as usize].iter().find(|&&id|b.buffs.spec_of(id).key=="enemy_mnctur_cooldown").copied().unwrap();
    assert_eq!(b.buffs.insts[child as usize].remaining,Some(Fp::from_int(3)),"{:?}",b.refused);
}

#[test]
fn c21_is_implied_by_an_earlier_baseline() {
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap(SAMI_2_1, "rogue_3");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();

    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();

}

/// C21 (`2`): compile one ON_BUFF_START list (no family).
fn compile_dmg(_unused_config: u32, acts: Vec<serde_json::Value>) -> Result<crate::nodes::Graph, String> {
    compile_rt(0, &[], acts)
}

fn fixed(extra: serde_json::Value) -> serde_json::Value {
    let mut v = json!({"_damageType": "PURE", "_damageKey": "cnt", "_atkScaleKey": "step", "_ignoreForSp": false, "_attackType": "NORMAL", "_skipModifierEvent": false, "_considerUnhurtable": false, "_noSourceDamage": false, "_targetType": "BUFF_OWNER", "_assignRealDamageToBB": false, "_assignFinalDamageToBB": false, "_multiplierByKey": false, "_multiplierKey": "cnt", "_damageSourceType": "SOURCE", "_damageTargetType": "BUFF_OWNER", "_triggerOnCalculateDamage": false, "_isEnvDamage": false, "_ignoreCancelReasonMask": "NONE", "_forceDisplayDamageNum": false, "_undeadable": false, "_modifierKey": null, "_devideDamageFromAbilityCnt": false});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    node("FixedValueDamage", v)
}

#[test]
fn damage_nodes_compile_in_current_runtime() {
    let g = compile_dmg(0, vec![fixed(json!({}))]).unwrap();
    assert_eq!(
        g.events[0].1[0],
        Op::FixedDamage { attack_type: Some(crate::damage_context::SourceAttackType::NORMAL), at: Role::BuffOwner, dst: Role::BuffOwner, src: Some(Role::Source), value: BbRef::Lit(Some(2.0)), mult: None, scale: BbRef::Lit(Some(3.0)), dtype: crate::data::DamageType::True, calc: false, skip: false, unhurtable: true, ignore_for_sp: false }
    );
    // `_noSourceDamage`: the sourceless form; skip without considerUnhurtable ignores INVINCIBLE.
    let g = compile_dmg(0, vec![fixed(json!({"_noSourceDamage": true, "_skipModifierEvent": true, "_attackType": "BUFF", "_multiplierByKey": true}))]).unwrap();
    assert!(matches!(g.events[0].1[0], Op::FixedDamage { src: None, skip: true, unhurtable: false, mult: Some(BbRef::Lit(Some(2.0))), .. }));
    // The legacy packet omitted the type and therefore refused BUFF.
    {
        }
    for k in ["_assignRealDamageToBB", "_isEnvDamage", "_undeadable", "_devideDamageFromAbilityCnt"] {
        assert!(compile_dmg(0, vec![fixed(json!({ k: true }))]).unwrap_err().contains(k));
    }
    let mh = node("DamageViaMaxHpRatio", json!({"_targetType": "BUFF_OWNER", "_getMaxHpFromTarget": false, "_damageType": "PURE", "_applyWay": "NONE", "_ignoreForSp": true, "_isUndeadable": false, "_attackType": "NORMAL", "_skipModifierEvent": true, "_multiplyByKey": true, "_multiplierKey": "step", "_noSourceDamage": false}));
    assert!(matches!(compile_dmg(0, vec![mh]).unwrap().events[0].1[0], Op::MaxHpDamage { at: Role::BuffOwner, ratio: BbRef::Lit(None), mult: Some(BbRef::Lit(Some(3.0))), skip: true, ignore_for_sp: true, .. }));
    // HealViaDamage only in a modifier context.
    let h = node("HealViaDamage", json!({"_filterModifierCancelled": false, "_healType": "DAMAGE_SCALE"}));
    assert!(compile_dmg(0, vec![h]).unwrap_err().contains("modifier context"));
    let e = node("ApplyElementDamage", json!({"_elementDamageType": "FIRE", "_sourceType": "BUFF_OWNER", "_isFixedEpDamage": true, "_baseOnHostAtk": false, "_baseOnEnemyHostAtk": false, "_fixedEpDamageKey": "cnt", "_fixedEpDamage": 0.0, "_noSource": false, "_forceUseProjectileCachedAtk": false, "_multiplyWithBuffValidStackCnt": false, "_buffKey": null, "_buffSourceType": "BUFF_OWNER", "_targetType": "TARGET", "_isEnvElementDamage": false, "_loadElementTypeFromBb": false, "_fixedEpDamageScale": "", "_epDamageScale": "ep_damage_ratio"}));
    assert!(matches!(compile_dmg(0, vec![e]).unwrap().events[0].1[0], Op::ElementDamage { element: 3, fixed: Some((BbRef::Lit(Some(2.0)), _, None)), .. }));
}

/// A battle with one live enemy (the first spawned one).
pub(crate) fn battle_with_enemy() -> Option<(Battle<NullSink>, u32)> {
    let mut b = battle(0)?;
    for _ in 0..36000 {
        b.tick();
        if let Some(&e) = b.live_enemies.first() {
            return Some((b, e));
        }
    }
    None
}

#[test]
fn fixed_value_damage_settles_through_the_modifier_rules() {
    let Some((mut b, e)) = battle_with_enemy() else { return };
    let eu = e as usize;
    let cx = Ctx { target: Some(e), source: None, ..Default::default() };
    let op = |src: Option<Role>, skip: bool, unhurtable: bool, dtype| Op::FixedDamage { attack_type: None, at: Role::Target, dst: Role::Target, src, value: BbRef::Lit(Some(10.0)), mult: Some(BbRef::Lit(Some(2.0))), scale: BbRef::Lit(None), dtype, calc: false, skip, unhurtable, ignore_for_sp: false };
    // Sourceless PURE: 10 x 2 x 1 = 20.
    let hp = b.world.hp[eu];
    assert!(b.run_list(&cx, &[op(None, false, true, crate::data::DamageType::True)]));
    assert_eq!(hp - b.world.hp[eu], Fp::from_int(20));
    // Sourceless PHYSICAL still meets the target's def (CalculateDamage
    // against the target): max(20 x 0.05, 20 - def).
    let def = b.world.stats[eu].def;
    let hp = b.world.hp[eu];
    assert!(b.run_list(&cx, &[op(None, false, true, crate::data::DamageType::Physical)]));
    let want = crate::systems::damage::calculate_damage_internal(Fp::from_int(20), crate::data::DamageType::Physical, def, Fp::ZERO, Fp::ZERO, Fp::ZERO);
    assert_eq!(hp - b.world.hp[eu], want);
    // INVINCIBLE cancels a packet (false, no HP) unless it skips the
    // modifier events without considering unhurtable.
    b.world.abnormal[eu] |= crate::buff::ABN_INVINCIBLE;
    let hp = b.world.hp[eu];
    assert!(!b.run_list(&cx, &[op(None, false, true, crate::data::DamageType::True)]));
    assert!(!b.run_list(&cx, &[op(None, true, true, crate::data::DamageType::True)]));
    assert_eq!(b.world.hp[eu], hp);
    assert!(b.run_list(&cx, &[op(None, true, false, crate::data::DamageType::True)]));
    assert_eq!(hp - b.world.hp[eu], Fp::from_int(20));
    b.world.abnormal[eu] &= !crate::buff::ABN_INVINCIBLE;
    // A missing target: false.
    assert!(!b.run_list(&Ctx::default(), &[op(None, false, true, crate::data::DamageType::True)]));
    // DamageViaMaxHpRatio: hp_ratio 0.1 x 2 (int multiplier) of the max hp.
    let mh = b.world.stats[eu].max_hp;
    let hp = b.world.hp[eu];
    assert!(b.run_list(&cx, &[Op::MaxHpDamage { attack_type: None, undeadable:false, at: Role::Target, hp_from_source: false, ratio: BbRef::Lit(Some(0.1)), mult: Some(BbRef::Lit(Some(2.0))), no_source: true, dtype: crate::data::DamageType::True, skip: true, ignore_for_sp: true }]));
    assert_eq!(hp - b.world.hp[eu], Fp::from_f32(0.1).mul(Fp::from_int(2)).mul(mh));
}

#[test]
fn heal_via_damage_heals_the_snapshot_source() {
    let Some((mut b, e)) = battle_with_enemy() else { return };
    let eu = e as usize;
    b.world.hp[eu] = b.world.stats[eu].max_hp - Fp::from_int(100);
    let info = |cancelled| crate::systems::nodes::ModInfo { attack_type: None, damage: true, heal: false, dtype: crate::data::DamageType::Physical, value: Fp::from_int(30), cancelled, shared: 0, ignore_for_sp: false };
    let cx = Ctx { source: Some(e), modk: Some(info(false)), ..Default::default() };
    // DAMAGE_SCALE: 30 x 2.
    let hp = b.world.hp[eu];
    assert!(b.run_list(&cx, &[Op::HealViaDamage { scale: Some(BbRef::Lit(Some(2.0))), value: BbRef::Lit(None), filter_cancelled: true }]));
    assert_eq!(b.world.hp[eu] - hp, Fp::from_int(60));
    // FIXED reads `value`; a missing value heals nothing (still true).
    let hp = b.world.hp[eu];
    assert!(b.run_list(&cx, &[Op::HealViaDamage { scale: None, value: BbRef::Lit(None), filter_cancelled: false }]));
    assert_eq!(b.world.hp[eu], hp);
    // A cancelled modifier with the filter: false.
    let cx = Ctx { source: Some(e), modk: Some(info(true)), ..Default::default() };
    assert!(!b.run_list(&cx, &[Op::HealViaDamage { scale: None, value: BbRef::Lit(Some(5.0)), filter_cancelled: true }]));
}

#[test]
fn try_set_hp_zero_events_compile_behind_their_bit() {
    let consume = node("ConsumeTrySetHpZeroModifier", json!({"_blockThisHpSet": false, "_dontConsumeWhenUndeadable": true}));
    let body = json!({"eventToActions": {"ON_BEFORE_TRY_SET_HP_ZERO": [consume.clone()], "ON_POST_TRY_SET_HP_ZERO": [node("IsConsumerOfTrySetHpZeroModifier", json!({}))]}});
    let bb = |_: &str| None;
    let bs = |_: &str| None;

    let g = crate::nodes::compile("c21_hpz", &body, &bb, &bs).unwrap();
    assert_eq!(g.ops(crate::nodes::Ev::BeforeTrySetHpZero).unwrap(), &[Op::ConsumeHpZero { block: false, dont_when_undeadable: true }]);
    assert_eq!(g.ops(crate::nodes::Ev::PostTrySetHpZero).unwrap(), &[Op::IsConsumerHpZero]);
    // The consumer node only in ON_BEFORE_TRY_SET_HP_ZERO.
    assert!(compile_dmg(0, vec![consume]).unwrap_err().contains("ON_BEFORE_TRY_SET_HP_ZERO"));
    // Off: the C19 refusal of the event.
    }

#[test]
fn a_consumed_try_set_hp_zero_keeps_the_unit_alive() {
    use crate::nodes::{Ev, Graph};
    let Some((mut b, e)) = battle_with_enemy() else { return };
    let eu = e as usize;
    let reg = |b: &mut Battle<NullSink>, block: bool| {
        let g = Graph { events: vec![(Ev::BeforeTrySetHpZero, vec![Op::ConsumeHpZero { block, dont_when_undeadable: false }]), (Ev::PostTrySetHpZero, vec![Op::IsConsumerHpZero, Op::ModifyLifePoint { src: Role::BuffOwner, delta: 1 }])], ..Default::default() };
        let mut spec = crate::buff::BuffSpec::simple(if block { "c21_hpz_block" } else { "c21_hpz" }, crate::buff::SourceKind::EnemyTalent, None, Vec::new());
        b.graph_ev_mask |= g.ev_mask();
        spec.graph = Some(std::sync::Arc::new(g));
        b.buffs.register(spec)
    };
    let s = reg(&mut b, false);
    let x = b.add_buff(s, e, Some(e)).expect("buff");
    // A lethal packet: consumed -> clamp(old + (new - old), 1, max) = 1; the
    // consumer's ON_POST_TRY_SET_HP_ZERO ran (life + 1).
    let life = b.life;
    b.deal_damage(e, e, b.world.hp[eu] + Fp::from_int(500), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(b.world.alive[eu]);
    assert_eq!(b.world.hp[eu], Fp::ONE);
    assert_eq!(b.life, life + 1);
    // `_blockThisHpSet`: the hp stays.
    b.remove_buff(x, "c21_switch_hp_zero_consumer");
    let s2 = reg(&mut b, true);
    let x2 = b.add_buff(s2, e, Some(e)).expect("buff");
    b.world.hp[eu] = Fp::from_int(40);
    b.deal_damage(e, e, Fp::from_int(100), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.world.hp[eu], Fp::from_int(40));
    // A non-lethal packet does not reach the event.
    b.deal_damage(e, e, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.world.hp[eu], Fp::from_int(30));
    // No consumer: the ordinary lethal packet kills. Removing the old
    // feature-toggle setup did not itself detach the blocking Buff.
    b.remove_buff(x2, "c21_remove_hp_zero_consumer");
    b.deal_damage(e, e, Fp::from_int(100), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(!b.world.alive[eu]);
}

#[test]
fn sp_nodes_compile_in_current_runtime() {
    let has = node("CheckHasSp", json!({"_ownerType": "BUFF_OWNER", "_checkHasSp": 1, "_checkKey": "cnt", "_condType": "GE"}));
    // GetIntOrDefault(`_checkKey`): the bound cnt 2.
    assert!(matches!(compile_dmg(0, vec![has]).unwrap().events[0].1[0], Op::CheckHasSp { at: Role::BuffOwner, cmp: Cmp::Ge, value } if value == Fp::from_int(2)));
    let ratio = node("FilterByTargetSpRatio", json!({"_targetType": "BUFF_OWNER", "_condType": "LE", "_spRatio": 0.5}));
    assert!(matches!(compile_dmg(0, vec![ratio]).unwrap().events[0].1[0], Op::FilterSpRatio { cmp: Cmp::Le, value, .. } if value == Fp::from_f32(0.5)));
    let modify = |extra: serde_json::Value| {
        let mut v = json!({"_targetType": "BUFF_SOURCE", "_modifyByRatio": false, "_modifyRatio": 0.0, "_modifyByRatioBasedOnCurSP": false, "_modifyBySpCost": false, "_dontCheckSpType": false, "_spMask": "ALL", "_forceFlag": false, "_dontShowSpUI": true, "_modifyValue": -1, "_spString": "sp", "_isMinis": false, "_customModifierKey": ""});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        node("ModifySp", v)
    };
    // `sp` missing from the blackboard: `_modifyValue`.
    assert!(matches!(compile_dmg(0, vec![modify(json!({}))]).unwrap().events[0].1[0], Op::ModifySp { at: Role::BuffSource, mask: Some(7), val: crate::nodes::SpVal::Int(-1), minus: false, force: false, .. }));
    assert!(matches!(compile_dmg(0, vec![modify(json!({"_spString": "cnt", "_isMinis": true, "_dontCheckSpType": true, "_forceFlag": true}))]).unwrap().events[0].1[0], Op::ModifySp { mask: None, val: crate::nodes::SpVal::Int(2), minus: true, force: true, .. }));
    assert!(matches!(compile_dmg(0, vec![modify(json!({"_modifyByRatio": true, "_modifyRatio": 0.5, "_spMask": "INCREASE_WHEN_ATTACK"}))]).unwrap().events[0].1[0], Op::ModifySp { mask: Some(2), val: crate::nodes::SpVal::MaxRatio(r), .. } if r == Fp::from_f32(0.5)));
    assert!(compile_dmg(0, vec![modify(json!({"_customModifierKey": "x"}))]).unwrap_err().contains("_customModifierKey"));
    // ModifySp is a graph kind only with the bit (the C3 path keeps it).
    }

#[test]
fn an_enemy_sp_controller_starts_gains_and_is_modified() {
    let Some((mut b, e)) = battle_with_enemy() else { return };
    let eu = e as usize;
    let t = b.world.enemy[eu].unwrap().template as usize;
    b.level.enemies[t].skills.clear();
    b.level.enemies[t].sp_data = Some(crate::data::EnemySpData { sp_type: 2, max_sp: 3, init_sp: 2, increment: Fp::ONE });
    b.enemy_sp_init(e);
    assert_eq!(b.world.enemy_sp[eu], Fp::from_int(2));
    // Attack gain (spType 2), clamped to maxSp; no hit-taken gain.
    b.enemy_recover_sp(e, 2);
    b.enemy_recover_sp(e, 2);
    assert_eq!(b.world.enemy_sp[eu], Fp::from_int(3));
    b.world.enemy_sp[eu] = Fp::ONE;
    b.enemy_recover_sp(e, 4);
    assert_eq!(b.world.enemy_sp[eu], Fp::ONE);
    let cx = Ctx { buff: Some(0), target: Some(e), ..Default::default() };
    let has = |v: i64| Op::CheckHasSp { at: Role::Target, cmp: Cmp::Ge, value: Fp::from_int(v) };
    assert!(b.run_list(&cx, &[has(1)]));
    assert!(!b.run_list(&cx, &[has(2)]));
    // No context buff: false.
    assert!(!b.run_list(&Ctx { target: Some(e), ..Default::default() }, &[has(0)]));
    // sp 1 / maxSp 3.
    assert!(b.run_list(&cx, &[Op::FilterSpRatio { at: Role::Target, cmp: Cmp::Le, value: Fp::from_f32(0.34) }]));
    // ModifySp: mask & spType, clamp, the max-ratio amount.
    let m = |mask, val| Op::ModifySp { at: Role::Target, mask, val, minus: true, force: false, dont_show_ui: false };
    assert!(!b.run_list(&cx, &[m(Some(4), crate::nodes::SpVal::Int(1))]));
    assert!(b.run_list(&cx, &[m(Some(7), crate::nodes::SpVal::Int(5))]));
    assert_eq!(b.world.enemy_sp[eu], Fp::ZERO);
    assert!(b.run_list(&cx, &[Op::ModifySp { at: Role::Target, mask: None, val: crate::nodes::SpVal::MaxRatio(Fp::from_f32(0.5)), minus: false, force: false, dont_show_ui: false }]));
    assert_eq!(b.world.enemy_sp[eu], Fp::from_int(2), "RoundToInt(3 x 0.5) = 2 (half to even)");
    // The current runtime always initializes the actual SP controller.
    b.world.enemy_sp[eu] = Fp::ZERO;
    b.enemy_sp_init(e);
    b.enemy_recover_sp(e, 2);
    assert_eq!(b.world.enemy_sp[eu], Fp::from_int(3));
}

#[test]
fn a_state_machine_mode_attack_may_differ_from_the_prefab_attack() {
    // rogue_3 1-3 sgbow: mode VG's RangedAttack is MAGICAL with its own
    // projectile; the state machine casts the mode's own slot.
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
    let refused = |_unused_config: u32| -> Vec<String> {
        let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        b.level.enemies.iter().filter(|t| t.key.contains("sgbow")).flat_map(|t| t.comp.refused.clone()).collect()
    };
    assert!(!refused(0).iter().any(|r| r.contains("VGCheck")), "{:?}", refused(0));
    // The VG mode's slot is the magical ranged one.
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_1278_sgbow").unwrap();
    assert_eq!(b.level.enemies[t].comp.attack_modes.len(), 2);
    let m = &b.sm_modes[t][1];
    assert!(matches!(m.attack.as_ref().map(|a| a.kind), Some(crate::enemy_sm::SlotKind::Ranged(Some("projectile_enemy_sgbow_vg")))));
}

#[test]
fn check_unit_in_attack_state_reads_the_state_machine() {
    let st = node("CheckUnitInAttackState", json!({"_ownerType": "BUFF_OWNER", "_isUnset": true}));
    assert!(matches!(compile_dmg(0, vec![st]).unwrap().events[0].1[0], Op::CheckInAttackState { at: Role::BuffOwner, unset: true }));
    let Some((mut b, e)) = battle_with_enemy() else { return };
    if !b.sm_enabled(e) {
        return;
    }
    let cx = Ctx { target: Some(e), ..Default::default() };
    let op = |unset| Op::CheckInAttackState { at: Role::Target, unset };
    b.world.esm[e as usize].state = crate::enemy_sm::ATTACK;
    assert!(b.run_list(&cx, &[op(false)]));
    assert!(!b.run_list(&cx, &[op(true)]));
    b.world.esm[e as usize].state = crate::enemy_sm::MOVE;
    assert!(!b.run_list(&cx, &[op(false)]));
    assert!(b.run_list(&cx, &[op(true)]));
    // No target: false either way.
    assert!(!b.run_list(&Ctx::default(), &[op(true)]));
}
