//! A6 g9i: `trap_226_dychss` (瑕) S1 normal-attack selector CircleRange
//! (`_scaleble` 1) -- ro5_dv_5 `Obt/Roguelike/RO5/level_rogue5_dv-5`
//! (10 hidden declarations activated by ACTIVATE_PREDEFINED) and ro5_b_6.
//! * CircleRange.InitCollidersIfNot 9df490: origin radius = the object's
//!   CircleCollider2D radius (FetchColliders 9df2f0 m_Items[0]); an options
//!   radius >= 0 replaces it (`_scaleble`: origin x options radius), a
//!   negative one keeps the origin radius.
//! * UnitMode.OnInit b128c0: the `_attack` options radius is the attack
//!   board's `range_radius`, defaulting to Unit.GetModeRangeRadius b17200
//!   (-1 for every non-Enemy unit) or the `range_scale` product; the
//!   dychss board carries neither, so the collider radius (1.0) applies.
//! * The collider row is data (predefined_range_colliders.json, extracted by
//!   scripts/m1_extract_prefab_range_colliders.py from
//!   pkgrps/btl_pfb_tokens_2.ab); a scalable circle without that row keeps
//!   its explicit refusal.
//! The level tests return early without local game data.
use crate::battle::{Battle, TICKS_PER_SECOND};
use crate::component::CRange;
use crate::enemy_target_range_selector_hosts::RangeRule;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::prefab::{Comp, EnemyPrefab};
use crate::world::Uid;
type B = Battle<NullSink>;

const KEY: &str = "trap_226_dychss";
const SELECTOR: &str = "trap_226_dychss/Modes/S1/Body/Attack/Selector";
const OLD_REFUSAL: &str = "selector CircleRange dynamic options or missing scalable collider";

fn prefab() -> EnemyPrefab {
    crate::predefined_assets::prefab(crate::predefined_assets::entity(KEY).expect("dychss prefab is compiled in"))
}

/// The S1 SelectorTrigger with its co-located AdvancedSelector, exactly as
/// predefined_combat's TrapMode slot builds it.
fn trigger(p: &EnemyPrefab) -> Comp {
    let mut t = p.at(SELECTOR).find(|c| c.class == "SelectorTrigger").expect("S1 SelectorTrigger").clone();
    t.opts.insert("_selector".into(), serde_json::json!({"$ref": format!("{SELECTOR}#AdvancedSelector")}));
    t
}

fn rules_range(spec: &crate::selector_runtime::SelectorSpec) -> Option<RangeRule> {
    crate::enemy_target_range_selector_hosts::target_rules(spec.post_class.as_ref()).and_then(|r| r.range.clone())
}

#[test]
// CircleRange: the extracted collider row is loaded as the scalable circle,
// with no dynamic options.
fn dychss_selector_collider_row_is_loaded() {
    let p = prefab();
    let r = p.circle_ranges.get(SELECTOR).expect("S1 selector CircleRange collider row");
    assert_eq!(r, &crate::prefab::CircleRangePrefab { radius: Some(1.0), scaleble: true, extendable: false, bb_range_id: false });
}

#[test]
// InitCollidersIfNot 9df490 branches on the real dychss selector:
// no options radius -> origin collider radius; `range_radius` >= 0 ->
// origin x radius (`_scaleble`); `range_scale` -> origin x scale.
fn scalable_circle_reads_collider_and_options_radius() {
    let p = prefab();
    let t = trigger(&p);
    let plain = crate::selector_runtime::compile_selector(&p, &t, &|_| None).expect("no options radius");
    assert_eq!(plain.range, CRange::Circle(Fp::from_data(1.0)), "origin collider radius");
    assert_eq!(rules_range(&plain), None);
    assert_eq!((plain.max, plain.side, plain.post), (1, 2, 4), "_limitTargetNum/_maxNum 1, _targetSide 2, _postFilter 4");

    let scaled = crate::selector_runtime::compile_selector(&p, &t, &|k| (k == "range_radius").then_some(2.0)).unwrap();
    assert_eq!(scaled.range, CRange::Global, "the live circle rule owns the range");
    assert_eq!(rules_range(&scaled), Some(RangeRule::Circle { collider: Fp::from_data(1.0), scale: Some(Fp::from_data(2.0)), scale_from_owner: true }));

    let factor = crate::selector_runtime::compile_selector(&p, &t, &|k| (k == "range_scale").then_some(1.5)).unwrap();
    assert_eq!(rules_range(&factor), Some(RangeRule::ScaledCircle { collider: Fp::from_data(1.0), factor: Fp::from_data(1.5) }));
}

#[test]
// Without the collider fact the scalable branch still refuses (no default
// radius is invented), with the unchanged text.
fn scalable_circle_without_collider_row_still_refuses() {
    let mut p = prefab();
    p.circle_ranges.remove(SELECTOR);
    let t = trigger(&p);
    assert_eq!(crate::selector_runtime::compile_selector(&p, &t, &|_| None).unwrap_err(), OLD_REFUSAL);
}

#[test]
// predefined_combat TrapMode slot: S1 (mode 1) RangedAttack, magical,
// co-located selector on the collider circle.
fn predefined_s1_attack_plan_compiles() {
    let p = prefab();
    let plans = crate::predefined_combat::compile(&p, &[]).expect("dychss TrapMode slots");
    assert_eq!(plans.len(), 1, "only S1 owns an `_attack`");
    let a = &plans[0];
    assert_eq!(a.mode, 1);
    assert_eq!(a.path, "trap_226_dychss/Modes/S1/Body/Attack");
    assert_eq!(a.dtype, crate::data::DamageType::Magical);
    assert_eq!(a.selector.range, CRange::Circle(Fp::from_data(1.0)));
}

fn level(stage: &str, id: &str) -> Option<B> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap("rogue_5", stage, &serde_json::json!(id));
    Some(Battle::new(d, &s, NullSink, false).unwrap())
}

fn ours(b: &B) -> Vec<String> {
    b.refused.iter().map(|(m, d)| format!("{m:?}: {d}"))
        .filter(|d| d.contains(KEY) || d.contains("CircleRange") || d.contains("scalable collider")).collect()
}

fn owners(b: &B) -> Vec<Uid> {
    b.world.unit_meta.iter().enumerate().filter(|(_, m)| m.id == KEY).map(|(i, _)| i as Uid).collect()
}

#[test]
// ro5_dv_5: every hidden dychss declaration compiles, the ten
// ACTIVATE_PREDEFINED actions (1 s.. 10 s) create them on their declared
// tiles in the Default mode, each template owns the S1 collider-circle
// attack, and no dychss / CircleRange refusal appears while the level runs.
fn ro5_dv_5_activates_every_dychss_without_refusal() {
    let Some(mut b) = level("ro5_dv_5", "Obt/Roguelike/RO5/level_rogue5_dv-5") else { return };
    let decls: Vec<_> = b.level.predefined.iter().filter(|p| p.key == KEY).cloned().collect();
    assert_eq!(decls.len(), 10);
    for p in &decls {
        assert!(p.hidden, "{}", p.alias);
        assert_eq!(p.creation_refusal, None, "{}", p.alias);
    }
    assert!(!b.level.load_refusals.iter().any(|(_, k)| k.contains(KEY)), "{:?}", b.level.load_refusals);
    for _ in 0..(15 * TICKS_PER_SECOND) {
        b.outcome = None;
        b.tick();
    }
    let us = owners(&b);
    assert_eq!(us.len(), 10, "{:?}", b.refused);
    let mut cells: Vec<_> = us.iter().map(|&u| crate::world::World::cell_of(b.world.pos[u as usize])).collect();
    let mut want: Vec<_> = decls.iter().map(|p| p.cell).collect();
    cells.sort_by_key(|c| (c.row, c.col));
    want.sort_by_key(|c| (c.row, c.col));
    assert_eq!(cells, want, "declared tiles");
    for &u in &us {
        assert_eq!(b.world.comp[u as usize].as_ref().map(|s| s.mode), Some(0), "Default mode");
        let t = b.world.op[u as usize].as_ref().expect("predefined Character").template as usize;
        let plans = &b.ops[t].predefined_attacks;
        assert_eq!(plans.len(), 1);
        assert_eq!((plans[0].mode, plans[0].selector.range), (1, CRange::Circle(Fp::from_data(1.0))));
    }
    assert!(ours(&b).is_empty(), "activation: {:?}", ours(&b));
    for _ in 0..(120 * TICKS_PER_SECOND) {
        b.outcome = None;
        b.tick();
    }
    assert!(ours(&b).is_empty(), "run: {:?}", ours(&b));
    eprintln!("ro5_dv_5 refusals after 135 s (empty squad): {:?}", b.refused);
}

#[test]
// ro5_b_6: the visible and hidden dychss declarations compile (the
// char_505_rcast refusal of that level is outside this line).
fn ro5_b_6_dychss_declarations_compile() {
    let Some(mut b) = level("ro5_b_6", "Obt/Roguelike/RO5/level_rogue5_b-6") else { return };
    let decls: Vec<_> = b.level.predefined.iter().filter(|p| p.key == KEY).cloned().collect();
    assert_eq!(decls.len(), 9);
    for p in &decls {
        assert_eq!(p.creation_refusal, None, "{}", p.alias);
    }
    assert!(!b.level.load_refusals.iter().any(|(_, k)| k.contains(KEY)), "{:?}", b.level.load_refusals);
    assert_eq!(owners(&b).len(), 5, "the five visible declarations exist at load: {:?}", b.refused);
    for _ in 0..(30 * TICKS_PER_SECOND) {
        b.outcome = None;
        b.tick();
    }
    assert!(!b.refused.iter().any(|(_, d)| d.contains(OLD_REFUSAL)), "{:?}", b.refused);
    eprintln!("ro5_b_6 refusals after 30 s (empty squad): {:?}", b.refused);
}
