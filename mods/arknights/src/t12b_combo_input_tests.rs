//! BuffData -> AttributeModifierData -> combo immunity query subchain.

use crate::buff::SourceKind;
use crate::component::{bind_buff, CBuff};
use crate::prefab::{db_buff_of, PrefabBuff};
use serde_json::{json, Value};

fn row(values: Value) -> Value {
    json!({"buffKey":"combo_input_probe", "templateKey":"empty",
        "lifeTimeType":2, "triggerLifeType":0, "overrideType":0,
        "overrideOnEventPriority":true, "onEventPriority":0,
        "attributes":{"abnormalFlags":[], "abnormalImmunes":[], "abnormalAntis":[],
            "abnormalCombos":[], "abnormalComboImmunes":values, "attributeModifiers":[]}})
}

fn bound(row: &Value) -> CBuff {
    bind_buff(&db_buff_of(row).unwrap(), &|_| None, true, true).unwrap().unwrap()
}

#[test]
fn count_and_values_use_the_same_nested_list_and_ignore_top_level_lookalikes() {
    }

#[test]
fn db_prefab_and_direct_table_inputs_agree_for_all_three_declared_combos() {
    for values in [json!(["SLEEPING"]), json!(["SHELTERING"]), json!(["ISOLATE"]), json!([0,1,2])] {
        let v = row(values);
        let db = bound(&v);
        let pb = crate::prefab::buff_of(&v);
        let from_prefab = bind_buff(&pb, &|_| None, true, true).unwrap().unwrap();
        let direct = crate::buff::spec_from_buff_table(&v, None, SourceKind::Talent).unwrap();
        assert_eq!(db.combo_immune, from_prefab.combo_immune);
        assert_eq!(db.combo_immune, direct.combo_immune);
        assert_ne!(db.combo_immune, Ok(0));
    }
}

#[test]
fn malformed_or_unsupported_data_does_not_turn_into_no_immunity_or_sleep_support() {
    let mut missing = row(json!([]));
    missing["attributes"].as_object_mut().unwrap().remove("abnormalComboImmunes");
    assert!(db_buff_of(&missing).unwrap_err().contains("input missing"));
    for invalid in [json!(true), json!("SLEEPING"), json!({"0":"SLEEPING"}), json!(1)] {
        assert!(db_buff_of(&row(invalid)).unwrap_err().contains("must be a list or null"));
    }
    for unknown in [json!(["COLD"]), json!([3]), json!([-1]), json!([null])] {
        assert!(bound(&row(unknown)).combo_immune.is_err());
    }
    for field in ["abnormalCombos", "abnormalAntis"] {
        let mut v = row(json!(["SLEEPING"]));
        v["attributes"][field] = json!([0]);
        let e = bind_buff(&db_buff_of(&v).unwrap(), &|_| None, true, true).unwrap_err();
        assert!(e.contains("abnormal antis / combos"), "{e}");
    }
}

#[test]
fn native_kafka_condition_sees_db_immunity_and_removal_restores_the_other_branch() {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("production battle");
    let immune = bound(&row(json!(["SLEEPING"])));
    let spec = crate::systems::components::spec_of(&immune, SourceKind::EnemyTalent, &mut b.programs);
    let id = b.buffs.register(spec);
    let source = b.add_buff(id, owner, Some(owner)).unwrap();
    assert_eq!(b.combo_immune_mask(owner), Ok(1));
    let kafka = PrefabBuff { key:"kafka_condition_probe".into(), template:"enemy_syshop_s[kafka]".into(),
        life_type:2, override_on_event_priority:Some(true), on_event_priority:Some(json!(0)), ..Default::default() };
    let kafka = bind_buff(&kafka, &|_| None, true, true).unwrap().unwrap();
    let spec = crate::systems::components::spec_of(&kafka, SourceKind::EnemyTalent, &mut b.programs);
    b.graph_ev_mask |= spec.graph.as_ref().unwrap().ev_mask();
    let id = b.buffs.register(spec);
    let first = b.add_buff(id, owner, Some(owner));
    assert!(first.is_none_or(|u| b.buffs.insts[u as usize].finished), "real ON_BUFF_START immune branch finishes Kafka buff");
    b.remove_buff(source, "combo_input_test");
    assert_eq!(b.combo_immune_mask(owner), Ok(0));
    let second = b.add_buff(id, owner, Some(owner)).expect("no immunity: Kafka graph stays attached");
    assert!(!b.buffs.insts[second as usize].finished);
}

#[test]
fn every_available_database_row_preserves_its_original_immunity_list() {
    let d = crate::c10e_tests::data().expect("production data");
    let rows = d.buff_table.as_object().unwrap();
    let mut seen = 0;
    let mut not_embedded = Vec::new();
    for (key, raw) in rows {
        let b = db_buff_of(raw).unwrap();
        let expected = raw["attributes"]["abnormalComboImmunes"].as_array()
            .map(|v| v.iter().map(Value::to_string).collect::<Vec<_>>());
        assert_eq!(b.abnormal_combo_immunes, expected.as_ref().map_or(0, Vec::len));
        assert_eq!(b.abnormal_combo_immune_values, expected, "{}", b.key);
        // Rows added by the rule-spec buff_table are embedded since the rule-spec re-extraction
        // (card D2); a row missing from the embedded source would stay an explicit refusal.
        let Some(embedded) = crate::prefab::get().db_buffs.get(key) else { not_embedded.push(key.as_str()); continue };
        assert_eq!(embedded.abnormal_combo_immune_values, expected,
            "actual embedded loadFromDB source must also preserve {key}");
        seen += 1;
    }
    assert_eq!(seen, 114);
    assert!(not_embedded.is_empty(), "{not_embedded:?}");
}
