//! Native Blackboard string admission contracts. Outside the new scope the
//! old normalized-string transport stays byte-for-byte compatible.
use super::*;
use serde_json::json;
use std::{cell::RefCell, rc::Rc};
fn latch() -> Rc<RefCell<Option<String>>> {
    Rc::new(RefCell::new(None))
}
fn reader(rows: serde_json::Value, error: Rc<RefCell<Option<String>>>) -> AbilityBbStr {
    AbilityBbStr::set_fallible(
        Some(rows.as_array().unwrap().clone()),
        crate::data::rune_global::compare_key,
        error,
    )
}
#[test]
fn native_case_query_reaches_real_string_consumer_instead_of_serialized_fallback() {
    let error = latch();
    let _scope = reader(
        json!([{"key":"KEY","valueStr":"native_payload"}]),
        error.clone(),
    );
    let raw = json!({"$type":"Torappu.Battle.Action.Nodes+LogExtraBattleInfo, Assembly-CSharp",
        "_target":"BUFF_OWNER","_loadKeyFromBlackBoard":true,"_key":"wrong_serialized_fallback",
        "_logType":"NONE","_additionValueKey":"","_additionValue":1,"_countInHostIfToken":false,"_attributeType":"NONE"});
    let op = crate::nodes::compile_static_op(&raw, &|_| None, &ability_bb_str).unwrap();
    let crate::nodes::Op::LogExtra { key, .. } = op else {
        panic!("wrong real consumer")
    };
    assert_eq!(key, "native_payload");
    assert!(error.borrow().is_none());
}
#[test]
fn native_order_skips_empty_strings_and_keeps_first_nonempty_duplicate() {
    let error = latch();
    let _scope = reader(
        json!([
        {"key":"KEY","valueStr":null},{"key":"key","valueStr":""},
        {"key":"Key","valueStr":"first"},{"key":"key","valueStr":"second"}]),
        error.clone(),
    );
    assert_eq!(ability_bb_str("key").as_deref(), Some("first"));
    assert!(error.borrow().is_none());
}
#[test]
fn native_lookup_does_not_filter_away_an_unresolved_key_before_comparing() {
    let error = latch();
    let _scope = reader(
        json!([
        {"key":"é","valueStr":""},{"key":"key","valueStr":"must_not_be_reached"}]),
        error.clone(),
    );
    assert_eq!(ability_bb_str("key"), None);
    assert!(error.borrow().as_deref().unwrap().contains("culture"));
}
#[test]
fn native_i_fold_is_an_error_and_first_error_survives_following_queries() {
    let error = latch();
    let _scope = reader(
        json!([
        {"key":"PROJECTILE","valueStr":"must_not_fold_without_host"},
        {"key":"key","valueStr":"later_value"}]),
        error.clone(),
    );
    assert_eq!(ability_bb_str("projectile"), None);
    let first = error.borrow().clone().unwrap();
    assert!(first.contains("I/i"));
    assert_eq!(ability_bb_str("key"), None);
    assert_eq!(*error.borrow(), Some(first));
}
#[test]
fn nested_buff_strings_keep_own_before_creator_and_restore_each_scope() {
    let error = latch();
    let _source = reader(
        json!([
        {"key":"ENEMY_KEY","valueStr":"creator_first"},
        {"key":"enemy_key","valueStr":"creator_second"}]),
        error.clone(),
    );
    assert_eq!(
        ability_bb_str("enemy_key").as_deref(),
        Some("creator_first")
    );
    let own = vec![("Enemy_Key".into(), 0., Some("own".into()))];
    assert_eq!(
        native_buff_string(&own, "enemy_key"),
        Some(Some("own".into()))
    );
    {
        let _child = AbilityBbStr::with_buff_strings(&own);
        assert_eq!(ability_bb_str("enemy_key").as_deref(), Some("own"));
        {
            let _grandchild = AbilityBbStr::with_buff_strings(&[("unrelated".into(), 1., None)]);
            assert_eq!(ability_bb_str("enemy_key").as_deref(), Some("own"));
        }
        assert_eq!(ability_bb_str("enemy_key").as_deref(), Some("own"));
    }
    assert_eq!(
        ability_bb_str("enemy_key").as_deref(),
        Some("creator_first")
    );
    assert!(error.borrow().is_none());
}
#[test]
fn nested_buff_does_not_erase_earlier_creator_duplicate_or_culture_error_prefix() {
    let error = latch();
    let _source = reader(
        json!([
        {"key":"é","valueStr":""},{"key":"key","valueStr":"creator"}]),
        error.clone(),
    );
    let _child = AbilityBbStr::with_buff_strings(&[("own".into(), 0., Some("different".into()))]);
    assert_eq!(ability_bb_str("key"), None);
    assert!(error.borrow().is_some());
}
#[test]
fn native_scope_restores_legacy_contract_and_nested_sets_inherit_failure_domain() {
    let _legacy = AbilityBbStr::set(vec![
        ("key".into(), "legacy".into()),
        ("UPPER".into(), "historical_unmatched".into()),
    ]);
    assert_eq!(ability_bb_str("KEY").as_deref(), Some("legacy"));
    assert_eq!(ability_bb_str("upper"), None);
    let error = latch();
    {
        let _native = reader(json!([{"key":"KEY","valueStr":"native"}]), error.clone());
        assert_eq!(ability_bb_str("key").as_deref(), Some("native"));
        let _nested = AbilityBbStr::set(vec![("PROJECTILE".into(), "unknown".into())]);
        assert_eq!(ability_bb_str("projectile"), None);
        assert!(error.borrow().is_some());
    }
    assert_eq!(ability_bb_str("KEY").as_deref(), Some("legacy"));
    assert_eq!(ability_bb_str("upper"), None);
}
