
use crate::buff::{BuffSpec, SourceKind};
use crate::component::{bind_buff};
use crate::nodes::{Ev, Op};
use crate::systems::nodes::Ctx;
use serde_json::{json, Value};

fn single(flag: &str, unset: bool) -> Op {
    compile(json!({"$type":"Torappu.Battle.Action.Nodes+CheckAbnormalFlag, Assembly-CSharp",
        "_targetType":"TARGET", "_abnormalFlag":flag, "_isUnset":unset, "_abnormalFlagKey":""}))
}
fn any(flags: &[&str]) -> Op {
    compile(json!({"$type":"Torappu.Battle.Action.Nodes+CheckAbnormalFlags, Assembly-CSharp",
        "_targetType":"TARGET", "_abnormalFlags":flags}))
}
fn compile(node: Value) -> Op {
    crate::nodes::compile("native_flag_test", &json!({"eventToActions":{"ON_BUFF_START":[node]}}), &|_| None, &|_| None)
        .unwrap().ops(Ev::BuffStart).unwrap()[0].clone()
}
fn bound(key: &str, flags: &[i32], immunes: &[i32]) -> BuffSpec {
    let p = crate::prefab::PrefabBuff { key:key.into(), template:"empty".into(), life_type:2,
        abnormal_flags:flags.iter().map(ToString::to_string).collect(),
        abnormal_immunes:immunes.iter().map(ToString::to_string).collect(),
        override_on_event_priority:Some(true), on_event_priority:Some(json!(0)), ..Default::default() };
    crate::systems::components::spec_of(&bind_buff(&p, &|_| None, true, true).unwrap().unwrap(), SourceKind::EnemyTalent, &mut vec![])
}

#[test]
fn native_flag_transport_and_actual_node_keep_16_and_25_separate() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    let spec = bound("native25", &[25], &[]);
    assert_eq!(spec.native_abnormal_flags, Ok(1 << 25));
    assert_eq!(spec.native_abnormal_combos, Ok(0));
    let sid = b.buffs.register(spec);
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let cx = Ctx { target:Some(owner), ..Default::default() };
    let frozen = single("FROZEN", false);
    let levitate = any(&["LEVITATE"]);
    assert!(!b.run_list(&cx, std::slice::from_ref(&frozen)));
    assert!(b.run_list(&cx, std::slice::from_ref(&levitate)));

    b.remove_buff(uid, "original_flag_test");
    let sid = b.buffs.register(bound("native16", &[16], &[]));
    b.add_buff(sid, owner, Some(owner)).unwrap();
    assert!(b.run_list(&cx, std::slice::from_ref(&frozen)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&levitate)));
}

#[test]
fn direct_query_obeys_native_immunity_and_disabled_finished_removal() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    let sid = b.buffs.register(bound("presence", &[13,22], &[]));
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let sid = b.buffs.register(bound("immune13", &[], &[13]));
    let immune = b.add_buff(sid, owner, Some(owner)).unwrap();
    let cx = Ctx { target:Some(owner), ..Default::default() };
    assert!(!b.run_list(&cx, &[single("UNMOVABLE", false)]));
    assert!(b.run_list(&cx, &[any(&["UNMOVABLE_PRIVATE"])]));
    b.buffs.insts[immune as usize].enabled = false;
    assert!(b.run_list(&cx, &[single("UNMOVABLE", false)]));
    b.buffs.insts[immune as usize].enabled = true;
    b.remove_buff(immune, "immune_done");
    assert!(b.run_list(&cx, &[single("UNMOVABLE", false)]));
    b.buffs.insts[uid as usize].finished = true;
    assert!(!b.run_list(&cx, &[any(&["UNMOVABLE", "UNMOVABLE_PRIVATE"])]));
}

#[test]
fn ordered_any_list_short_circuits_before_later_errors_and_unused_combo_input() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    let mut spec = bound("known_direct_unknown_combo", &[0], &[]);
    spec.native_abnormal_combos = Err("combo input unavailable".into());
    let sid = b.buffs.register(spec);
    b.add_buff(sid, owner, Some(owner)).unwrap();
    let cx = Ctx { target:Some(owner), ..Default::default() };
    assert_eq!(b.native_buff_any_flag(owner, &[0,46]), Ok(true));
    assert!(b.native_buff_any_flag(owner, &[46,0]).unwrap_err().contains("index 46"));
    assert!(b.native_buff_any_flag(owner, &[5,0]).unwrap_err().contains("combo input unavailable"));
    assert!(b.run_list(&cx, &[any(&["STUNNED", "E_NUM"])]));
    assert!(!b.run_list(&cx, &[any(&["E_NUM", "STUNNED"])]));
    assert!(!b.run_list(&cx, &[any(&[])]));
    assert_eq!(b.native_buff_any_flag(u32::MAX, &[]), Ok(false), "empty list never reads Attributes");
    assert!(!b.run_list(&Ctx::default(), &[single("STUNNED", true)]));
}

#[test]
fn actual_combo_query_is_independent_of_direct_immunity_and_sleep_identity() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    // Explicit fixture of a modifier source, NOT game-asset Buff admission.
    // Production binders still refuse combo-producing gameplay below.
    let mut spec = bound("fixture_combo_source", &[], &[5]);
    spec.native_abnormal_combos = Ok(1); // original SLEEPING mapping -> 3,5,19
    let sid = b.buffs.register(spec);
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let cx = Ctx { target:Some(owner), ..Default::default() };
    assert!(b.run_list(&cx, &[single("INVINCIBLE", false)]));
    assert!(!b.run_list(&cx, &[single("STUNNED", false)]), "combo flag19 is not direct flag0");
    b.buffs.specs[sid as usize].combo_immune = Ok(1);
    assert!(!b.run_list(&cx, &[single("INVINCIBLE", false)]));
    b.buffs.specs[sid as usize].native_abnormal_combos = Ok(4); // ISOLATE remains independent of SLEEP immunity
    assert!(b.run_list(&cx, &[single("INVINCIBLE", false)]));
    b.remove_buff(uid, "combo_fixture_done");
    assert!(!b.run_list(&cx, &[single("INVINCIBLE", false)]));
}

#[test]
fn real_predicate_signed_short_count_differs_from_legacy_or_at_32768_sources() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    let sid = b.buffs.register(bound("many_direct_sources", &[0,0], &[]));
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let source = b.buffs.insts[uid as usize];
    for _ in 1..32768 {
        let mut i = source; i.uid = b.buffs.insts.len() as u32;
        b.buffs.by_owner[owner as usize].push(i.uid); b.buffs.insts.push(i);
    }
    let cx = Ctx { target:Some(owner), ..Default::default() };
    let op = single("STUNNED", false);
    assert!(!b.run_list(&cx, std::slice::from_ref(&op)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&op)), "query does not mutate counters");

    // Expiring one distinct source restores a positive signed-short count.
    b.buffs.insts.last_mut().unwrap().finished = true;
    b.buffs.insts[uid as usize].stack = 32768;
    b.buffs.by_owner[owner as usize].push(uid); // same UID is not a new modifier
    assert!(b.run_list(&cx, &[op]));
}

#[test]
fn missing_raw_inputs_and_base_source_counts_refuse_instead_of_becoming_unset() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    let cx = Ctx { target:Some(owner), ..Default::default() };
    let mut spec = BuffSpec::simple("lost_flag_input", SourceKind::EnemyTalent, None, vec![]);
    spec.abnormal = crate::buff::ABN_STUNNED;
    let sid = b.buffs.register(spec);
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    assert!(b.native_buff_any_flag(owner, &[0]).unwrap_err().contains("missing for nonzero projection"));
    assert!(!b.run_list(&cx, &[single("STUNNED", true)]));
    b.remove_buff(uid, "missing_fixture_done");
    b.world.state_abn[owner as usize] = crate::buff::ABN_STUNNED;
    assert!(b.native_buff_any_flag(owner, &[0]).unwrap_err().contains("state/base source counts missing"));
    b.world.state_abn[owner as usize] = 0;
    b.world.combo_immune_base[owner as usize] = 1;
    assert!(b.native_buff_any_flag(owner, &[0]).unwrap_err().contains("combo flags: base source counts missing"));
}

#[test]
fn all_input_adapters_keep_original_masks_and_combo_gameplay_stays_refused() {
    let mut raw = json!({"buffKey":"raw_flag_input", "templateKey":"empty", "lifeTimeType":2,
        "triggerLifeType":0, "overrideType":0, "overrideOnEventPriority":true, "onEventPriority":0,
        "attributes":{"abnormalFlags":["STUNNED"], "abnormalImmunes":[], "abnormalAntis":null,
            "abnormalCombos":null, "abnormalComboImmunes":[], "attributeModifiers":[]}});
    let table = crate::buff::spec_from_buff_table(&raw, None, SourceKind::EnemyTalent).unwrap();
    assert_eq!(table.native_abnormal_flags, Ok(1)); assert_eq!(table.native_abnormal_combos, Ok(0));
    let db = crate::prefab::db_buff_of(&raw).unwrap();
    let c = bind_buff(&db, &|_| None, true, true).unwrap().unwrap();
    assert_eq!(c.native_abnormal_flags, Ok(1));
    raw["attributes"]["abnormalCombos"] = json!(["SLEEPING"]);
    assert!(crate::buff::spec_from_buff_table(&raw, None, SourceKind::EnemyTalent).unwrap_err().contains("host missing"));
    assert!(bind_buff(&crate::prefab::db_buff_of(&raw).unwrap(), &|_| None, true, true).unwrap_err().contains("host missing"));
    raw["attributes"]["abnormalCombos"] = json!([]);
    raw["attributes"]["abnormalAntis"] = json!(["STUNNED"]);
    assert!(crate::buff::spec_from_buff_table(&raw, None, SourceKind::EnemyTalent).is_err());
    }

#[test]
fn explicit_null_any_list_uses_the_original_helper_but_missing_data_is_not_null() {
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+CheckAbnormalFlags, Assembly-CSharp",
        "_targetType":"TARGET", "_abnormalFlags":null});
    let op = compile(node.clone());
    assert!(matches!(&op, Op::CheckNativeAnyAbnormal { flags, .. } if flags.is_empty()));
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
    b.world.state_abn[owner as usize] = crate::buff::ABN_INVINCIBLE;
    assert!(!b.run_list(&Ctx { target:Some(owner), ..Default::default() }, &[op]), "no attribute query on null list");
    let try_compile = |n| crate::nodes::compile("null_list", &json!({"eventToActions":{"ON_BUFF_START":[n]}}), &|_| None, &|_| None);
    let mut missing = node.clone(); missing.as_object_mut().unwrap().remove("_abnormalFlags");
    assert!(try_compile(missing).is_err());
    let mut invalid = node.clone(); invalid["_abnormalFlags"] = json!(false);
    assert!(try_compile(invalid).is_err());
    }
