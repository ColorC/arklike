//! A6 g9d: `_timeMode` 2 (FIXED_TIME) clip-less enemy attack slots --
//! `enemy_2130_dyswrd: mode 0 _attack/_combat... no Spine clip (cast
//! length)` in ro5_b_9_e / ro5_b_10 / ro5_b_10_b.
//! Native (rule-spec): AbstractAnimatedAbility.get_cooldown f91d60 L97-102
//! (`_timeMode` 2 -> FP(`_cooldown`)), get_needSpecifiedCooldown f92190 L41,
//! DoAttach f90640 L50-75 (modes 1 / 3 rewrite `_cooldown`; timer
//! ResetButKeepPastTime(get_cooldown)), UpdatePlaybackSpeed f91530 L68-77
//! (empty `_animKey`: GetAnimationTime fails, m_attackTime = get_cooldown,
//! scale 1) and L158-173 (`_waitForAttackEvent`: m_preDelay = m_attackTime).
use crate::{
    backend::Mech,
    battle::{Battle, BattleOpts},
    enemy_sm::{self, SlotKind},
    event::NullSink,
    fp::Fp,
    world::Uid,
};
type B = Battle<NullSink>;

const DYSWRD: &str = "enemy_2130_dyswrd";
const SLOT: &str = "enemy_2130_dyswrd/Modes/Default/Body/Attack";
const STAGES: [(&str, &str); 3] = [
    ("ro5_b_9_e", "Obt/Roguelike/RO5/level_rogue5_b-9-e"),
    ("ro5_b_10", "Obt/Roguelike/RO5/level_rogue5_b-10"),
    ("ro5_b_10_b", "Obt/Roguelike/RO5/level_rogue5_b-10-b"),
];

fn battle(stage: &str, level: &str, squad: bool) -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let mut s = crate::c10e_tests::snap("rogue_5", stage, &serde_json::json!(level));
    if squad {
        s.squad = vec![crate::c10o_tests::top(data, "char_102_texas", 0)];
        let initial = Battle::new(data, &s, NullSink, false).unwrap();
        s.deploy_script = crate::sweep::auto_deploy(&initial.level, &initial.ops);
    }
    Some(Battle::new_with(data, &s, NullSink, false, BattleOpts::default()).unwrap())
}


fn template(b: &B, stage: &str) -> usize {
    b.level.enemies.iter().position(|t| t.key == DYSWRD).unwrap_or_else(|| panic!("{stage}: {DYSWRD} template loaded"))
}

/// Scheduler.spawn_enemy: the template refusals are emitted at the first
/// spawn (enemy_refusals_done), as in the full run.
fn spawn(b: &mut B, t: usize) -> Uid {
    let route = b.plans.iter().position(Option::is_some).expect("a compiled level route");
    let u = b.world.len() as Uid;
    b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
    assert!(b.world.enemy[u as usize].is_some(), "{:?}", b.refused);
    u
}

fn dyswrd_slot_refusals(b: &B) -> Vec<String> {
    b.refused.iter()
        .filter(|(m, d)| matches!(m, Mech::EnemyStateMachine | Mech::EnemyHitTiming) && d.contains(DYSWRD))
        .map(|(_, d)| d.clone())
        .collect()
}

#[test]
// The slot compiles a cast length and hit point from the original inputs:
// `_cooldown` 0.0 -> m_attackTime 0, the hit at the cast end (no OnAttack
// event can arrive without a clip), period 0 (ready every frame).
fn dyswrd_fixed_time_slot_compiles_cast_length_and_hit_point() {
    let m = &enemy_sm::modes_of(DYSWRD)[0];
    let a = m.attack.as_ref().expect("SelectorTrigger `_attack` reachable");
    let c = m.combat_own.as_ref().expect("`_combat`");
    assert_eq!(a.path, SLOT);
    assert_eq!(c.path, SLOT, "`_attack` and `_combat` name one RangedAttack object");
    assert_eq!(a.kind, SlotKind::Ranged(Some("projectile_enemy_dyswrd")));
    assert!(a.clip.is_none(), "empty `_animKey`: no Spine clip");
    assert!(a.timing.is_none(), "the legacy attack_timing record keeps `_timeMode 2`");
    for mode in [0usize, 1] {
        let clock = crate::enemy_slot_clock::for_slot(SLOT, "RangedAttack", mode).unwrap()
            .unwrap_or_else(|| panic!("mode {mode}: native clock"));
        assert_eq!(clock.time_mode, 2);
        assert!(clock.own_period() && clock.waits_event() && clock.clip.is_none());
        // The owner's attack time (enemy_database baseAttackTime 5.0) is
        // not the period of a `_timeMode` 2 ability.
        let v = clock.values(Fp::from_int(5), Fp::ONE, Fp::ONE).unwrap();
        assert_eq!(v.cooldown, Fp::ZERO, "period = FP(`_cooldown` 0.0)");
        assert_eq!(v.duration, Fp::ZERO, "m_attackTime = get_cooldown, no clip scaling");
        assert_eq!(v.pre_delay, Fp::ZERO, "hit point = m_attackTime (wait for attack event, no clip)");
    }
}

#[test]
// The load-time EnemyStateMachine refusal and any runtime EnemyHitTiming
// refusal of the dyswrd slot are gone in the three stages of the full run.
fn the_three_rogue5_stages_no_longer_refuse_the_dyswrd_slots() {
    for (stage, level) in STAGES {
        let Some(mut b) = battle(stage, level, false) else { return };
        let ti = template(&b, stage);
        let load = b.sm_refusals(ti);
        assert!(!load.iter().any(|r| r.contains("no Spine clip")), "{stage}: {load:?}");
        assert!(load.is_empty(), "{stage}: {load:?}");
        spawn(&mut b, ti);
        for _ in 0..30 * 20 {
            if b.outcome.is_some() { break; }
            b.tick();
        }
        let bad = dyswrd_slot_refusals(&b);
        assert!(bad.is_empty(), "{stage}: {bad:?}");
    }
}
