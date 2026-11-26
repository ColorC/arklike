
use crate::extra_projectile_inputs::{self, Object, CLASS};
use serde_json::{json, Value};
use std::sync::Arc;

fn records() -> Vec<Object> {
    let v: Value = serde_json::from_str(crate::rule_data_str!("extra_projectile_inputs.json")).unwrap();
    serde_json::from_value(v["objects"].clone()).unwrap()
}
fn object() -> Object { records().remove(0) }

#[test]
fn native_event_and_overwrite_predicates_select_independent_sources() {
    for configured in [i32::MIN, -1, 0, 1, 2, 17, i32::MAX] {
        for overwrite in [false, true] {
            let mut o = object();
            o.fields["_actionEvent"] = json!(configured);
            o.fields["_overwriteAbilityActions"] = json!(overwrite);
            let input = extra_projectile_inputs::decode(&o).unwrap();
            for event in [i32::MIN, -1, 0, 1, 2, 17, i32::MAX] {
                let selected = input.select_event(event).unwrap();
                assert_eq!(selected.include_base_actions, event == 0 && !overwrite);
                assert_eq!(selected.extra_array.is_some(), event == configured);
                if let Some(extra) = selected.extra_array {
                    assert!(Arc::ptr_eq(&extra, input.actions.as_ref().unwrap()), "select the same source object, not a cloned/rebound live node list");
                }
            }
        }
    }
}

#[test]
fn null_action_array_is_only_dereferenced_on_the_matching_event() {
    let mut o = object(); o.fields["_actionEvent"] = json!(2); o.fields["_actions"] = Value::Null;
    let input = extra_projectile_inputs::decode(&o).unwrap();
    assert!(input.select_event(0).unwrap().include_base_actions);
    assert!(input.select_event(1).unwrap().extra_array.is_none());
    assert!(input.select_event(2).unwrap_err().contains("null ActionArray"));
    o.fields["_overwriteAbilityActions"] = json!(true);
    let input = extra_projectile_inputs::decode(&o).unwrap();
    assert!(!input.select_event(0).unwrap().include_base_actions);
    assert!(input.select_event(2).is_err(), "overwrite affects base only, never suppresses matching extra");
    assert!(extra_projectile_inputs::resolve(&[o.clone()], &o.path).is_err(), "the configured event remains unbuildable");
}

#[test]
fn serialized_nulls_empty_lists_duplicates_and_references_are_not_executed_or_erased() {
    let mut o = object(); o.fields["_actionEvent"] = json!(0);
    for state in [Value::Null, json!("[]"), json!(r#"[null,{"$ref":0},{"$ref":0}]"#), json!("opaque-unbound-input")] {
        o.fields["_actions"] = json!({"SerializedState":state,"SerializedObjectReferences":[null,{"$ref":"scene/object#Type"}]});
        let input = extra_projectile_inputs::decode(&o).unwrap();
        let selection = input.select_event(0).unwrap();
        assert!(selection.include_base_actions, "base is a dependency, not a fabricated empty list");
        assert_eq!(selection.extra_array.unwrap().as_ref(), &o.fields["_actions"]);
    }
    // A present serialization wrapper is distinct from a null ActionArray.
    o.fields["_actions"] = json!({"SerializedState":null,"SerializedObjectReferences":null});
    assert!(extra_projectile_inputs::decode(&o).unwrap().select_event(0).unwrap().extra_array.is_some());
}

#[test]
fn exact_source_identity_and_malformed_members_refuse() {
    for key in ["_actionEvent", "_overwriteAbilityActions", "_actions"] {
        let mut o = object(); o.fields.as_object_mut().unwrap().remove(key);
        assert!(extra_projectile_inputs::decode(&o).is_err(), "{key}");
    }
    for (key, value) in [("_actionEvent", json!(2147483648_i64)), ("_actionEvent", json!(1.5)),
        ("_overwriteAbilityActions", json!(2)), ("_actions", json!([])),
        ("_actions", json!({"SerializedState":"[]"})),
        ("_actions", json!({"SerializedState":0,"SerializedObjectReferences":[]}))] {
        let mut o = object(); o.fields[key] = value; assert!(extra_projectile_inputs::decode(&o).is_err());
    }
    let mut o = object(); o.fields["_newMember"] = json!(1); assert!(extra_projectile_inputs::decode(&o).is_err());
    let o = object();
    assert!(extra_projectile_inputs::resolve(&[o.clone()], "unknown/path").is_err());
    assert!(extra_projectile_inputs::resolve(&[o.clone(), o.clone()], &o.path).unwrap_err().contains("ambiguous"));
    let mut other = o.clone(); other.class = "BslimeTalent_1".into(); assert!(extra_projectile_inputs::decode(&other).is_err());
    let mut other = o.clone(); other.scope = "unknown".into(); assert!(extra_projectile_inputs::decode(&other).is_err());
    let mut other = o.clone(); other.prefab = "wrong_prefab".into(); assert!(extra_projectile_inputs::decode(&other).is_err());
}

#[test]
fn full_census_keeps_all_36_objects_and_both_event_zero_variants() {
    let objects = records(); assert_eq!(objects.len(), 36);
    let mut counts = std::collections::BTreeMap::new();
    let mut variants = std::collections::BTreeSet::new();
    for o in objects {
        *counts.entry(o.scope.clone()).or_insert(0) += 1;
        let plan = extra_projectile_inputs::load(&o.path).unwrap();
        assert_eq!((plan.input.path_id, plan.input.component_ordinal), (o.path_id, o.component_ordinal));
        assert_eq!(plan.input.actions.unwrap().as_ref(), &o.fields["_actions"]);
        let event = o.fields["_actionEvent"].as_i64().unwrap() as i32;
        let overwrite = o.fields["_overwriteAbilityActions"].as_i64().unwrap() == 1;
        assert!(plan.selections[&event].extra_array.is_some());
        assert_eq!(plan.selections[&0].include_base_actions, !overwrite);
        if event == 0 { variants.insert(overwrite); assert_eq!(plan.selections.len(), 1); }
        else { assert_eq!(plan.selections.len(), 2); }
    }
    assert_eq!(counts, [("enemies".into(),17),("operators".into(),5),("skills".into(),6),("traps".into(),8)].into());
    assert_eq!(variants, [false,true].into());
}

#[test]
fn shared_component_compiler_consumes_selection_stage_but_keeps_complete_cast_refusal() {
    for o in records().into_iter().filter(|o| o.scope != "skills") {
        // This compiler-stage fixture supplies only the class/path consumed
        // here; it is not a synthetic runnable battle or a prefab restoration.
        let c = crate::prefab::Comp { path: o.path.clone(), class: CLASS.into(), kind: "ability".into(), ..Default::default() };
        let p = crate::prefab::EnemyPrefab { comps: vec![c], ..Default::default() };
        let compile = || { let mut plan = crate::component::CompPlan::default();
            crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, o.scope == "operators"); plan };
        let current = compile();

        assert_eq!(current.extra_projectile_plans[&o.path], extra_projectile_inputs::load(&o.path).unwrap());

        assert!(current.refused.iter().any(|s| s.contains(&o.path) && s.contains("Preprocess0600f683/RegisterActions06011714")));

    }
}

#[test]
fn real_enemy_prefabs_and_skill_asset_compiler_share_the_source_records() {
    let (b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    for o in records().into_iter().filter(|o| o.scope == "enemies" || o.scope == "skills") {
        if o.scope == "enemies" {
            let mut t = b.level.enemies[0].clone(); t.prefab = o.prefab.clone(); t.talent_bb.clear();
            let plan = crate::component::compile(&t, &|_| false);
            assert_eq!(plan.extra_projectile_plans[&o.path].input.path_id, o.path_id);
        } else {
            let plans = extra_projectile_inputs::load_skill(&o.prefab).unwrap();
            assert_eq!(plans[&o.path].input.path_id, o.path_id);
            let err = crate::opskill::compile(None, &o.prefab, &json!({})).unwrap().unwrap_err();
            assert!(err.contains("RangedExtra"),"missing level data must still refuse: {err}");

            assert_eq!(extra_projectile_inputs::load_skill(&format!("{}[variant]",o.prefab)).unwrap(),plans);
        }
    }
    assert!(extra_projectile_inputs::load_skill("unknown_asset").is_err());
    assert!(crate::opskill::compile(None,"unknown_asset",&json!({})).is_none());
}

#[test]
fn real_trap_assets_reach_the_shared_compiler_and_keep_casts_refused() {
    let data = crate::c10e_tests::data().expect("gamedata");
    let (battle, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    let mut present = 0;
    let mut missing = 0;
    for o in records().into_iter().filter(|o| o.scope == "traps") {
        let Some(raw) = crate::predefined_assets::entity(&o.prefab) else {
            // The selection table is not a complete Character/Token prefab.
            // Missing upstream assets must still refuse in the real producer.
            let mut level = battle.level.clone();
            level.predefined = vec![crate::data::PredefinedInst {
                alias: "extra-input-test".into(), key: o.prefab.clone(), hidden: false,
                raw: json!({}), cell: crate::data::Cell { row: 0, col: 0 },
                direction: 0, level: 1, phase: 0, potential_rank: 0,
                skill_index: 0, main_skill_lvl: 1, token: true,
                executed: false, creation_refusal: None,
            }];
            let mut operators = Vec::new();
            assert!(crate::predefined::plan(data, &mut level, &mut operators).is_empty());
            assert!(operators.is_empty());
            assert!(!level.predefined[0].executed);
            assert_eq!(level.predefined[0].creation_refusal.as_deref(), Some("no extracted prefab"));
            missing += 1;
            continue;
        };
        present += 1;
        let prefab = crate::predefined_assets::prefab(raw);
        assert!(prefab.comps.iter().any(|c| c.path == o.path && c.class == CLASS));
        let compile = || {
            let mut plan = crate::component::CompPlan::default();
            // predefined::source_template uses this exact raw adapter and entry.
            crate::component::compile_prefab(None, &[], &prefab, &|_| false, &mut plan, true);
            plan
        };
        let current = compile();

        assert_eq!(current.extra_projectile_plans[&o.path], extra_projectile_inputs::load(&o.path).unwrap());
        assert!(current.refused.iter().any(|r| r.contains(&o.path) && r.contains("Preprocess0600f683/RegisterActions06011714")));

    }
    assert_eq!((present, missing), (3, 5), "only three objects have the full predefined producer input");
}

#[test]
fn unknown_component_input_refuses_without_a_fabricated_selection_plan() {
    let path = "missing_unit/Mode/Extra";
    let p = crate::prefab::EnemyPrefab {
        comps: vec![crate::prefab::Comp { path: path.into(), class: CLASS.into(), kind: "ability".into(), ..Default::default() }],
        ..Default::default()
    };
    let mut plan = crate::component::CompPlan::default();
    crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, true);
    assert!(plan.extra_projectile_plans.is_empty());
    assert!(plan.refused_attacks[path].contains("exact source object missing"));
    assert!(plan.refused.iter().any(|r| r.contains(path) && r.contains("exact source object missing")));
    assert!(plan.abilities.is_empty());
}
