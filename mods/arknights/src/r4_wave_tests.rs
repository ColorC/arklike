//! Review round 4: the boss `enemy_2054_smdeer` (level_rogue3_b-4) Madness
//! talent -- ToggleablePassiveBuffAbility + HpRatioToggleChecker whose
//! buffs are `enemy_smdeer_mad[attack]` (ModifyAttackMaxTileNum,
//! FinishCurrentWave), `damage_resistance[inf]` (DamageScale `_isOneMinus`)
//! and `enemy_smdeer_mad[skill]` (ModifyEnemySkillMaxTarget). Expectations
//! come from the enemy description (「生命值低于一半时受到的物理与法术伤害降低」),
//! the talent blackboard (Madness.damage_resistance 0.6) and the device
//! trace of 071343-rogue_3-1792883622-017 (the next wave spawned at frame
//! ~4840 with the boss alive at 63607 / 240000 hp).

use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::world::Uid;

fn has_buff(b: &Battle<NullSink>, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

fn key_of(b: &Battle<NullSink>, u: Uid) -> String {
    b.world.enemy[u as usize].map(|e| b.level.enemies[e.template as usize].key.clone()).unwrap_or_default()
}

fn b4() -> Option<Battle<NullSink>> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_b-4", "rogue_3");
    Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).ok()
}

#[test]
fn the_madness_talent_compiles_without_refusal() {
    let Some(mut b) = b4() else { return };
    while b.frame < 10 {
        b.tick();
    }
    let bad: Vec<_> = b.refused.iter().filter(|(_, d)| d.contains("Madness") && !d.contains("attack@max_cnt")).collect();
    assert!(bad.is_empty(), "{bad:?}");
    // The boss's own tile attack and skills stay refused (the stub nodes
    // have nothing to write because of these).
    assert!(b.refused.iter().any(|(_, d)| d.contains("enemy_2054_smdeer: mode 0 _attack ProjectileToTileAbility")));
    assert!(b.refused.iter().any(|(_, d)| d.contains("enemy_2054_smdeer:Lasso")));
}

#[test]
fn half_hp_releases_the_boss_from_the_wave_and_resists_damage() {
    let Some(mut b) = b4() else { return };
    let boss = loop {
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| key_of(&b, u) == "enemy_2054_smdeer") {
            break u;
        }
        assert!(b.frame < 200, "boss spawns on frame ~3");
        b.tick();
    };
    for _ in 0..5 {
        b.tick();
    }
    assert!(!has_buff(&b, boss, "enemy_smdeer_mad[attack]"));
    assert!(!b.sched.unmanaged.contains(&boss), "the boss holds wave 0 at full hp");
    let live_before = b.sched.wave_live;
    assert!(live_before >= 1);
    let max = b.world.stats[boss as usize].max_hp;
    b.world.hp[boss as usize] = max.mul(Fp::from_ratio(49, 100));
    for _ in 0..3 {
        b.tick();
    }
    assert!(has_buff(&b, boss, "enemy_smdeer_mad[attack]"), "HpRatioToggleChecker on below half");
    // the talent buff key is "damage_resistance" (template damage_resistance[inf])
    assert!(has_buff(&b, boss, "damage_resistance"));
    // FinishCurrentWave -> Scheduler.FinishCurrentWave(false): the boss (and
    // every other live wave-0 enemy) no longer holds the wave.
    assert!(b.sched.unmanaged.contains(&boss));
    assert!(b.sched.wave_live < live_before);
}

#[test]
fn damage_scale_one_minus_reads_damage_resistance() {
    // Nodes.DamageScale.Execute: `_isOneMinus` key literal
    // "damage_resistance" (ELF ), factor max(0, 1 - v).
    let bb = |k: &str| (k == "damage_resistance").then_some(0.6);
    let p = crate::template::compile_template("damage_resistance", &bb).unwrap();
    let scales: Vec<Fp> = p.iter().filter_map(|(_, n)| if let crate::template::Node::DamageScale { scale, .. } = n { Some(*scale) } else { None }).collect();
    assert_eq!(scales, vec![Fp::ONE - Fp::from_data(0.6)]);
    // A value above 1 floors at 0.
    let bb = |k: &str| (k == "damage_resistance").then_some(1.5);
    let p = crate::template::compile_template("damage_resistance", &bb).unwrap();
    assert!(p.iter().all(|(_, n)| !matches!(n, crate::template::Node::DamageScale { scale, .. } if *scale != Fp::ZERO)));
    // Missing key still refuses (the native default 1.0 would zero the damage).
    assert!(crate::template::compile_template("damage_resistance", &|_| None).is_err());
}

#[test]
fn finish_current_wave_unsupported_skip_and_all_tracking_options_refuse() {
    let t = |opts: serde_json::Value| {
        let mut a = serde_json::json!({"$type": "Torappu.Battle.Action.Nodes+FinishCurrentWave, Assembly-CSharp", "_finishAndSkip": false, "_trackSourceAtNextWave": false, "_trackSourceAtWaveDelta": 0, "_trackAllManagedEnemiesAtNextWave": false, "_sourceType": "BUFF_OWNER"});
        for (k, v) in opts.as_object().unwrap() {
            a[k] = v.clone();
        }
        let body = serde_json::json!({"eventToActions": {"ON_BUFF_START": [a]}});
        crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &body, &|_| None, &|_| None))
    };
    assert!(t(serde_json::json!({})).is_ok());
    assert!(t(serde_json::json!({"_trackSourceAtNextWave":true})).is_ok());
    for k in ["_finishAndSkip", "_trackAllManagedEnemiesAtNextWave"] {
        let e = t(serde_json::json!({ k: true })).unwrap_err();
        assert!(e.contains(k), "{e}");
    }
}
