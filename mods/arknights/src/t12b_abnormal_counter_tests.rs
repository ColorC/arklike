use crate::abnormal::{immune_input, table_immune_input, NativeAbnormalCounters};

use crate::buff::{BuffSpec, SourceKind};
use crate::component::{bind_buff};
use crate::nodes::{Ev, Op};
use crate::systems::nodes::Ctx;
use serde_json::{json, Value};

fn compiled(flag: &str, unset: bool) -> Op {
    let body = json!({"eventToActions":{"ON_BUFF_START":[{
        "$type":"Torappu.Battle.Action.Nodes+CheckAbnormalImmune, Assembly-CSharp",
        "_targetType":"TARGET", "_abnormalFlag":flag, "_isUnset":unset}]}});
    crate::nodes::compile("native_immune_test", &body, &|_| None, &|_| None)
        .unwrap().ops(Ev::BuffStart).unwrap()[0].clone()
}

fn bound(entries: &[i32]) -> BuffSpec {
    let p = crate::prefab::PrefabBuff { key: "native_immune_source".into(), template: "empty".into(),
        life_type: 2, abnormal_immunes: entries.iter().map(ToString::to_string).collect(),
        override_on_event_priority: Some(true), on_event_priority: Some(json!(0)),
        ..Default::default() };
    let b = bind_buff(&p, &|_| None, true, true).unwrap().unwrap();
    crate::systems::components::spec_of(&b, SourceKind::EnemyTalent, &mut vec![])
}

#[test]
fn native_short_arrays_keep_all_46_indices_and_wrap_in_both_directions() {
    let mut c = NativeAbnormalCounters::new();
    c.push_masks(0, -1, -1);
    for i in 0..46 { assert!(c.get_immune(i).unwrap()); assert!(c.get_anti(i).unwrap()); }
    for i in [-1, 46, 64, i32::MAX] { assert!(c.get_immune(i).is_err()); }
    c.pop_masks(0, -1, -1);
    for i in 0..46 { assert!(!c.get_immune(i).unwrap()); assert!(!c.get_anti(i).unwrap()); }
    c.pop_masks(0, 1, 1); // zero -> -1, not clamped
    c.push_masks(0, 1, 1);
    assert!(!c.get_immune(0).unwrap());
    for _ in 0..32767 { c.push_masks(0, 1, 1); }
    assert!(c.get_immune(0).unwrap());
    c.push_masks(0, 1, 1);
    assert!(!c.get_immune(0).unwrap()); assert!(!c.get_anti(0).unwrap());
    c.pop_masks(0, 1, 1);
    assert!(c.get_immune(0).unwrap());
    c.push_masks(0, 1 << 46, 1 << 63); // masks outside the arrays are ignored
    assert!(c.get_immune(0).unwrap());
}

#[test]
fn ordinary_immunity_and_anti_do_not_erase_combo_flags_or_identity() {
    let mut c = NativeAbnormalCounters::new();
    let mut combos = crate::combo_immune::NativeComboManager::new(crate::combo_immune::native_mapping().unwrap());
    c.push_masks(1, 0, 1);
    assert!(c.get_flag(0, &combos).unwrap(), "anti is not a flag immunity");
    c.push_masks(0, 1 | (1 << 19), 0);
    assert!(!c.get_flag(0, &combos).unwrap());
    combos.push_mask(1, 0);
    assert!(c.get_flag(19, &combos).unwrap(), "GetAbnormalFlag falls through to combos even with ordinary immunity");
    combos.push_mask(0, 1);
    assert!(!c.get_flag(19, &combos).unwrap());
    assert!(c.get_immune(19).unwrap(), "combo immunity is a separate counter");
    assert!(c.get_flag(46, &combos).is_err());
}

#[test]
fn raw_input_and_real_cbuf_spec_transport_keep_frozen_and_levitate_distinct() {
    let frozen = bound(&[16, 16]);
    let levitate = bound(&[25]);
    assert_eq!(frozen.native_abnormal_immune, Ok(1 << 16));
    assert_eq!(levitate.native_abnormal_immune, Ok(1 << 25));
    // Frozen and levitate now retain distinct gameplay identities too.
    assert_eq!(frozen.abnormal_immune, crate::buff::ABN_FROZEN);
    assert_eq!(levitate.abnormal_immune, crate::buff::ABN_LEVITATE);
    assert_eq!(immune_input(&["13".into(), "22".into()]), Ok((1 << 13) | (1 << 22)));
    assert_eq!(table_immune_input(&json!({"abnormalImmunes":null})), Ok(0));
    assert!(table_immune_input(&json!({})).is_err());
    assert!(table_immune_input(&json!({"abnormalImmunes":["unknown"]})).is_err());
    assert!(table_immune_input(&json!({"abnormalImmunes":true})).is_err());
    let raw = json!({"buffKey":"raw_table_input", "triggerLifeType":0, "attributes":{"abnormalImmunes":["FROZEN","LEVITATE"],"abnormalFlags":[],"attributeModifiers":[]}});
    let table = crate::buff::spec_from_buff_table(&raw, None, SourceKind::EnemyTalent).unwrap();
    assert_eq!(table.native_abnormal_immune, Ok((1 << 16) | (1 << 25)));
}

#[test]
fn compiled_query_uses_the_native_index_and_retains_null_unset_and_rollback_branches() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let set = compiled("FROZEN", false);
    let unset = compiled("FROZEN", true);
    assert!(matches!(set, Op::CheckNativeImmune { flag: 16, .. }));
    let cx = Ctx { target: Some(owner), ..Default::default() };
    assert!(!b.run_list(&Ctx::default(), std::slice::from_ref(&unset)));
    let sid = b.buffs.register(bound(&[25]));
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    assert!(!b.run_list(&cx, std::slice::from_ref(&set)), "native25 is not native16");
    assert!(b.run_list(&cx, std::slice::from_ref(&unset)));

    b.remove_buff(uid, "native_input_test");
    let sid = b.buffs.register(bound(&[16]));
    b.add_buff(sid, owner, Some(owner)).unwrap();
    assert!(b.run_list(&cx, std::slice::from_ref(&set)));
    }

#[test]
fn actual_sources_ignore_stacks_duplicate_uid_and_disabled_or_finished_instances() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let sid = b.buffs.register(bound(&[0, 0]));
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    b.buffs.insts[uid as usize].stack = 32768;
    b.buffs.by_owner[owner as usize].push(uid);
    assert_eq!(b.native_buff_immune(owner, 0), Ok(true));
    b.buffs.by_owner[owner as usize].pop();
    b.buffs.insts[uid as usize].enabled = false;
    assert_eq!(b.native_buff_immune(owner, 0), Ok(false));
    b.buffs.insts[uid as usize].enabled = true;
    b.buffs.insts[uid as usize].finished = true;
    assert_eq!(b.native_buff_immune(owner, 0), Ok(false));
}

#[test]
fn actual_predicate_counts_distinct_sources_with_signed_short_overflow() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let sid = b.buffs.register(bound(&[0]));
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let source = b.buffs.insts[uid as usize];
    for _ in 1..32768 {
        let mut instance = source;
        instance.uid = b.buffs.insts.len() as u32;
        b.buffs.by_owner[owner as usize].push(instance.uid);
        b.buffs.insts.push(instance);
    }
    let op = compiled("STUNNED", false);
    let cx = Ctx { target: Some(owner), ..Default::default() };
    assert!(!b.run_list(&cx, std::slice::from_ref(&op)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&op)), "query does not mutate counters");

     // independent native query block
    b.buffs.insts.last_mut().unwrap().finished = true;
    assert!(b.run_list(&cx, std::slice::from_ref(&op)), "32767 sources positive");

}

#[test]
fn missing_input_or_base_counts_refuse_even_when_unset_requests_a_negative_query() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let mut s = BuffSpec::simple("unknown_raw_immune", SourceKind::EnemyTalent, None, vec![]);
    s.native_abnormal_immune = Err("original immunity unavailable".into());
    let sid = b.buffs.register(s);
    let uid = b.add_buff(sid, owner, Some(owner)).unwrap();
    let cx = Ctx { target: Some(owner), ..Default::default() };
    assert!(b.native_buff_immune(owner, 0).unwrap_err().contains("unavailable"));
    assert!(!b.run_list(&cx, &[compiled("STUNNED", true)]));
    b.remove_buff(uid, "unknown_input_test");
    b.world.state_immune[owner as usize] = crate::buff::ABN_FROZEN;
    assert!(b.native_buff_immune(owner, 16).unwrap_err().contains("base source counts missing"));
    assert!(!b.run_list(&cx, &[compiled("FROZEN", true)]));
    assert!(b.native_buff_immune(u32::MAX, 0).is_err());
    b.world.state_immune[owner as usize] = 0;
    let mut s = BuffSpec::simple("lost_projection_source", SourceKind::EnemyTalent, None, vec![]);
    s.abnormal_immune = crate::buff::ABN_STUNNED;
    let sid = b.buffs.register(s);
    b.add_buff(sid, owner, Some(owner)).unwrap();
    assert!(b.native_buff_immune(owner, 0).unwrap_err().contains("nonzero projection"));
}

#[test]
fn all_embedded_immunity_inputs_parse_without_widening_sleep_admission() {
    fn walk(v: &Value, found: &mut usize) {
        match v {
            Value::Object(o) => {
                if o.contains_key("abnormal_immunes") {
                    let p: crate::prefab::PrefabBuff = serde_json::from_value(v.clone()).unwrap();
                    immune_input(&p.abnormal_immunes).unwrap();
                    *found += 1;
                    return;
                }
                for x in o.values() { walk(x, found); }
            }
            Value::Array(a) => for x in a { walk(x, found); },
            _ => {}
        }
    }
    let mut found = 0;
    for data in [crate::rule_data_str!("unit_prefabs.json"), crate::rule_data_str!("operator_prefabs.json"), crate::rule_data_str!("predefined_prefabs.json")] {
        walk(&serde_json::from_str(data).unwrap(), &mut found);
    }
    assert_eq!(found, 358, "all nonempty immunity projections (2.7.91 additions included), zero predefined");
    let sleep = &crate::prefab::get().db_buffs["sleep"];
    assert!(bind_buff(sleep, &|_| None, true, true).unwrap_err().contains("attribute/status host missing"));
}
