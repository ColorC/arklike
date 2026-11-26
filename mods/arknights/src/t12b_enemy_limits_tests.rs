//! CheckAvailable/Init subchain only; no native cast/finish equivalence claim.
use crate::battle::{ Battle, BattleOpts};

use crate::enemy_skill::{EnemySkillImpl as Skill, RandomCastChild, is_used_up};
use crate::event::JsonlSink;
use crate::fp::Fp;
use crate::prefab::{Comp, EnemyPrefab};
use serde_json::json;
use std::sync::Arc;

type B = Battle<JsonlSink<Vec<u8>>>;

const CANDIDATE_MASK: u32 = 131072 & !1048576;

fn base(mask: u32) -> (B, usize, Skill) {
    let d = crate::c10e_tests::data().expect("production data required");
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    let b = Battle::new_with(d, &s, JsonlSink::new(Vec::new()), false,
        // Synthetic limit probes have no original ActiveBuff spell plan.
        BattleOpts {   ..Default::default() }).unwrap();
    let t = b.level.enemies.iter().position(|t| t.prefab == "enemy_2003_rockman").unwrap();
    let skill = b.level.enemies[t].skills.iter().find(|s| matches!(s, Skill::CooldownCast { .. })).unwrap().clone();
    (b, t, skill)
}

fn self_selector() -> Arc<crate::selector_runtime::SelectorSpec> {
    let p = EnemyPrefab { comps: vec![Comp { path: "probe/self".into(), class: "SelfSelector".into(), ..Default::default() }], ..Default::default() };
    let mut a = Comp::default();
    a.opts.insert("_selector".into(), json!({"$ref":"probe/self#SelfSelector"}));
    Arc::new(crate::selector_runtime::compile_selector(&p, &a, &|_| None).unwrap())
}

// Four existing runtime hosts with the same input period and limit. A real
// bound buff provides observable work; the tests do not add production assets.
fn fixture(kind: usize, limit: i64, init: i64, sp: i64, mask: u32) -> (B, u32) {
    let (mut b, t, mut cast) = base(mask);
    let Skill::CooldownCast { buffs, .. } = &cast else { unreachable!() };
    let buffs = buffs.clone();
    assert!(!buffs.is_empty());
    let key = "limit_probe".to_string();
    let cooldown = Fp::from_int(5);
    let init_cooldown = Fp::from_int(init);
    let skill = match kind {
        0 => Skill::CooldownSelfBuff { prefab_key: key, cooldown, init_cooldown,
            max_trigger: limit, ignore_silence: true, buffs, anim: String::new() },
        1 => Skill::ActiveBuffCooldown { prefab_key: key, cooldown, init_cooldown,
            max_trigger: limit, ignore_silence: true, buffs, life: None, native_spell: None },
        2 => {
            let Skill::CooldownCast { prefab_key, cooldown: cd, init_cooldown: ic, max_trigger,
                ignore_silence, trigger_selector, ability_selector, pre_delay, damage, projectile, .. } = &mut cast else { unreachable!() };
            *prefab_key = key; *cd = cooldown; *ic = init_cooldown; *max_trigger = limit;
            *ignore_silence = true; *trigger_selector = None; *ability_selector = Some(self_selector());
            *pre_delay = Fp::ZERO; *damage = None; *projectile = None;
            cast
        }
        3 => Skill::CooldownRandomCast { prefab_key: key, cooldown, init_cooldown,
            max_trigger: limit, ignore_silence: true, search_tick_frames: 3,
            trigger_selector: None, min_targets: 0, sp_cost: Fp::from_int(sp),
            children: vec![RandomCastChild { ability_selector: Some(self_selector()), buffs, pre_delay: Fp::ZERO }] },
        _ => unreachable!(),
    };
    b.level.enemies[t].skills = vec![skill];
    b.register_enemy_skill_specs();
    // Let the scheduler compile and choose its real route. Then isolate a
    // fresh Init input for this readiness unit test (no route substitution).
    let mut spawned = None;
    for _ in 0..4000 {
        b.tick();
        spawned = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize]
            .is_some_and(|e| e.template as usize == t));
        if spawned.is_some() { break; }
    }
    let uid = spawned.expect("scheduled rockman");
    b.world.enemy_skill_cd[uid as usize].clear();
    b.world.enemy_skill_search[uid as usize].clear();
    b.dt = Fp::ONE;
    b.sink.out.clear();
    (b, uid)
}

#[test]
fn used_up_is_a_signed_comparison_and_zero_is_not_unlimited() {
    for count in [0, 1, 3, i32::MAX as u32, u32::MAX] {
        assert!(!is_used_up(-1, count, true));
        assert!(!is_used_up(-7, count, true));
    }
    assert!(is_used_up(0, 0, true));
    assert!(!is_used_up(2, 1, true));
    assert!(is_used_up(2, 2, true));
    assert!(is_used_up(2, 3, true));
    assert!(!is_used_up(0, u32::MAX, true), "native count bits represent signed -1");
    assert!(is_used_up(0, u32::MAX, false), "historical unsigned comparison");
}

#[test]
fn bound_zero_limit_reaches_classifier_and_rollback_restores_normalization() {
    let (b, t, _) = base(CANDIDATE_MASK);
    let t = &b.level.enemies[t];
    let mut obj = crate::enemy_skill_objects::catalog().enemies[&t.prefab].iter()
        .find(|s| s.skill_key == "StunAttack").unwrap().clone();
    let row = t.skills_raw.iter().find(|s| s["prefabKey"] == "StunAttack").unwrap();
    for value in [-7, -1, 0, 1, 2] {

        obj.settings.max_trigger_time = value;
        let Skill::CooldownCast { max_trigger, .. } = crate::enemy_skill_objects::classify_bound(t, row, &obj).unwrap() else { panic!("cast"); };
        assert_eq!(max_trigger, i64::from(value));
    }
    let mut p = crate::prefab::get().enemy(&t.prefab).unwrap().clone();
    p.comps.iter_mut().find(|c| c.path == obj.path && c.class == "EnemySkill").unwrap()
        .opts.insert("_maxTriggerTime".into(), json!(0));

    let Skill::CooldownCast { max_trigger, .. } = crate::enemy_skill::classify_with_prefab(t, row, &p).unwrap() else { panic!("cast"); };
    assert_eq!(max_trigger, -1);
    let zeros: Vec<_> = crate::enemy_skill_objects::catalog().enemies.values().flatten()
        .filter(|s| s.settings.max_trigger_time == 0).map(|s| s.path.as_str()).collect();
    assert_eq!(zeros.len(), 2, "both authored bbrain Aoe limits survive sparse extraction");
}

#[test]
fn zero_limit_prevents_search_cast_rng_and_sp_spending_in_every_cooldown_host() {
    for kind in 0..4 {
        let (mut b, uid) = fixture(kind, 0, 0, 2, CANDIDATE_MASK);
        b.world.enemy_sp[uid as usize] = Fp::from_int(9);
        let draws = b.rng_rolls;
        for _ in 0..12 { b.enemy_skill_tick(uid); }
        assert_eq!(b.world.enemy_skill_cd[uid as usize][0].1, 0, "kind {kind}");
        assert_eq!(b.world.enemy_sp[uid as usize], Fp::from_int(9));
        assert_eq!(b.rng_rolls, draws);
        assert!(!String::from_utf8(b.sink.out.clone()).unwrap().contains("limit_probe"));
        assert!(b.pending_enemy_casts.is_empty());
    }
}

#[test]
fn every_cooldown_family_consumes_its_initial_period_and_stops_at_limit() {
    for kind in 0..4 {
        let (mut b, uid) = fixture(kind, 1, 3, 0, CANDIDATE_MASK);
        let u = uid as usize;
        for left in [2, 1] {
            b.enemy_skill_tick(uid);
            assert_eq!(b.world.enemy_skill_cd[u][0], (Fp::from_int(left), 0), "kind {kind}");
        }
        b.enemy_skill_tick(uid);
        assert_eq!(b.world.enemy_skill_cd[u][0], (Fp::from_int(5), 1));
        let draws = b.rng_rolls;
        for _ in 0..12 { b.enemy_skill_tick(uid); }
        assert_eq!(b.world.enemy_skill_cd[u][0].1, 1);
        assert_eq!(b.rng_rolls, draws);
        assert!(String::from_utf8(b.sink.out.clone()).unwrap().contains("limit_probe"));
    }
}

#[test]
fn random_group_sp_does_not_bypass_initial_or_repeated_cooldown() {
    let (mut b, uid) = fixture(3, -1, 3, 2, CANDIDATE_MASK);
    let u = uid as usize;
    let draws = b.rng_rolls;
    for _ in 0..3 { b.enemy_skill_tick(uid); }
    assert_eq!(b.world.enemy_skill_cd[u][0], (Fp::ZERO, 0), "timer advances with insufficient SP");
    assert_eq!(b.rng_rolls, draws);
    b.world.enemy_sp[u] = Fp::from_int(8);
    b.enemy_skill_tick(uid);
    assert_eq!(b.world.enemy_skill_cd[u][0], (Fp::from_int(5), 1));
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(6));
    for _ in 0..4 { b.enemy_skill_tick(uid); }
    assert_eq!(b.world.enemy_skill_cd[u][0].1, 1, "enough SP still waits for timer");
    assert_eq!(b.rng_rolls, draws + 1);
    b.enemy_skill_tick(uid);
    assert_eq!(b.world.enemy_skill_cd[u][0].1, 2);
    assert_eq!(b.rng_rolls, draws + 2);
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(4));
}
