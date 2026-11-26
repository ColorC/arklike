use crate::{data::Level,level_runes,rune_blackboard::try_integer};
use serde_json::{json,Value};

fn number(key:&str,v:f64)->Value{json!({"key":key,"value":v,"valueStr":null})}
fn cost(board:Vec<Value>)->Value{json!({"key":"cbuff_max_cost","blackboard":board})}
fn enable(board:Vec<Value>)->Value{json!({"key":"level_hidden_group_enable","blackboard":board})}
fn run(rows:Vec<Value>,groups:&[&str],mask:u32)->(Level,level_runes::Prep){

    let d=crate::c10e_tests::data().expect("gamedata required");
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3");
    let mut level=Level::load(d,&s).unwrap();level.level_runes=rows;
    let prep=level_runes::prepare(&mut level,&groups.iter().map(|s|s.to_string()).collect::<Vec<_>>());
    (level,prep)
}
fn native_mask()->u32{80640 & !4096}
fn refusal(level:&Level)->bool{level.load_refusals.iter().any(|(_,s)|s.contains("cbuff_max_cost:"))}

#[test]
fn level_rune_number_lookup_skips_string_duplicates_and_takes_first_number(){

    let rows=vec![json!({"key":"max_cost","valueStr":"not numeric"}),number("max_cost",30.8),number("max_cost",90.0),json!({})];
    assert_eq!(try_integer(&rows,"max_cost").unwrap(),Some(30));
}

#[test]
fn level_rune_integer_uses_binary32_floor_for_both_signs(){

    for (v,want) in [(1.9,1),(-1.1,-2),(-0.1,-1),(0.0,0),(16_777_217.0,16_777_216)]{
        assert_eq!(try_integer(&[number("value",v)],"value").unwrap(),Some(want));
    }
}

#[test]
fn level_rune_integer_preserves_native_finite_fcvtms_saturation(){

    for (v,want) in [(2_147_483_647.0,i32::MAX as i64),(1e30,i32::MAX as i64),(-1e30,i32::MIN as i64)]{
        assert_eq!(try_integer(&[number("value",v)],"value").unwrap(),Some(want));
    }
}

#[test]
fn level_rune_number_missing_key_is_distinct_from_missing_transport(){

    assert_eq!(try_integer(&[json!({})],"").unwrap(),None);
    assert_eq!(try_integer(&[json!({"key":"other"})],"value").unwrap(),None);
    assert_eq!(try_integer(&[json!({"key":null})],"value").unwrap(),None);
    for row in [json!({}),json!({"key":12}),json!({"key":"value"}),
        json!({"key":"value","valueStr":null}),json!({"key":"value","value":null,"valueStr":null}),
        json!({"key":"value","value":4,"valueStr":12}),number("value",1e100)]{
        assert!(try_integer(&[row],"value").is_err());
    }
}

#[test]
fn level_rune_number_comparisons_are_lazy_and_do_not_fold_unknown_cultures_to_absence(){

    let rows=vec![number("value",7.0),number("未知",2.0)];
    assert_eq!(try_integer(&rows,"value").unwrap(),Some(7));
    assert!(try_integer(&rows[1..],"value").is_err());
    assert!(try_integer(&[number("MIX",7.0)],"mix").is_err());
    assert_eq!(try_integer(&[number("mix",7.0)],"mix").unwrap(),Some(7));
}

#[test]
fn max_cost_set_native_fractional_and_negative_keys_reach_both_live_outputs(){

    for (v,c,want_v,want_c) in [(30.9,80.5,30,80),(-1.1,-2.1,-2,-3)]{
        let (l,p)=run(vec![cost(vec![number("max_cost",v),number("max_cost_ceil",c)])],&[],native_mask());
        assert_eq!((l.options.max_cost,p.max_cost_ceil),(want_v,Some(want_c)));assert!(!refusal(&l));
    }
}

#[test]
fn max_cost_set_string_first_duplicate_does_not_hide_a_numeric_value(){

    let (l,p)=run(vec![cost(vec![json!({"key":"MAX_COST","valueStr":"string"}),number("max_cost",30.9),number("max_cost_ceil",80.9)])],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(30,Some(80)));assert!(!refusal(&l));
    // Case-folded I/i still requires the managed culture Host; do not make
    // the successful duplicate test silently authorize that separate branch.
    let (l,p)=run(vec![cost(vec![number("max_cost",30.0),number("MAX_COST_CEIL",80.0)])],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(99,None));assert!(refusal(&l));
}

#[test]
fn max_cost_set_native_and_short_circuits_second_lookup_and_keeps_outputs_atomic(){

    // A missing max_cost short-circuits the AND: the malformed ceil row is
    // never read, nothing is written and nothing is refused.
    let (l,p)=run(vec![cost(vec![json!({"key":"max_cost_ceil"})])],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(99,None));assert!(!refusal(&l));
    let (l,p)=run(vec![cost(vec![number("max_cost",30.0),json!({"key":"max_cost_ceil"})])],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(99,None));assert!(refusal(&l));
}

#[test]
fn max_cost_set_does_not_skip_a_malformed_first_numeric_match(){

    let (l,p)=run(vec![cost(vec![json!({"key":"max_cost","valueStr":null}),number("max_cost",30.0),number("max_cost_ceil",80.0)])],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(99,None));assert!(refusal(&l));
}

#[test]
fn max_cost_set_reverse_rune_order_preserves_prior_success_after_a_later_error(){

    let valid=cost(vec![number("max_cost",30.9),number("max_cost_ceil",80.9)]);
    let invalid=cost(vec![number("max_cost",20.0),json!({"key":"max_cost_ceil"})]);
    let (l,p)=run(vec![invalid,valid],&[],native_mask());
    assert_eq!((l.options.max_cost,p.max_cost_ceil),(30,Some(80)));assert!(refusal(&l));
}

#[test]
fn hidden_enable_uses_first_nonempty_string_and_preserves_raw_group_text(){

    let (l,p)=run(vec![enable(vec![json!({"key":"key","valueStr":""}),json!({"key":"key","valueStr":null}),json!({"key":"key","valueStr":" |group| "}),json!({"key":"key","valueStr":"later"})])],&["existing"],native_mask());
    assert_eq!(p.hidden_groups,["existing"," |group| "]);assert!(!l.load_refusals.iter().any(|(_,s)|s.contains("level_hidden_group_enable:")));
}

#[test]
fn hidden_enable_empty_string_is_not_appended_and_duplicate_runes_are_not_deduplicated(){

    let empty=enable(vec![json!({"key":"key","valueStr":""})]);
    let same=enable(vec![json!({"key":"key","valueStr":"same"})]);
    let (_,p)=run(vec![same.clone(),empty,same],&["same"],native_mask());
    assert_eq!(p.hidden_groups,["same","same","same"]);
}

#[test]
fn hidden_enable_missing_string_transport_refuses_and_keeps_existing_groups(){

    let (l,p)=run(vec![enable(vec![json!({"key":"key"})])],&["existing"],native_mask());
    assert_eq!(p.hidden_groups,["existing"]);
    assert!(l.load_refusals.iter().any(|(_,s)|s.contains("level_hidden_group_enable:")&&s.contains("valueStr source missing")));
}

#[test]
fn level_rune_lookup_change_does_not_turn_hidden_disable_into_inverse_enable(){

    let (l,p)=run(vec![json!({"key":"level_hidden_group_disable","blackboard":[{"key":"key","valueStr":"existing"}]})],&["existing"],native_mask());
    assert_eq!(p.hidden_groups,["existing"]);
    assert!(l.load_refusals.iter().any(|(_,s)|s.contains("LHiddenGroupDisable Host pending")));
}
