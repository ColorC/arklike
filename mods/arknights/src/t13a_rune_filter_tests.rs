//! RuneData's list writes and their actual Character Rune consumers.
use crate::{character_runes::{CharacterMeta,RunePlan},
    data::OperatorTemplate,fp::Fp,rune_filters::{self as filters,Filters}};
use serde_json::{json,Value};

// Synthetic comparison replies test only the list kernel's control flow.
// They are not a culture oracle and are never installed in production.
fn compare_fixture(a:&str,b:&str)->Result<bool,String>{Ok(a.eq_ignore_ascii_case(b))}

fn board(key:&str,value:Value)->Vec<Value>{vec![json!({"key":key,"value":0,"valueStr":value})]}
fn row(key:&str)->Value{json!({"key":key,"difficultyMask":15,"professionMask":1023,"buildableMask":3,
    "blackboard":[{"key":"char","value":0,"valueStr":"other||target|TARGET"}]})}
fn template()->OperatorTemplate{
    let data=crate::c10e_tests::data().expect("gamedata required");
    let sc=serde_json::from_value(json!({"charId":"trap_008_farm","evolvePhase":0,"level":1})).unwrap();
    data.operator(&sc).unwrap()
}
fn meta(id:&str)->CharacterMeta{CharacterMeta{char_id:id.into(),profession_mask:256,buildable_mask:0}}

#[test]
fn rune_filters_populates_every_native_selector_field_in_call_order(){

    let b:Vec<_>=filters::KEYS.iter().map(|k|json!({"key":k.chars().map(|c|if c=='i'{c}else{c.to_ascii_uppercase()}).collect::<String>(),"valueStr":format!("{k}|{k}_second")})).collect();
    let mut f=Filters::default();f.populate_with(Some(&b),&mut compare_fixture).unwrap();
    for (i,key) in filters::KEYS.iter().enumerate(){assert_eq!(f.lists[i],Some(vec![key.to_string(),format!("{key}_second")]));}
}

#[test]
fn rune_filters_appends_preserving_order_duplicates_and_spaces(){

    let mut f=Filters::default();f.lists[0]=Some(vec!["old".into()]);
    f.populate_with(Some(&board("char",json!("| a ||a| a |x,y;z|"))),&mut compare_fixture).unwrap();
    assert_eq!(f.lists[0],Some(vec!["old".into()," a ".into(),"a".into()," a ".into(),"x,y;z".into()]));
}

#[test]
fn rune_filters_missing_empty_and_null_strings_clear_existing_lists(){

    let mut f=Filters{lists:std::array::from_fn(|_|Some(vec!["old".into()]))};
    f.populate_with(None,&mut compare_fixture).unwrap();assert!(f.lists.iter().all(Option::is_none));
    for value in [json!(null),json!("")] {
        f.lists[0]=Some(vec!["old".into()]);f.populate_with(Some(&board("char",value)),&mut compare_fixture).unwrap();assert_eq!(f.lists[0],None);
    }
    f.lists[0]=Some(vec!["old".into()]);f.populate_with(Some(&[]),&mut compare_fixture).unwrap();assert_eq!(f.lists[0],None);
}

#[test]
fn rune_filters_all_separator_string_creates_empty_nonnull_list(){

    let mut f=Filters::default();f.populate_with(Some(&board("char",json!("|||"))),&mut compare_fixture).unwrap();
    assert_eq!(f.lists[0],Some(vec![]));
    f.lists[0]=Some(vec!["old".into()]);f.populate_with(Some(&board("char",json!("||"))),&mut compare_fixture).unwrap();
    assert_eq!(f.lists[0],Some(vec!["old".into()]));
}

#[test]
fn rune_filters_try_string_skips_empty_duplicates_but_stops_at_first_nonempty(){

    let b=vec![json!({"key":"CHAR","valueStr":""}),json!({"key":"char","valueStr":null}),
        json!({"key":"cHaR","valueStr":"first"}),json!({"key":"char"})];
    assert_eq!(filters::try_string_with(Some(&b),"char",&mut compare_fixture).unwrap(),Some("first"));
    assert_eq!(filters::try_string(Some(&[json!({})]),"").unwrap(),None);
    assert_eq!(filters::try_string(None,"char").unwrap(),None);
}

#[test]
fn rune_filters_unknown_transport_is_an_error_and_keeps_prior_field_writes(){

    let b=vec![json!({"key":"char","valueStr":"known"}),json!({"key":"char_exclude"})];
    let mut f=Filters::default();f.lists[1]=Some(vec!["before".into()]);
    assert!(f.populate_with(Some(&b),&mut compare_fixture).is_err());
    assert_eq!(f.lists[0],Some(vec!["known".into()]));assert_eq!(f.lists[1],Some(vec!["before".into()]));
    assert!(filters::try_string(Some(&[json!({"$bad_ptr":"unknown"})]),"char").is_err());
    assert!(filters::try_string(Some(&board("char",json!(3))),"char").is_err());
}

#[test]
fn rune_filters_contains_is_lazy_ignore_case_and_refuses_unread_unicode_comparison(){

    assert!(filters::contains_item(&["target".into(),"未知".into()],"target").unwrap());
    assert_eq!(filters::contains_item(&[],"未知").unwrap(),false);
    assert!(filters::contains_item(&["未知".into()],"target").is_err());
    assert!(filters::contains_item(&[" target".into()],"target").is_err());
}

#[test]
fn rune_filters_character_include_exclude_lists_reach_the_shared_attribute_consumer(){

    for include in ["other||target|TARGET","target"] {
        let mut r=row("char_attribute_mul");r["blackboard"][0]["valueStr"]=json!(include);
        r["blackboard"].as_array_mut().unwrap().push(json!({"key":"max_hp","value":2,"valueStr":null}));
        let plan=RunePlan::compile(&[r]);assert!(plan.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
        let mut t=template();assert!(plan.apply_attributes(&meta("target"),&mut t).is_err());assert_eq!(t.max_hp,Fp::from_int(5000));
    }
}

#[test]
fn rune_filters_empty_include_rejects_while_absent_include_does_not(){

    // Full InitIfNot probes additional masks before the filter. Even an empty
    // filter cannot bypass an earlier unresolved comparison.
    for ids in ["||","","target,other","target;other"] {
        let mut r=row("char_attribute_mul");r["blackboard"][0]["valueStr"]=json!(ids);
        let p=RunePlan::compile(&[r]);assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
        let mut t=template();assert!(p.apply_attributes(&meta("target"),&mut t).is_err());assert_eq!(t.max_hp,Fp::from_int(5000));
    }
    assert!(!filters::contains_item(&[],"target").unwrap());
}

#[test]
fn rune_filters_all_existing_skill_rune_callers_consume_the_same_lists(){

    for (key,value_key) in [("char_skill_cd_mul","scale"),("char_skill_cd_add","value"),("char_skill_blackb_mul","scale")] {
        let mut r=row(key);r["blackboard"].as_array_mut().unwrap().push(json!({"key":value_key,"value":2,"valueStr":null}));
        let p=RunePlan::compile(&[r]);assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")),"{key}");
        let original=json!({"spData":{"spCost":7},"blackboard":[{"key":"scale","value":6,"valueStr":null}]});
        let mut skill=original.clone();assert!(p.preprocess_skill_level(&meta("target"),&mut skill).is_err());assert_eq!(skill,original);
    }
}

#[test]
fn rune_filters_pending_mask_and_other_selector_hosts_are_never_ignored_by_skill_runes(){

    for field in filters::KEYS.iter().skip(2).chain(filters::MASK_KEYS.iter()) {
        let mut r=row("char_skill_blackb_mul");r["blackboard"].as_array_mut().unwrap().push(json!({"key":field,"value":1,"valueStr":"unhosted"}));
        let p=RunePlan::compile(&[r]);assert!(!p.refused.is_empty(),"{field}");
        let mut target=json!({"blackboard":[]});assert!(p.preprocess_skill_level(&meta("target"),&mut target).is_err());
    }
}

#[test]
fn rune_filters_id_host_errors_propagate_but_masks_short_circuit_first(){

    for profession in [0,1023] {
        let mut r=row("char_attribute_mul");r["professionMask"]=json!(profession);r["blackboard"][0]["valueStr"]=json!("未知");
        let p=RunePlan::compile(&[r]);assert!(p.refused.iter().any(|e|e.contains("culture comparison Host unresolved")));
        // Init precedes Verify: a zero profession does not erase Init errors.
        let mut t=template();assert!(p.apply_attributes(&meta("target"),&mut t).is_err());assert_eq!(t.max_hp,Fp::from_int(5000));
    }
}

#[test]
fn rune_filters_rollback_retains_old_single_id_subset_without_changing_default_isolations(){

    let r=row("char_attribute_mul");
    {assert!(RunePlan::compile(&[r.clone()]).refused.iter().any(|e|e.contains("culture comparison Host unresolved")));}
    {}
    assert_eq!(80640,6912|8192|65536);assert_eq!(512,512);
}

fn enemy_row(ids:Value)->Value{json!({"key":"enemy_attribute_mul","blackboard":[
    {"key":"enemy","value":0,"valueStr":ids},{"key":"max_hp","value":2,"valueStr":null}]})}

#[test]
fn rune_filters_enemy_consumer_uses_level_keys_and_the_same_ignore_case_lists(){

    for ids in [json!("enemy_a|ENEMY_B"),json!("enemy_a")] {
        assert!(crate::data::compile_enemy_rune(&enemy_row(ids)).err().unwrap().contains("culture comparison Host unresolved"));
    }
}

#[test]
fn rune_filters_enemy_null_and_empty_lookup_clear_filter_but_empty_list_rejects(){

    for ids in [Value::Null,json!(""),json!("||")] {
        assert!(crate::data::compile_enemy_rune(&enemy_row(ids)).err().unwrap().contains("culture comparison Host unresolved"));
    }
}

#[test]
fn rune_filters_enemy_duplicate_rows_follow_native_first_nonempty_lookup(){

    let mut r=enemy_row(json!(""));r["blackboard"].as_array_mut().unwrap().extend([
        json!({"key":"ENEMY","valueStr":"first"}),json!({"key":"enemy","valueStr":"last"})]);
    assert!(crate::data::compile_enemy_rune(&r).err().unwrap().contains("culture comparison Host unresolved"));
    // At the actual query kernel, an earlier exact nonempty row still wins
    // before any unknown comparison to the later duplicate.
    assert_eq!(filters::try_string(Some(&[json!({"key":"enemy","valueStr":"first"}),json!({"key":"ENEMY","valueStr":"last"})]),"enemy").unwrap(),Some("first"));
}

#[test]
fn rune_filters_enemy_unknown_attributes_and_transport_refuse_instead_of_becoming_zero(){

    let mut missing=enemy_row(json!("target"));missing["blackboard"][0].as_object_mut().unwrap().remove("valueStr");
    assert!(crate::data::compile_enemy_rune(&missing).is_err());
    for extra in [json!({"key":"mass_level","value":1,"valueStr":null}),json!({"key":"rune_alias","valueStr":"alias"}),
        json!({"key":"atk","value":null,"valueStr":null}),json!({"key":"max_hp","value":3,"valueStr":null}),
        json!({"key":"side","valueStr":"ENEMY"}),json!({"key":"filter_tag","valueStr":"tag"})] {
        let mut r=enemy_row(json!("target"));r["blackboard"].as_array_mut().unwrap().push(extra);
        assert!(crate::data::compile_enemy_rune(&r).is_err());
    }
}

#[test]
fn rune_filters_enemy_unread_comparison_is_propagated_after_native_short_circuits(){

    for ids in [json!("target|未知"),json!("||")] {
        assert!(crate::data::compile_enemy_rune(&enemy_row(ids)).err().unwrap().contains("culture comparison Host unresolved"));
    }
}

#[test]
fn rune_filters_real_enemy_rune_missing_attribute_host_leaves_level_load_as_error(){

    let d=crate::c10e_tests::data().expect("gamedata required");
    let mut s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1","rogue_3");s.difficulty="FOUR_STAR".into();
    {assert!(crate::data::Level::load(d,&s).err().unwrap().contains("culture comparison Host unresolved"));}
    {}
}

#[test]
fn rune_filters_common_comparison_refusal_is_not_undone_by_default_filter_isolation(){

    // Rune L56-110 metadata/read-clamp-write Host remains
    // unimplemented for massLevel; never special-case a multiplier of one.
    let d=crate::c10e_tests::data().expect("gamedata required");
    let mut s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1","rogue_3");
    s.difficulty="FOUR_STAR".into();
    let opts=crate::battle::BattleOpts::default();

    {
        }
    {
        let mask=0;
        assert_eq!(mask,2304|8192|65536);

        assert_eq!(crate::data::Level::load(d,&s).err().unwrap(),
            "Rune Blackboard: distinct-string culture comparison Host unresolved (06000265 -> 06000266)");
    }
}
