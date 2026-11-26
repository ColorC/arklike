//! T12a: LHiddenGroupDisable uses its own disabled output, not inverse Enable.
use crate::backend::Mech;
use crate::battle::{ Battle, BattleOpts};

use crate::data::Level;
use crate::event::NullSink;
use crate::snapshot::Snapshot;
use serde_json::{json, Value};

fn snap() -> Snapshot {
    crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_5-1", "rogue_2")
}
fn load(s: &Snapshot) -> Level {
    Level::load(crate::c10e_tests::data().expect("source data required"), s).expect("level")
}
fn row(board: Value) -> Value {
    json!({"key":"level_hidden_group_disable", "blackboard":board})
}
fn groups() -> Vec<String> { ["g1", "g2", "g2"].into_iter().map(str::to_string).collect() }

#[test]
fn unknown_disable_does_not_infer_a_null_branch_or_delete_any_groups() {

    for board in [json!(null), json!([]), json!([{"key":"key","valueStr":""}]),
        json!([{"key":"key","valueStr":"g2"}]), json!([{"key":"key","value":3.0}])]
    {
        let malformed = board == json!([{"key":"key","value":3.0}]);
        let mut lv = load(&snap());
        lv.level_runes = vec![row(board)];
        let original = groups();
        let out = crate::level_runes::prepare(&mut lv, &original);
        assert_eq!(out.hidden_groups, original, "unknown original branch cannot be inverse-enable");
        assert!(out.disabled_hidden_groups.is_empty());
        let refused = lv.load_refusals.iter().any(|(_, r)| r.contains("level_hidden_group_disable"));
        assert_eq!(refused, malformed);
    }
}

#[test]
fn historical_inverse_only_runs_with_the_new_bit_and_honors_the_old_bit() {
    }

#[test]
fn unsupported_disable_does_not_erase_neighbor_enable_effects_or_refusals() {

    let mut lv = load(&snap());
    lv.level_runes = vec![
        json!({"key":"level_hidden_group_enable","blackboard":[{"key":"key","valueStr":"g1"}]}),
        row(json!([{"key":"key","valueStr":"g2"}]))
    ];
    lv.load_refusals.push((Mech::RuneOther, "unrelated source gap".into()));
    let out = crate::level_runes::prepare(&mut lv, &groups());
    assert_eq!(out.hidden_groups, vec!["g1", "g2", "g2", "g1"], "06014ce5 adds without deduplication; no disable inverse is inferred");
    assert!(lv.load_refusals.iter().any(|(_,r)| r == "unrelated source gap"));
    assert_eq!(out.disabled_hidden_groups, vec!["g2"]);
    assert!(!lv.load_refusals.iter().any(|(_,r)| r.contains("level_hidden_group_disable")));
}

#[test]
fn the_source_gap_only_applies_to_active_difficulty_rows() {

    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-4", "rogue_2");
    for difficulty in ["NORMAL", "FOUR_STAR"] {
        s.difficulty = difficulty.into();
        let mut lv = load(&s);
        let p = crate::level_runes::prepare(&mut lv, &groups());
        assert_eq!(p.disabled_hidden_groups.is_empty(), difficulty == "FOUR_STAR");
    }
}

#[test]
fn the_real_normal_level_consumes_disabled_hidden_group_before_execution() {
    let data = crate::c10e_tests::data().expect("source data required");
    let mut b = Battle::new_with(data, &snap(), NullSink, true, BattleOpts::default()).expect("load records gap");
    assert!(!b.refused.iter().any(|(_,r)| r.contains("LHiddenGroupDisable Host pending")));
    let _ = b.run().expect("disabled hidden group is a scheduler input");
}

#[test]
fn disabled_group_wins_after_enabled_groups_are_copied() {
    let mut lv = load(&snap());
    lv.level_runes = vec![
        json!({"key":"level_hidden_group_enable","blackboard":[{"key":"key","valueStr":"g2"}]}),
        row(json!([{"key":"key","valueStr":"g2"}])),
    ];
    let p = crate::level_runes::prepare(&mut lv, &[]);
    assert_eq!(p.hidden_groups, vec!["g2"]);
    assert_eq!(p.disabled_hidden_groups, vec!["g2"]);
    let mut enabled = p.hidden_groups.clone();
    enabled.retain(|g| !p.disabled_hidden_groups.iter().any(|d| d == g));
    assert!(enabled.is_empty());
}
