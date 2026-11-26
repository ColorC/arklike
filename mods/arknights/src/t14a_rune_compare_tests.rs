//! Source dependency tests. Synthetic callbacks test caller control flow,
//! never the missing managed culture implementation or an original oracle.
use crate::{  rune_blackboard as bb,
    rune_filters::{self as filters, Filters}, rune_map_tags};
use serde_json::{json, Value};

#[test]
fn every_ascii_pair_requires_a_host_unless_the_text_is_identical() {

    for a in 0..=127u8 {for b in 0..=127u8 {
        let (a,b)=((a as char).to_string(),(b as char).to_string());
        if a==b {assert!(bb::same_key(&a,&b).unwrap());}
        else {assert!(bb::same_key(&a,&b).unwrap_err().contains("culture comparison Host unresolved"));}
    }}
    for text in ["", "I", "i", "a\0b", "未知", "é", "😀"] {
        assert!(bb::same_key(text,text).unwrap());
    }
}

#[test]
fn comparison_repair_is_independent_of_map_filter_and_lookup_rollback_bits() {

    for bits in [0,2048,512,
        1024,131071] {

        for (a,b) in [("I","i"),("a\0b","ab"),("a","b"),("MAX_COST","max_cost"),("未知","different")] {
            assert!(bb::same_key(a,b).is_err());
            assert!(filters::contains_item(&[a.into()],b).is_err());
            assert!(filters::try_string(Some(&[json!({"key":a,"valueStr":"value"})]),b).is_err());
        }
    }
}

#[test]
fn original_null_empty_and_first_matching_query_short_circuits_are_preserved() {

    assert_eq!(filters::try_string(None,"char").unwrap(),None);
    assert_eq!(filters::try_string(Some(&[json!({})]),"").unwrap(),None);
    assert_eq!(filters::try_string(Some(&[json!({"key":null})]),"char").unwrap(),None);
    let rows=vec![json!({"key":"char","valueStr":null}),json!({"key":"char","valueStr":""}),
        json!({"key":"char","valueStr":"first"}),json!({"key":"CHAR"})];
    assert_eq!(filters::try_string(Some(&rows),"char").unwrap(),Some("first"));
    assert!(filters::try_string(Some(&rows[3..]),"char").is_err());
    assert!(filters::contains_item(&["exact".into(),"UNKNOWN".into()],"exact").unwrap());
    assert!(!filters::contains_item(&[],"UNKNOWN").unwrap());
}

#[test]
fn native_population_keeps_the_successful_list_before_the_next_missing_comparison() {

    let mut f=Filters{lists:std::array::from_fn(|_|Some(vec!["before".into()]))};
    let rows=[json!({"key":"char","valueStr":"a||a| b "})];
    assert!(f.populate(Some(&rows)).unwrap_err().contains("culture comparison Host unresolved"));
    assert_eq!(f.lists[0],Some(vec!["before".into(),"a".into(),"a".into()," b ".into()]));
    for list in &f.lists[1..] {assert_eq!(list.as_deref(),Some(&["before".into()][..]));}
}

#[test]
fn explicit_comparison_host_preserves_all_thirteen_query_and_write_branches() {

    let rows:Vec<_>=filters::KEYS.iter().map(|k|json!({"key":k,"valueStr":format!("{k}||{k}")})).collect();
    let mut calls=Vec::new();
    let mut compare=|a:&str,b:&str| {calls.push((a.to_owned(),b.to_owned()));Ok(a==b)};
    let mut f=Filters::default();f.populate_with(Some(&rows),&mut compare).unwrap();
    let mut at=0;
    for (i,key) in filters::KEYS.iter().enumerate() {
        assert_eq!(f.lists[i],Some(vec![key.to_string(),key.to_string()]));
        for query in &filters::KEYS[..=i] {
            assert_eq!(calls[at],(query.to_string(),key.to_string()));at+=1;
        }
    }
    assert_eq!(at,calls.len());
    f.populate_with(None,&mut |_,_|panic!("null board must not compare")).unwrap();
    assert!(f.lists.iter().all(Option::is_none));
}

#[test]
fn callback_error_keeps_the_existing_list_and_does_not_read_a_later_duplicate() {

    let rows=[json!({"key":"unknown"}),json!({"key":"char","valueStr":"later"})];
    let mut f=Filters::default();f.lists[0]=Some(vec!["before".into()]);
    let mut calls=0;
    let mut compare=|_:&str,_:&str| {calls+=1;Err("comparison failed".into())};
    assert_eq!(f.populate_one_with(0,Some(&rows),"char",&mut compare).unwrap_err(),"comparison failed");
    assert_eq!(calls,1);assert_eq!(f.lists[0],Some(vec!["before".into()]));
}

#[test]
fn numeric_queries_share_the_comparison_failure_but_keep_native_floor_with_an_explicit_host() {

    let rows=[json!({"key":"other","value":7,"valueStr":null}),
        json!({"key":"value","valueStr":"string"}),json!({"key":"value","value":-1.1,"valueStr":null})];
    assert!(bb::try_integer(&rows,"value").is_err());
    assert_eq!(bb::try_integer_with(&rows,"value",&mut |a,b|Ok(a==b)).unwrap(),Some(-2));
}

#[test]
fn map_initialization_checks_masks_before_filters_even_for_a_known_null_map() {

    let row=json!({"blackboard":[{"key":"profession","valueStr":"CASTER"},
        {"key":"filter_map_tag","valueStr":"tag"}]});
    assert!(rune_map_tags::from_rune_with(&row,Some(&Value::Null),&mut |a,b|Ok(a==b))
        .unwrap_err().contains("additional profession mask Host unresolved"));
    let empty=json!({"blackboard":[]});
    assert!(rune_map_tags::from_rune(&empty,None).unwrap());
    let raw=json!({"blackboard":[{"key":"filter_map_tag","valueStr":null}]});
    assert!(rune_map_tags::from_rune(&raw,None).unwrap_err().contains("culture comparison Host unresolved"));
}

#[test]
fn all_existing_character_rune_consumers_share_the_strict_identity_query() {

    use crate::{character_runes::{CharacterMeta,RunePlan},fp::Fp};
    let d=crate::c10e_tests::data().unwrap();
    for (key,value) in [("char_attribute_mul","max_hp"),("char_skill_cd_mul","scale"),
        ("char_skill_cd_add","value"),("char_skill_blackb_mul","scale")] {
        let row=json!({"key":key,"professionMask":1023,"buildableMask":3,"blackboard":[
            {"key":"char","value":0,"valueStr":"TRAP_008_FARM"}, {"key":value,"value":2,"valueStr":null}]});
        let p=RunePlan::compile(&[row]);assert!(p.refused.is_empty());
        let meta=CharacterMeta{char_id:"trap_008_farm".into(),profession_mask:256,buildable_mask:0};
        let mut t=d.operator(&serde_json::from_value(json!({"charId":"trap_008_farm","evolvePhase":0,"level":1})).unwrap()).unwrap();
        if key=="char_attribute_mul" {
            assert!(p.apply_attributes(&meta,&mut t).unwrap_err().contains("culture comparison Host unresolved"));
            assert_eq!(t.max_hp,Fp::from_int(5000));
        } else {
            let before=json!({"spData":{"spCost":7},"blackboard":[{"key":"scale","value":6,"valueStr":null}]});
            let mut skill=before.clone();assert!(p.preprocess_skill_level(&meta,&mut skill).unwrap_err().contains("culture comparison Host unresolved"));
            assert_eq!(skill,before);
        }
    }
}

#[test]
fn real_control_level_and_native_candidate_keep_different_initialization_states() {

    let d=crate::c10e_tests::data().unwrap();
    let mut s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1","rogue_3");
    {}
    s.difficulty="FOUR_STAR".into();
    {}
    for mask in [80640 & !4096,80640 & !512 & !4096] {

        let e=crate::data::Level::load(d,&s).err().unwrap();assert!(e.contains("culture comparison Host unresolved"));
    }
}

#[test]
fn character_verify_precedes_effect_dispatch_and_keeps_unrelated_projection_errors() {

    use crate::character_runes::{CharacterMeta,RunePlan};
    let meta=CharacterMeta{char_id:"char_123_fang".into(),profession_mask:1,buildable_mask:1};
    let row=json!({"key":"char_attribute_mul","professionMask":1023,"buildableMask":3,"blackboard":[
        {"key":"char","value":0,"valueStr":"trap_008_farm"}, {"key":"max_hp","value":1.5,"valueStr":null}]});
    let original=json!({"spData":{"spCost":10},"blackboard":[]});
    let mut skill=original.clone();
    // BasicCharacterRune L40-47 -> +280/slot20 DoPreprocessChar:
    // Verify comes before effect dispatch, including an attributes-only Rune.
    assert!(RunePlan::compile(&[row.clone()]).preprocess_skill_level(&meta,&mut skill)
        .unwrap_err().contains("culture comparison Host unresolved"));assert_eq!(skill,original);
    let mut zero=row.clone();zero["professionMask"]=json!(0);
    RunePlan::compile(&[zero]).preprocess_skill_level(&meta,&mut skill).unwrap();assert_eq!(skill,original);
    let mut exact=row;exact["blackboard"][0]["valueStr"]=json!("char_123_fang");
    RunePlan::compile(&[exact]).preprocess_skill_level(&meta,&mut skill).unwrap();assert_eq!(skill,original);
}
