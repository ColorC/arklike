//! Serialized inputs are an actual shared-compiler stage, not cast completion.
use crate::around_target_inputs::{self, Object};

use serde_json::{json, Value};

fn records() -> Vec<Object> {
    let v: Value = serde_json::from_str(crate::rule_data_str!("around_target_inputs.json")).unwrap();
    serde_json::from_value(v["objects"].clone()).unwrap()
}
fn object() -> Object { records().remove(0) }

#[test]
fn census_preserves_both_enemy_modes_operator_and_two_skill_components() {
    let objects = records();
    assert_eq!(objects.len(), 5);
    assert_eq!(objects.iter().filter(|o| o.scope == "enemy").count(), 2);
    assert_eq!(objects.iter().filter(|o| o.scope == "operator").count(), 1);
    let mut counts = Vec::new();
    for o in objects {
        let input = around_target_inputs::resolve(&records(), &o.scope, &o.path).unwrap();
        assert_eq!((input.path_id, input.component_ordinal), (o.path_id, o.component_ordinal));
        assert_eq!(input.prefab, o.prefab);
        assert_eq!(input.base_fields, o.base_fields);
        assert_eq!(input.base_fields["_activeBuffs"], o.base_fields["_activeBuffs"]);
        assert_eq!(input.base_projectile_key.as_deref(), o.fields["_projectileKey"].as_str());
        assert_eq!(input.selector_reference.as_deref(), o.fields["_selector"]["$ref"].as_str());
        assert_eq!(input.projectile_around_radius.to_bits(), (o.fields["_projectileAroundRadius"].as_f64().unwrap() as f32).to_bits());
        if o.scope == "enemy" {
            assert!(input.clear_projectiles_when_detached);
            assert!(!input.create_new_projectile_when_cast_on_target);
        } else if o.scope == "operator" {
            assert!(!input.clear_projectiles_when_detached);
            assert!(input.create_new_projectile_when_cast_on_target);
        }
        counts.push(input.projectile_count);
    }
    counts.sort();
    assert_eq!(counts, [1, 1, 3, 3, 6], "do not overwrite per-mode or per-owner inputs");
}

#[test]
fn raw_single_and_int32_are_not_blackboard_values_or_ctor_defaults() {
    let mut o = object();
    for count in [i32::MIN, -1, 0, 1, i32::MAX] {
        o.fields["_projectileCnt"] = json!(count);
        for radius in [-0.25, 0.0, 0.1, 13.0] {
            o.fields["_projectileAroundRadius"] = json!(radius);
            let input = around_target_inputs::decode(&o).unwrap();
            assert_eq!(input.projectile_count, count);
            assert_eq!(input.projectile_around_radius.to_bits(), (radius as f32).to_bits());
        }
    }
}

#[test]
fn three_native_boolean_members_are_independent() {
    let mut o = object();
    for mask in 0..8 {
        let keys = ["_clearProjectilesWhenDetached", "_createNewProjectileWhenCastOnTarget", "_useCharacterDirectionAsForward"];
        for (i, key) in keys.iter().enumerate() { o.fields[*key] = json!((mask >> i) & 1); }
        let input = around_target_inputs::decode(&o).unwrap();
        assert_eq!(input.clear_projectiles_when_detached, mask & 1 != 0);
        assert_eq!(input.create_new_projectile_when_cast_on_target, mask & 2 != 0);
        assert_eq!(input.use_character_direction_as_forward, mask & 4 != 0);
        for (i, key) in keys.iter().enumerate() { o.fields[*key] = json!(mask & (1 << i) != 0); }
        assert_eq!(around_target_inputs::decode(&o).unwrap(), input);
    }
}

#[test]
fn nullable_dependencies_remain_nullable_and_inherited_buff_data_stays_intact() {
    let mut o = object();
    let original = around_target_inputs::decode(&o).unwrap();
    o.fields["_selector"] = Value::Null;
    o.fields["_projectileKey"] = Value::Null;
    o.base_fields["_activeBuffs"] = json!([null, {"buffKey":"first"}, {"buffKey":"second"}]);
    let input = around_target_inputs::decode(&o).unwrap();
    assert!(input.selector_reference.is_none() && input.base_projectile_key.is_none());
    assert_eq!(input.base_fields["_activeBuffs"], o.base_fields["_activeBuffs"]);
    assert_ne!(input.base_fields, original.base_fields);
    o.fields["_projectileKey"] = json!("");
    assert_eq!(around_target_inputs::decode(&o).unwrap().base_projectile_key.as_deref(), Some(""));
}

#[test]
fn malformed_and_missing_fields_refuse_instead_of_replacing_with_defaults() {
    for key in ["_projectileCnt", "_projectileAroundRadius", "_clearProjectilesWhenDetached",
        "_createNewProjectileWhenCastOnTarget", "_useCharacterDirectionAsForward", "_selector", "_projectileKey"] {
        let mut o = object(); o.fields.as_object_mut().unwrap().remove(key);
        assert!(around_target_inputs::decode(&o).is_err(), "{key}");
    }
    for (key, bad) in [("_projectileCnt", json!(2147483648_i64)), ("_projectileCnt", json!(1.5)),
        ("_projectileAroundRadius", json!(f64::MAX)), ("_projectileAroundRadius", Value::Null),
        ("_clearProjectilesWhenDetached", json!(2)), ("_createNewProjectileWhenCastOnTarget", Value::Null),
        ("_useCharacterDirectionAsForward", json!("false")), ("_projectileKey", json!(0)),
        ("_selector", json!({"$ref":"#SelfSelector"})), ("_selector", json!({"$ref":"x#"})),
        ("_selector", json!({"$ref":"x#SelfSelector", "extra": 1}))] {
        let mut o = object(); o.fields[key] = bad;
        assert!(around_target_inputs::decode(&o).is_err(), "{key}");
    }
    let mut o = object(); o.fields["_unknown"] = json!(1); assert!(around_target_inputs::decode(&o).is_err());
    let mut o = object(); o.base_fields = Value::Null; assert!(around_target_inputs::decode(&o).is_err());
}

#[test]
fn resolution_requires_the_exact_domain_class_and_object_identity() {
    let o = object();
    assert!(around_target_inputs::resolve(&[o.clone()], "operator", &o.path).is_err());
    assert!(around_target_inputs::resolve(&[o.clone()], &o.scope, "unknown/path").is_err());
    assert!(around_target_inputs::resolve(&[o.clone(), o.clone()], &o.scope, &o.path).unwrap_err().contains("ambiguous"));
    let mut wrong = o.clone(); wrong.class = "RangedAttack".into(); assert!(around_target_inputs::decode(&wrong).is_err());
    let mut wrong = o.clone(); wrong.prefab = "wrong_source".into(); assert!(around_target_inputs::decode(&wrong).is_err());
    let mut wrong = o.clone(); wrong.scope = "unknown".into(); assert!(around_target_inputs::decode(&wrong).is_err());
    let mut other = o.clone(); other.path.push_str("/second"); other.path_id += 1; other.fields["_projectileCnt"] = json!(9);
    assert_eq!(around_target_inputs::resolve(&[o.clone(), other.clone()], &o.scope, &other.path).unwrap().projectile_count, 9);
}

#[test]
fn real_enemy_and_operator_compilers_load_inputs_and_keep_cast_refusals() {
    let (battle, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    for o in records().into_iter().filter(|o| o.scope != "skill") {
        // EnemyTemplate stats are irrelevant to this exact serialized-object
        // stage. The real prefab is retained, including its two mode objects.
        let compile = || {
            if o.scope == "enemy" {
                let mut t = battle.level.enemies[0].clone(); t.prefab = o.prefab.clone(); t.talent_bb.clear();
                crate::component::compile(&t, &|_| false)
            } else {
                let comps = crate::opcomp::data().ops[&o.prefab].values()
                    .flat_map(|t| t.comps.iter()).cloned().collect();
                crate::component::compile_operator(&crate::prefab::EnemyPrefab { comps, ..Default::default() }, &[])
            }
        };
        let current = compile();

        assert_eq!(current.around_target_inputs[&o.path], around_target_inputs::decode(&o).unwrap());
        assert_eq!(current.around_target_inputs.len(), if o.scope == "enemy" { 2 } else { 1 });

        assert!(current.refused_attacks.contains_key(&o.path));
        assert!(current.refused.iter().any(|s| s.contains(&o.path) && s.contains("DoSetData06016151 blackboard")));

    }
    // Unknown source records are rejected by the shared production entry,
    // including when the Comp itself has plausible scalar fields.
    let mut c = crate::opcomp::data().ops["char_4134_cetsyr"]["1"].comps.iter()
        .find(|c| c.class == "AroundTargetRangedAttack").unwrap().clone();
    c.path.push_str("/not_in_source");
    let p = crate::prefab::EnemyPrefab { comps: vec![c], ..Default::default() };
    let plan = crate::component::compile_operator(&p, &[]);
    assert!(plan.around_target_inputs.is_empty());
    assert!(plan.refused.iter().any(|s| s.contains("AroundTarget exact source object missing")));
}

#[test]
fn skill_inputs_and_real_skill_compiler_require_selected_level_operands() {
    let objects: Vec<_> = records().into_iter().filter(|o| o.scope == "skill").collect();
    assert_eq!(objects.len(), 2);
    assert!(objects.iter().any(|o| around_target_inputs::decode(o).unwrap().use_character_direction_as_forward));
    for o in objects {
        let inputs = around_target_inputs::load_skill(&o.prefab).unwrap();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[&o.path], around_target_inputs::decode(&o).unwrap());
        let error = crate::opskill::compile(None, &o.prefab, &json!({})).unwrap().unwrap_err();
        assert!(error.contains("orbit"), "selected level operands remain required: {error}");

        let variant = format!("{}[variant]", o.prefab);
        assert_eq!(around_target_inputs::load_skill(&variant).unwrap(), inputs);
        assert!(crate::opskill::compile(None, &variant, &json!({})).unwrap().is_err());
    }
    assert!(around_target_inputs::load_skill("missing_skill_asset").is_err());
    assert!(crate::opskill::compile(None, "missing_skill_asset", &json!({})).is_none());
}
