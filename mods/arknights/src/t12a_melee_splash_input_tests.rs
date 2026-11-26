//! Input loading is a real component-compiler stage, not cast completion.

use crate::melee_splash_inputs::{self, Object};
use serde_json::{json,Value};

fn records()->Vec<(String,Object)> {
    let v:Value=serde_json::from_str(crate::rule_data_str!("melee_splash_inputs.json")).unwrap();
    v["objects"].as_object().unwrap().iter().flat_map(|(key,objects)|
        objects.as_array().unwrap().iter().map(move |o|(key.clone(),serde_json::from_value(o.clone()).unwrap()))).collect()
}
fn object()->Object {records().remove(0).1}

#[test]
fn every_actual_component_keeps_its_own_identity_and_member_values() {
    let records=records();assert_eq!(records.len(),4,"actual components, not the six summary records");
    for(prefab,o)in records {
        let p=crate::prefab::get().enemy(&prefab).unwrap();
        assert!(p.comps.iter().any(|c|c.path==o.path&&c.class==o.class));
        let loaded=melee_splash_inputs::load(&prefab,&o.path).unwrap();
        assert_eq!((loaded.path_id,loaded.component_ordinal),(o.path_id,o.component_ordinal));
        assert_eq!(loaded.splash_atk_scale,o.fields["_splashAtkScale"].as_f64().unwrap()as f32);
        assert_eq!(loaded.splash_atk_scale_key.as_deref(),Some("atk_scale_2"));
        assert!(loaded.interrupt_spell_if_input_target_dead&&loaded.use_dynamic_attack_type());
        assert_eq!(loaded.active_buffs_to_main_target(),Some(&[][..]));
        assert_eq!(loaded.active_buffs_to_splash_target(),Some(&[][..]));
        assert_eq!(loaded.base_fields,o.base_fields);
    }
}

#[test]
fn main_and_splash_getters_preserve_distinct_lists_null_and_empty() {
    let mut o=object();
    o.fields["_activeBuffsToMainTarget"]=json!([{"useDB":true,"buffKey":"main"},null]);
    o.fields["_activeBuffsToSplashTarget"]=json!([{"useDB":false,"buffKey":"splash","blackboard":[{"key":"x","value":2}]}]);
    let input=melee_splash_inputs::decode(&o).unwrap();
    assert_eq!(input.active_buffs_to_main_target().unwrap(),o.fields["_activeBuffsToMainTarget"].as_array().unwrap());
    assert_eq!(input.active_buffs_to_splash_target().unwrap(),o.fields["_activeBuffsToSplashTarget"].as_array().unwrap());
    o.fields["_activeBuffsToMainTarget"]=Value::Null;
    o.fields["_activeBuffsToSplashTarget"]=json!([]);
    let other=melee_splash_inputs::decode(&o).unwrap();
    assert!(other.active_buffs_to_main_target().is_none());
    assert_eq!(other.active_buffs_to_splash_target(),Some(&[][..]));
    assert_eq!(input.active_buffs_to_main_target().unwrap()[0]["buffKey"],"main","a later instance cannot overwrite this input");
}

#[test]
fn scalar_loading_does_not_guess_blackboard_resolution_or_clamp_the_raw_single() {
    let mut o=object();o.fields["_splashAtkScale"]=json!(-0.25);o.fields["_splashAtkScaleKey"]=Value::Null;
    o.fields["_interruptSpellIfInputTargetDead"]=json!(false);
    let n=melee_splash_inputs::decode(&o).unwrap();
    assert_eq!(n.splash_atk_scale,-0.25);assert!(n.splash_atk_scale_key.is_none());assert!(!n.interrupt_spell_if_input_target_dead);
    o.fields["_splashAtkScale"]=json!(0.1);o.fields["_splashAtkScaleKey"]=json!("");
    o.fields["_interruptSpellIfInputTargetDead"]=json!(1);
    let n=melee_splash_inputs::decode(&o).unwrap();
    assert_eq!(n.splash_atk_scale.to_bits(),0.1f32.to_bits());assert_eq!(n.splash_atk_scale_key.as_deref(),Some(""));
    assert!(n.interrupt_spell_if_input_target_dead);
}

#[test]
fn incomplete_or_malformed_members_never_become_default_or_empty_inputs() {
    for key in ["_splashAtkScale","_splashAtkScaleKey","_interruptSpellIfInputTargetDead","_activeBuffsToMainTarget","_activeBuffsToSplashTarget","_selector"] {
        let mut o=object();o.fields.as_object_mut().unwrap().remove(key);assert!(melee_splash_inputs::decode(&o).is_err(),"{key}");
    }
    for(key,value)in [("_splashAtkScale",json!(f64::MAX)),("_splashAtkScale",Value::Null),
        ("_splashAtkScaleKey",json!(1)),("_interruptSpellIfInputTargetDead",json!(2)),
        ("_activeBuffsToMainTarget",json!([7])),("_activeBuffsToSplashTarget",json!({})),
        ("_selector",json!({"$ref":""})),("_selector",json!({"$ref":"x#","extra":1}))] {
        let mut o=object();o.fields[key]=value;assert!(melee_splash_inputs::decode(&o).is_err(),"{key}");
    }
    let mut o=object();o.fields["_unreadNewMember"]=json!(1);assert!(melee_splash_inputs::decode(&o).is_err());
    let mut o=object();o.base_fields=Value::Null;assert!(melee_splash_inputs::decode(&o).is_err());
}

#[test]
fn identity_resolution_rejects_missing_wrong_class_and_ambiguous_components() {
    let o=object();assert!(melee_splash_inputs::resolve(&[o.clone()],"not/the/source/path").is_err());
    assert!(melee_splash_inputs::resolve(&[o.clone(),o.clone()],&o.path).unwrap_err().contains("ambiguous"));
    assert!(melee_splash_inputs::load("prefab_not_in_input",&o.path).is_err());
    let mut wrong=o.clone();wrong.class="MeleeAttack".into();assert!(melee_splash_inputs::decode(&wrong).is_err());
    let mut none=o.clone();none.fields["_selector"]=Value::Null;
    assert!(melee_splash_inputs::decode(&none).unwrap().selector_reference.is_none(),"null serialized dependency is not a resolved selector");
}

#[test]
fn real_component_compiler_loads_all_objects_but_never_admits_the_unclosed_cast() {
    let(b,_)=crate::c21_tests::battle_with_enemy().expect("gamedata");
    for(prefab,o)in records() {
        // Only the prefab-selection input is under test; owner stats and
        // other fields are irrelevant to this serialized-member stage.
        let mut template=b.level.enemies[0].clone();template.prefab=prefab.clone();template.talent_bb.clear();
        let plan=crate::component::compile(&template,&|_|false);

        let loaded=plan.melee_splash_inputs.get(&o.path).expect("real compile loads the exact source object");

        assert!(plan.refused_attacks.contains_key(&o.path));
        assert!(plan.refused.iter().any(|r|r.contains("dynamic attackType=true")&&r.contains("06017a43")));

        assert!(loaded.use_dynamic_attack_type());
    }
}
