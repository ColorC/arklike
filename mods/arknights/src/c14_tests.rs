//! C14 tests: the base layer Sami's first floors need -- teleport
//! checkpoints, predefined tokens, hole-only routes, a `_combat` that can

use crate::backend::Mech;
use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::enemy_sm::{self, DISAPPEAR, MOVE};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::route::Step;

const SAMI_2_1: &str = "Obt/Roguelike/RO3/level_rogue3_2-1";

#[test]
fn teleport_checkpoints_compile_to_disappear_and_appear() {
    // BasicCursor._CreateCheckpoint: 5 DISAPPEAR, 6 APPEAR_AT_POS;
    // tile_telin / tile_telout are plain Tile components.
    let Some(d) = data() else { return };
    let s = level_snap(SAMI_2_1, "rogue_3");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut n = 0;
    for p in b.plans.iter().flatten() {
        if let Some(i) = p.steps.iter().position(|s| matches!(s, Step::Disappear)) {
            n += 1;
            assert!(matches!(p.steps[i + 1], Step::WaitSeconds(_)), "{:?}", &p.steps[i..i + 3]);
            let Step::AppearAt { x, y } = p.steps[i + 2] else { panic!("{:?}", &p.steps[i..i + 3]) };
            assert_eq!((x, y), (Fp::from_int(3), Fp::from_int(6)));
        }
        assert!(p.refusals.iter().all(|(m, _)| *m == Mech::FlyingMotion), "{:?}", p.refusals);
    }
    assert!(n > 0);
    assert!(!b.refused.iter().any(|(m, _)| matches!(m, Mech::SpecialTiles | Mech::CheckpointOther | Mech::RouteNoGridPath)), "{:?}", b.refused);
    // Historical C13 contract also rolls back the later invalid-Node behavior.
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {   ..Default::default() }).unwrap();
    assert!(b.refused.iter().any(|(x, _)| *x == Mech::SpecialTiles), "{:?}", b.refused);
    let plan_refusals: Vec<Mech> = b.plans.iter().flatten().flat_map(|p| p.refusals.iter().map(|r| r.0)).collect();
    for m in [Mech::CheckpointOther, Mech::RouteNoGridPath] {
        assert!(plan_refusals.contains(&m), "{m:?} {plan_refusals:?}");
    }
}

#[test]
fn a_disappeared_enemy_is_hidden_then_appears_at_the_target() {
    // DisappearCheckpoint.OnBegin / Enemy.OnDisappearChanged
    //  -> DISAPPEAR 11 (flags 0x128); the cursor keeps ticking
    // (DirectionCursor.OnTick, one advance per frame); the
    // AppearAt OnBegin moves it; DisappearState.OnTick
    // goes back to MOVE the next frame.
    let Some(d) = data() else { return };
    let s = level_snap(SAMI_2_1, "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut hid: Option<(u32, u32)> = None;
    let mut done = false;
    while b.outcome.is_none() && !done {
        b.tick();
        for &e in &b.live_enemies {
            let u = e as usize;
            match hid {
                None if b.world.esm[u].state == DISAPPEAR => {
                    let ab = b.world.abnormal[u];
                    assert_eq!(ab & (crate::buff::ABN_BLOCK_FREE | crate::buff::ABN_INVINCIBLE | crate::buff::ABN_UNBALANCE_IMMUNE), crate::buff::ABN_BLOCK_FREE | crate::buff::ABN_INVINCIBLE | crate::buff::ABN_UNBALANCE_IMMUNE);
                    assert!(b.world.blocked_by[u].is_none());
                    // reached the telin cell (1,8)
                    assert_eq!(crate::world::World::cell_of(b.world.pos[u]), crate::data::Cell { row: 1, col: 8 });
                    hid = Some((e, b.frame));
                }
                Some((h, f0)) if h == e && b.world.esm[u].state == MOVE => {
                    // 1 frame Disappear.CheckReached + 3 s wait + 1 frame to MOVE
                    assert_eq!(b.frame - f0, 92);
                    assert_eq!(crate::world::World::cell_of(b.world.pos[u]), crate::data::Cell { row: 6, col: 3 });
                    assert_eq!(b.world.abnormal[u] & crate::buff::ABN_INVINCIBLE, 0);
                    done = true;
                }
                Some((h, _)) if h == e => assert_eq!(b.world.esm[u].state, DISAPPEAR),
                _ => {}
            }
        }
        assert!(b.frame < 20_000);
    }
    assert!(done);
    let _ = enemy_sm::state_name(DISAPPEAR);
}

#[test]
fn a_walker_routed_over_a_hole_falls_into_it() {
    // rogue6 t-10 route 0 ends on the hole (6,9): no refusal, the passable
    // map is Tile.IsPassable (Map.UpdatePassableMap ), HoleTile.
    // OnEnemyEnter -> FallDown for a WALK-mode enemy.
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO6/level_rogue6_t-10", "rogue_6");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let hole = crate::data::Cell { row: 6, col: 9 };
    let p = b.plans.iter().flatten().find(|p| !p.hole_cells.is_empty()).expect("a route over the hole");
    assert!(p.hole_cells.contains(&hole));
    assert!(!p.refusals.iter().any(|(m, _)| *m == Mech::SpecialTiles), "{:?}", p.refusals);
    while b.outcome.is_none() {
        b.tick();
    }
    // Only the hole fall is this test's fact. Escapes follow the larva
    // summon cadence (period 0.1 Buff trigger, PrecisePeriodicTimer carry-over
    // since P3 D18) and are not asserted here.
    assert_eq!(b.fell, 1);
    assert!(!b.refused.iter().any(|(m, k)| *m == Mech::SpecialTiles && k.starts_with("tile_hole")), "{:?}", b.refused);
}

#[test]
fn a_self_disarmed_mode_needs_no_cast_length() {
    // mhshep Sleep: the mode's Revive PassiveBuffAbility carries mhshep_buff
    // (INFINITY, abnormal flag 11 DISARMED) -> canUseAtkOrCbt false, the
    // clip-less `_combat` never casts (Sami 1-4 mhshep_b).
    let m = enemy_sm::modes_of("enemy_1303_mhshep");
    assert!(m[0].self_disarmed && !m[1].self_disarmed);
    assert!(m[0].combat_own.as_ref().unwrap().clip.is_none());
    let d = data().expect("self-disarmed mode fixture requires gamedata");
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_1-4", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let clipless = |b: &Battle<NullSink>| b.refused.iter().any(|(m, k)| *m == Mech::EnemyStateMachine && k.contains("mhshep") && k.contains("no Spine clip"));
    while b.outcome.is_none() {
        b.tick();
    }
    assert!(!clipless(&b), "{:?}", b.refused);
}

#[test]
fn an_inert_predefined_roadblock_is_on_the_field_and_blocks() {
    // Sami 1-1: two trap_097_hstone (城防路障, tokenInsts, hidden = false)
    // -- character_table hp 5000 / def 300 / blockCnt 20, no skill, talent
    // or trait; prefab MapDependentTrap + TrapMode with no ability, the
    // common PassiveBuffAbility's buffs only log statistics, its INFINITY
    // buff carries HEAL_FREE 7 / ALLY_TARGET_FREE 15.
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_1-1", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    assert!(!b.refused.iter().any(|(m, _)| *m == Mech::PredefinedToken), "{:?}", b.refused);
    assert_eq!(b.ops.len(), b.n_squad + 1);
    let toks: Vec<u32> = b.live_ops.clone();
    assert_eq!(toks.len(), 2);
    for &t in &toks {
        let u = t as usize;
        let op = b.world.op[u].as_ref().unwrap();
        assert!(b.ops[op.template as usize].predefined);
        assert_eq!(b.world.stats[u].max_hp, Fp::from_int(5000));
        assert_eq!(b.world.blocker[u].unwrap().capacity, 20);
        assert!(b.world.attack[u].is_none());
        assert_eq!(b.world.abnormal[u], crate::buff::ABN_HEAL_FREE | crate::buff::ABN_ALLY_TARGET_FREE);
    }
    let cells: Vec<crate::data::Cell> = toks.iter().map(|&t| b.world.op[t as usize].as_ref().unwrap().tile).collect();
    assert_eq!(cells, vec![crate::data::Cell { row: 2, col: 4 }, crate::data::Cell { row: 3, col: 4 }]);
    let mut blocked = false;
    while b.outcome.is_none() && !blocked {
        b.tick();
        blocked = b.live_enemies.iter().any(|&e| b.world.blocked_by[e as usize].is_some_and(|x| toks.contains(&x)));
    }
    assert!(blocked, "an enemy is blocked by a roadblock");
    // switched back: the C7 refusal, no unit
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert!(b.refused.iter().any(|(m, k)| *m == Mech::PredefinedToken && k == "trap_097_hstone"), "{:?}", b.refused);
    assert!(b.live_ops.is_empty());
}
