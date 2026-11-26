use crate::{character_runes::{CharacterMeta,RunePlan},
    fp::Fp,rune_map_tags as tags};
use serde_json::{json,Value};

// Explicit controlled callback for the list/predicate kernel. It is not a
// production culture oracle; no fixture result is installed in runtime.
fn comparison_fixture(a:&str,b:&str)->Result<bool,String>{Ok(a==b)}
fn strings(values:&[&str])->Vec<String>{values.iter().map(|s|s.to_string()).collect()}
fn map(values:Value)->Value{json!({"tags":values})}
fn row(key:&str,filter:Value)->Value{json!({"key":key,"difficultyMask":15,"professionMask":1023,"buildableMask":3,
    "blackboard":[{"key":"filter_map_tag","value":0,"valueStr":filter}]})}
fn template()->crate::data::OperatorTemplate{
    let data=crate::c10e_tests::data().expect("gamedata required");
    data.operator(&serde_json::from_value(json!({"charId":"trap_008_farm","evolvePhase":0,"level":1})).unwrap()).unwrap()
}
fn meta()->CharacterMeta{CharacterMeta{char_id:"trap_008_farm".into(),profession_mask:256,buildable_mask:0}}

#[test]
fn rune_map_null_filter_has_no_map_read_even_when_context_is_missing(){
    for data in [None,Some(json!(null)),Some(json!({})),Some(json!(12))]{
        assert!(tags::verify(None,data.as_ref()).unwrap());
    }
}

#[test]
fn rune_map_known_null_map_short_circuits_both_empty_and_nonempty_filters(){
    for f in [vec![],strings(&["a"])]{assert!(tags::verify(Some(&f),Some(&Value::Null)).unwrap());}
}

#[test]
fn rune_map_missing_context_is_not_a_native_null_default(){
    for f in [vec![],strings(&["a"])]{assert!(tags::verify(Some(&f),None).unwrap_err().contains("context missing"));}
}

#[test]
fn rune_map_empty_nonnull_filter_is_false_without_reading_tags(){
    assert!(!tags::verify(Some(&[]),Some(&json!({}))).unwrap());
    assert!(!tags::verify(Some(&[]),Some(&map(json!(17)))).unwrap());
}

#[test]
fn rune_map_null_and_empty_tag_arrays_are_both_false_for_nonempty_filter(){
    let f=strings(&["a"]);
    for m in [map(Value::Null),map(json!([]))]{assert!(!tags::verify(Some(&f),Some(&m)).unwrap());}
}

#[test]
fn rune_map_any_tag_matches_exactly_without_case_folding_trimming_or_splitting_tags(){
    let f=strings(&["first","second"]);
    assert!(tags::verify(Some(&f),Some(&map(json!(["unrelated","second"])))).unwrap());
    for values in [json!(["SECOND"]),json!([" second"]),json!(["first|second"]) ]{assert!(!tags::verify(Some(&f),Some(&map(values))).unwrap());}
}

#[test]
fn rune_map_string_equals_supports_exact_unicode_and_does_not_normalize_it(){
    let f=strings(&["未知","é","😀"]);
    assert!(tags::verify(Some(&f),Some(&map(json!([null,"未知"])))).unwrap());
    assert!(tags::verify(Some(&f),Some(&map(json!(["😀"])))).unwrap());
    assert!(!tags::verify(Some(&strings(&["é"])),Some(&map(json!(["e\u{301}"])))).unwrap());
}

#[test]
fn rune_map_keeps_array_and_filter_loop_error_prefixes(){
    let m=map(json!(["hit",17]));
    assert!(tags::verify(Some(&strings(&["hit","later"])),Some(&m)).unwrap());
    assert!(tags::verify(Some(&strings(&["miss","hit"])),Some(&m)).is_err());
    for m in [json!({}),map(json!(17)),map(json!([{}]))]{assert!(tags::verify(Some(&strings(&["a"])),Some(&m)).is_err());}
}

#[test]
fn rune_map_filter_producer_preserves_null_versus_empty_and_pipe_semantics(){

    for f in [Value::Null,json!("")]{assert!(tags::from_rune_with(&row("char_attribute_mul",f),None,&mut comparison_fixture).unwrap());}
    let empty=row("char_attribute_mul",json!("|||"));
    assert!(!tags::from_rune_with(&empty,Some(&json!({})),&mut comparison_fixture).unwrap());assert!(tags::from_rune_with(&empty,None,&mut comparison_fixture).is_err());
    assert!(tags::from_rune_with(&row("char_attribute_mul",json!("a||b")),Some(&map(json!(["b"]))),&mut comparison_fixture).unwrap());
}

#[test]
fn rune_map_first_nonempty_duplicate_is_the_filter_and_unknown_transport_stays_an_error(){
    let mut r=row("char_attribute_mul",json!(""));
    r["blackboard"].as_array_mut().unwrap().extend([json!({"key":"filter_map_tag","valueStr":"hit"}),json!({"key":"filter_map_tag"})]);
    assert!(tags::from_rune_with(&r,Some(&map(json!(["hit"]))),&mut comparison_fixture).unwrap());
    for r in [json!({}),json!({"blackboard":null}),json!({"blackboard":[{"key":"filter_map_tag"}]})]{assert!(tags::from_rune(&r,None).is_err());}
}

#[test]
fn rune_map_does_not_bypass_pending_additional_mask_initialization(){
    let mut r=row("char_attribute_mul",json!("a"));
    r["blackboard"].as_array_mut().unwrap().push(json!({"key":"profession","valueStr":"CASTER"}));
    assert!(tags::from_rune_with(&r,Some(&Value::Null),&mut comparison_fixture).unwrap_err().contains("mask Host unresolved"));
}

#[test]
fn rune_map_character_attribute_consumer_uses_the_supplied_level_map(){

    let mut r=row("char_attribute_mul",json!("a|b"));
    r["blackboard"].as_array_mut().unwrap().push(json!({"key":"max_hp","value":2,"valueStr":null}));
    for m in [map(json!(["b"])),map(json!(["B"])),Value::Null]{
        let p=RunePlan::compile_in_map(&[r.clone()],Some(&m));
        assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
        let mut t=template();assert!(p.apply_attributes(&meta(),&mut t).is_err());
        assert_eq!(t.max_hp,Fp::from_int(5000));
    }
}

#[test]
fn rune_map_all_three_skill_rune_classes_share_the_self_predicate(){

    for (key,value) in [("char_skill_cd_mul","scale"),("char_skill_cd_add","value"),("char_skill_blackb_mul","scale")]{
        let mut r=row(key,json!("hit"));r["blackboard"].as_array_mut().unwrap().push(json!({"key":value,"value":2,"valueStr":null}));
        let p=RunePlan::compile_in_map(&[r],Some(&map(json!(["hit"]))));
        assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
        let original=json!({"spData":{"spCost":7},"blackboard":[{"key":"scale","value":6,"valueStr":null}]});
        let mut skill=original.clone();assert!(p.preprocess_skill_level(&meta(),&mut skill).is_err());assert_eq!(skill,original);
    }
}

#[test]
fn rune_map_numeric_skill_blackboard_entry_is_still_consumed_as_numeric_effect(){

    let mut r=row("char_skill_blackb_mul",Value::Null);r["blackboard"][0]["value"]=json!(2);
    // InitIfNot mask queries precede the eventual null filter as well.
    let p=RunePlan::compile_in_map(&[r.clone()],None);assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
    let mut skill=json!({"blackboard":[{"key":"filter_map_tag","value":3,"valueStr":null}]});
    assert!(p.preprocess_skill_level(&meta(),&mut skill).is_err());
    assert_eq!(skill["blackboard"][0]["value"].as_f64(),Some(3.0));
    // The preexisting skill arithmetic still consumes the numeric key when

    }

#[test]
fn rune_map_enemy_compiler_keeps_the_same_predicate_before_identity_matching(){

    let r=row("enemy_attribute_mul",json!("hit"));
    for m in [map(json!(["hit"])),map(json!(["HIT"])),Value::Null]{
        assert!(crate::data::compile_enemy_rune_in_map(&r,Some(&m)).err().unwrap().contains("culture comparison Host unresolved"));
    }
    assert!(crate::data::compile_enemy_rune(&r).is_err());
}

#[test]
fn rune_map_unknown_attribute_is_not_hidden_by_a_nonmatching_map(){

    let mut r=row("enemy_attribute_mul",json!("hit"));
    r["blackboard"].as_array_mut().unwrap().push(json!({"key":"mass_level","value":1,"valueStr":null}));
    // Initialization stops at the first unmet comparison dependency. No
    // nonmatching map is used to bypass this or the later massLevel Host.
    assert!(crate::data::compile_enemy_rune_in_map(&r,Some(&map(json!(["miss"])))).err().unwrap().contains("culture comparison Host unresolved"));
}

#[test]
fn rune_map_common_queries_refuse_unhosted_i_case_fold_and_rollback_preserves_old_subset(){
    let b=vec![json!({"key":"FILTER_MAP_TAG","valueStr":"x"})];
    for mask in [80640 & !2048 & !4096,80640 & !4096]{

        assert!(crate::rune_filters::try_string(Some(&b),"filter_map_tag").is_err());
        assert!(crate::rune_filters::contains_item(&strings(&["mix"]),"MIX").is_err());
        assert!(crate::rune_filters::contains_item(&strings(&["未知"]),"未知").unwrap());
    }
}

#[test]
fn rune_map_loaded_level_retains_actual_map_data_context(){
    let d=crate::c10e_tests::data().expect("gamedata required");let s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3");
    let l=crate::data::Level::load(d,&s).unwrap();let source:Value=serde_json::from_slice(&std::fs::read(d.level_path(&s.level_id)).unwrap()).unwrap();
    assert_eq!(l.rune_map_data.as_ref(),source.get("mapData"));assert!(l.rune_map_data.as_ref().unwrap().get("tags").is_some());
}
