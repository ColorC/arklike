//! T09a block 1: a run-time refusal carries its device detail.
//!
//! `sweep::run_tag` writes `Run:<Mech>:<object>(<reason>)` next to the
//! per-mechanism `Partial:<Mech>` tag. The census
//! (`scripts/m1_component_census.py`, `refusal_item`) turns it into the finer
//! gap `run:<Mech>:<object>`; the aggregate `run:<Mech>` stays. This test
//! pins the tag shape and one real level's detail (the predefined token host
//! that refuses `trap_002_emp` today).

use crate::backend::Mech;
use crate::battle::{Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::event::NullSink;

#[test]
fn run_detail_tag_names_mechanism_object_and_reason() {
    let t = crate::sweep::run_tag(Mech::PredefinedToken, "trap_011_ore (sktok_ore: unsupported active skill controller)");
    assert_eq!(t, "Run:PredefinedToken:trap_011_ore(sktok_ore: unsupported active skill controller)");
    // A detail without a reason still keeps the object / key.
    assert_eq!(crate::sweep::run_tag(Mech::EnemySkill, "enemy_2036_syshop"), "Run:EnemySkill:enemy_2036_syshop");
    // Scheduler detail: `alias "<key>": <reason>` -- the reason may carry a
    // parenthesised tail; the alias key stays the object.
    assert_eq!(
        crate::sweep::run_tag(Mech::ActionActivatePredefined, "alias \"trap_011_ore#1\": unsupported creation dependency: sktok_ore: unsupported active skill controller"),
        "Run:ActionActivatePredefined:trap_011_ore#1(unsupported creation dependency: sktok_ore: unsupported active skill controller)"
    );
    assert_eq!(
        crate::sweep::run_tag(Mech::ActionActivatePredefined, "alias \"trap_051_vultres#2\": unsupported creation dependency: trap_051_vultres/CommonAbilities/Aura:AuraAbility(AuraAbility without range or supported collider data)"),
        "Run:ActionActivatePredefined:trap_051_vultres#2(unsupported creation dependency: trap_051_vultres/CommonAbilities/Aura:AuraAbility(AuraAbility without range or supported collider data))"
    );
}

#[test]
fn the_real_level_detail_names_the_refused_token() {
    let Some(d) = data() else { return };
    // T10a: level_rogue1_4-4's trap_002_emp now compiles (CastSkillWithCost +
    // MeleeAttack). A6 g9g: level_rogue2_1-1's trap_042_tidectrl now compiles
    // too (predefined_ranged_extra.rs), so the sample moved to a token still
    // refused at bind time in the A6 g9e full run: level_rogue1_3-8's
    // trap_043_dupilr (ProjectileToTileAbility / PassiveBuffAbility /...).
    let s = level_snap("Obt/Roguelike/RO1/level_rogue1_3-8", "rogue_1");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let tag = b
        .refused
        .iter()
        .filter(|(m, _)| *m == Mech::PredefinedToken)
        .map(|(m, d)| crate::sweep::run_tag(*m, d))
        .find(|t| t.contains("trap_043_dupilr"))
        .unwrap_or_else(|| panic!("no run detail for trap_043_dupilr: {:?}", b.refused));
    assert!(tag.starts_with("Run:PredefinedToken:trap_043_dupilr"), "{tag}");
    assert!(tag.contains("(trap_043_dupilr/"), "the refusal reason is part of the tag: {tag}");
}
