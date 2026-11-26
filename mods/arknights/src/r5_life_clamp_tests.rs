//! Review round 5: the life point never goes below zero.
//! DefaultGameMode.OnEnemyReachExit -> BattleController.ModifyLifePoint
//!  -> _DoApplyGlobalModifier L194-201 -> SetLifePoint
//!  (value <= 0 writes 0). Sim 162818-rogue_3-1793175611-007 ended at
//! life -4 when enemy_2050_smsha (lifePointReduce 5) reached the exit with 1 left.

use crate::battle::{Battle, BattleOpts, Outcome};
use crate::event::NullSink;

fn battle() -> Battle<NullSink> {
    let data = crate::c10e_tests::data().expect("source integration gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap()
}

#[test]
fn life_delta_clamps_at_zero_and_reports_the_actual_loss() {
    let mut b = battle();
    b.life = 1;
    assert_eq!(b.apply_life_delta(-5), (1, 0));
    assert_eq!(b.life, 0);
    b.life = 3;
    assert_eq!(b.apply_life_delta(-1), (3, 2));
    assert_eq!(b.apply_life_delta(2), (2, 4), "a gain has no upper clamp in SetLifePoint 0600fc43");
}

#[test]
fn overshooting_reach_exit_ends_the_battle_at_zero_life() {
    let mut b = battle();
    let mut uid = None;
    for _ in 0..20000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() { uid = Some(u); break; }
        assert!(b.outcome.is_none());
    }
    let u = uid.expect("fixture spawns an enemy");
    let mut e = b.world.enemy[u as usize].expect("enemy component");
    e.unharmful = false;
    e.life_point_reduce = 5;
    b.world.enemy[u as usize] = Some(e);
    b.life = 1;
    b.enemy_escape(u);
    assert_eq!(b.life, 0);
    b.tick();
    assert_eq!(b.outcome, Some(Outcome::Lose));
    assert_eq!(b.life, 0);
}
