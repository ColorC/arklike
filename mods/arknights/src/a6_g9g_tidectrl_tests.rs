//! A6 g9g: predefined Unit._commonAbilities RangedAttackWithExtraActions
//! (`trap_042_tidectrl` LowTide / HighTide / Ebb, ro2_n_1_1 =
//! `Obt/Roguelike/RO2/level_rogue2_1-1`, the only refusal of that level in
//! the A6 g9e 453-level run).
//! * RangedAttackWithExtraActions.GetProjectileActions f67d80: event 0 -> the
//!   base m_actions (not overwritten); `_actionEvent` 2 (ON_HIT_TILE) -> the
//!   ActionArray (one RewriteTileOptions); other events select nothing.
//! * Preprocess 603c00: RewriteTileOptions is not an IDamageOrHealSourceNode.
//! * Projectile: lifetime IMMEDIATELY, TileSelectorHitBehaviour on stop,
//!   TileSelector(GlobalRange) Options.Verify a49200 (LowTide: LOWLAND only).
//! Both tests return early without local game data.
use crate::backend::Mech;
use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::nodes::Op;
use crate::predefined_ranged_extra::{Event, Plan};
use crate::world::Uid;
type B = Battle<NullSink>;

const KEY: &str = "trap_042_tidectrl";
const NONE_TIDE_SEA: i32 = 4; // AdvancedBuildableMask NONE 0 | TIDE_SEA 4

fn plans() -> Option<Vec<Plan>> {
    let raw = crate::predefined_assets::entity(KEY)?;
    Some(crate::predefined_ranged_extra::compile(raw, &|_: &str| None::<f64>, &|_: &str| None::<String>).expect("tidectrl common abilities compile"))
}

fn patch(p: &Plan) -> crate::tile_build_options::BuildPatch {
    let Event::Ops(ops) = &p.events[crate::predefined_ranged_extra::ON_HIT_TILE] else { panic!("{}: ON_HIT_TILE list", p.path) };
    assert_eq!(ops.len(), 1, "{}: one RewriteTileOptions", p.path);
    let Op::RewriteTileBuildOptions(patch) = &ops[0] else { panic!("{}: {:?}", p.path, ops[0]) };
    patch.clone()
}

#[test]
// Unit: base actions only on event 0, the extra ActionArray only on its
// `_actionEvent`, every other event empty; the extra node is compiled with
// the [Flags] enum value; the projectile tile filter comes from its prefab.
fn ranged_extra_selects_base_and_extra_actions_by_event() {
    let Some(plans) = plans() else { return };
    let names: Vec<&str> = plans.iter().map(|p| p.search_name.as_str()).collect();
    assert_eq!(names, ["LowTide", "HighTide", "Ebb"], "Ability.get_searchName = GameObject name (no alias)");
    for p in &plans {
        assert_eq!(p.events.len(), 7, "{}: Projectile.Event 0..6", p.path);
        assert!(matches!(p.events[0], Event::Base(_)), "{}: event 0 = base m_actions", p.path);
        for ev in [1usize, 3, 4, 5, 6] {
            assert!(matches!(p.events[ev], Event::Empty), "{}: event {ev} selects nothing", p.path);
        }
        let s0 = &p.selection.selections[&0];
        assert!(s0.include_base_actions && s0.extra_array.is_none(), "{}", p.path);
        let s2 = &p.selection.selections[&2];
        assert!(!s2.include_base_actions && s2.extra_array.is_some(), "{}", p.path);
        assert!(!p.projectile.ignore_hit_range, "{}", p.path);
        assert_eq!(p.cooldown, 0.0, "{}: no `duration` on this board -> _cooldown", p.path);
    }
    let low = patch(&plans[0]);
    assert!(!low.restore && low.advanced == Some(NONE_TIDE_SEA) && low.buildable.is_none() && low.height.is_none() && low.passable.is_none());
    assert_eq!(patch(&plans[1]), low, "HighTide writes the same mask");
    assert!(patch(&plans[2]).restore, "Ebb restores the tile options");
    assert_eq!(plans[0].projectile.key, "projectile_tidectrl_lowland");
    assert!(plans[0].projectile.filter.check_height && plans[0].projectile.filter.height_type == 0, "LOWLAND only");
    for p in &plans[1..] {
        assert_eq!(p.projectile.key, "projectile_tidectrl_all");
        assert!(!p.projectile.filter.check_height, "every tile");
    }
}

fn level() -> Option<B> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_1-1", "rogue_2");
    Some(Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap())
}

fn ours(b: &B) -> Vec<String> {
    b.refused.iter().map(|(m, d)| format!("{m:?}: {d}"))
        .filter(|d| d.contains(KEY) || d.contains("RangedAttackWithExtraActions") || d.contains("RangedExtra")).collect()
}

fn masks(b: &B) -> Vec<i64> { b.level.tiles.iter().map(|t| t.advanced_buildable_mask).collect() }

fn cast(b: &mut B, u: Uid, name: &str) {
    assert_eq!(b.predefined_ranged_extra_trigger(u, name, Some(u)), Some(true), "{name}: CastToTarget");
    let stops = b.predefined_ranged_extra.stops;
    // _DoCast: one pre-delay frame to the spell, the projectile stops on its
    // first tick after that.
    for _ in 0..3 { b.tick(); }
    assert_eq!(b.predefined_ranged_extra.stops, stops + 1, "{name}: one projectile stop");
}

#[test]
// ro2_n_1_1: the PredefinedToken refusal is gone, the token is created with
// its three common abilities, each trigger casts and its tile rewrite lands
// (LowTide: LOWLAND tiles -> TIDE_SEA; Ebb: restore; HighTide: every tile),
// and the level then runs without a tidectrl / RangedExtra refusal.
fn ro2_n_1_1_creates_tidectrl_and_its_tide_casts_rewrite_the_tiles() {
    let Some(mut b) = level() else { return };
    assert!(ours(&b).is_empty(), "load: {:?}", ours(&b));
    assert!(!b.refused.iter().any(|(m, d)| *m == Mech::PredefinedToken && d.contains(KEY)), "{:?}", b.refused);
    let p = b.level.predefined.iter().find(|p| p.key == KEY).expect("tidectrl declaration");
    assert_eq!(p.creation_refusal, None, "creation");
    let u = (0..b.world.len() as Uid).find(|&u| b.world.op[u as usize].is_some() && b.world.unit_meta[u as usize].id == KEY)
        .expect("tidectrl on the field");
    let t = b.world.op[u as usize].as_ref().unwrap().template as usize;
    assert_eq!(b.ops[t].predefined_ranged_extra.len(), 3);
    let origin = masks(&b);
    let lowland: Vec<bool> = b.level.tiles.iter().map(|t| t.height_type == 0).collect();
    assert!(lowland.iter().any(|&l| l) && lowland.iter().any(|&l| !l), "the level has both heights");
    // Ordinary Tile cells; the 5 tile_deepsea cells are
    // DynamicBuffTileWithExtraOptions (mode-driven mask, see TESTS.md).
    let plain: Vec<bool> = (0..b.level.tiles.len())
        .map(|i| b.tile_plans.get(i).and_then(Option::as_ref).and_then(|p| p.dynamic.as_ref()).is_none()).collect();
    let same_plain = |b: &B, what: &str| for (i, m) in masks(b).iter().enumerate() {
        if plain[i] { assert_eq!(*m, origin[i], "{what}: tile {i}"); }
    };

    cast(&mut b, u, "LowTide");
    for (i, m) in masks(&b).iter().enumerate() {
        if !plain[i] { continue; }
        if lowland[i] { assert_eq!(*m, i64::from(NONE_TIDE_SEA), "lowland tile {i}"); }
        else { assert_eq!(*m, origin[i], "highland tile {i} untouched"); }
    }
    cast(&mut b, u, "Ebb");
    same_plain(&b, "Ebb restores every ordinary tile");
    cast(&mut b, u, "HighTide");
    assert!(masks(&b).iter().enumerate().all(|(i, &m)| !plain[i] || m == i64::from(NONE_TIDE_SEA)), "HighTide covers every tile");
    cast(&mut b, u, "Ebb");
    same_plain(&b, "second Ebb");
    eprintln!("deepsea masks after Ebb: {:?} (origin {:?})",
        (0..origin.len()).filter(|&i| !plain[i]).map(|i| masks(&b)[i]).collect::<Vec<_>>(),
        (0..origin.len()).filter(|&i| !plain[i]).map(|i| origin[i]).collect::<Vec<_>>());
    // Same level, same 12 frames, no cast: the casts add no refusal of any
    // mechanism (other refusals of the level, if any, appear in both).
    let mut control = level().unwrap();
    for _ in 0..b.frame - control.frame { control.tick(); }
    assert_eq!(b.refused, control.refused, "the casts add no refusal");

    for _ in 0..3600 { b.tick(); }
    assert!(ours(&b).is_empty(), "run: {:?}", ours(&b));
    // Remaining refusals of this level (none expected; printed for the gate).
    eprintln!("ro2_n_1_1 refusals after 3600 ticks: {:?}", b.refused);
}
