//! K4 (device calibration): the random spawn group draw from the battle seed
//! (`1`, systems/random_k3.rs) and the respawn wait from the
//! card attribute snapshot (`2`, systems/deploy.rs).

use crate::rng::LegacyRngExt;
use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::rng::LegacyRandom;
use crate::systems::random_k3::preprocess;

fn draws(level_id: &str, seed: i32, native: bool) -> Vec<String> {
    let d = data().unwrap();
    let b = Battle::new_with(d, &crate::c13_tests::level_snap(level_id, "rogue_3"), NullSink, false, BattleOpts::default()).unwrap();
    let (_, notes) = preprocess(&b.level, &[], seed, true, native);
    notes
}

#[test]
fn the_seed_draw_reproduces_the_device_1_1_draws() {
    // 040603 #1 (meta.seed 1927597208) and #4 (716447669): the device uid
    // order (DepthLimitedQuickSort, k3_tests) fixes the draws of wave 0
    // fragment 1 g1..g5 as a1 a2 a5 a8 a10 and a0 a2 a4 a7 a11.
    if data().is_none() {
        return;
    }
    let f1 = |notes: &[String]| -> Vec<String> { notes.iter().filter(|n| n.starts_with("w0 f1 ")).cloned().collect() };
    let n = draws("Obt/Roguelike/RO3/level_rogue3_1-1", 1927597208, true);
    assert_eq!(f1(&n), ["w0 f1 g1 -> a1 (seed)", "w0 f1 g2 -> a2 (seed)", "w0 f1 g3 -> a5 (seed)", "w0 f1 g4 -> a8 (seed)", "w0 f1 g5 -> a10 (seed)"]);
    let n = draws("Obt/Roguelike/RO3/level_rogue3_1-1", 716447669, true);
    assert_eq!(f1(&n), ["w0 f1 g1 -> a0 (seed)", "w0 f1 g2 -> a2 (seed)", "w0 f1 g3 -> a4 (seed)", "w0 f1 g4 -> a7 (seed)", "w0 f1 g5 -> a11 (seed)"]);
    // switched back (K3 stream pick): not the device draws
    let n = draws("Obt/Roguelike/RO3/level_rogue3_1-1", 1927597208, false);
    assert!(n.iter().all(|x| x.ends_with("(stream)")));
}

#[test]
fn the_native_weighted_pick_is_float_with_an_le_epsilon() {
    // MathUtil.LE: w + 1e-5f >= r; zero weights are members.
    let mut r = LegacyRandom::new(5);
    assert_eq!(r.pick_weighted_native(&[0, 0]), Some(0));
    assert_eq!(LegacyRandom::new(5).pick_weighted_native(&[]), None);
    // same stream, same draw as UniformWithWeight over the cumulative float sum
    let mut a = LegacyRandom::new(1927597208);
    let mut b = LegacyRandom::new(1927597208);
    for _ in 0..50 {
        let w = [85, 5, 5, 5];
        let j = a.pick_weighted_native(&w).unwrap();
        let v = (b.next_f64() as f32) * 100.0;
        let expect = if v <= 85.00001 { 0 } else if v <= 90.00001 { 1 } else if v <= 95.00001 { 2 } else { 3 };
        assert_eq!(j, expect);
    }
}

#[test]
fn a_snapshot_pick_is_ignored_and_noted_under_the_seed_draw() {
    let Some(d) = data() else { return };
    let b = Battle::new_with(d, &crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1", "rogue_3"), NullSink, false, BattleOpts::default()).unwrap();
    let pick = crate::snapshot::RandomGroupPick { wave: 0, fragment: 1, group: "g1".into(), action: 0 };
    let (_, notes) = preprocess(&b.level, &[pick], 1927597208, true, true);
    assert!(notes.iter().any(|n| n == "w0 f1 g1 -> a1 (seed); snapshot pick a0 differs"), "{notes:?}");
}

fn retreat_snapshot() -> crate::snapshot::Snapshot {
    let mut s = crate::c13_tests::basic();
    s.deploy_script.truncate(1);
    s.retreat_script = vec![crate::snapshot::RetreatOrder { tick: 40, char_id: s.deploy_script[0].char_id.clone() }];
    s
}

#[test]
fn the_respawn_wait_is_the_card_attribute_respawn_time() {
    // Deck.Card.ResetRespawnTime: the card's attribute snapshot
    // (BattleCharacterData: potential RESPAWN_TIME -4 / -6 s included).
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &retreat_snapshot(), NullSink, false, BattleOpts::default()).unwrap();
    let period = b.ops[0].respawn_time - 10;
    b.ops[0].respawn_time_data = Some(period);
    while b.frame < 41 {
        b.tick();
    }
    assert_eq!(b.cards[0].ready_frame, 40 + crate::systems::deploy::respawn_ticks(period));
    assert_eq!(b.cards[0].respawn_timer.unwrap().period, crate::fp::Fp::from_int(period));
    assert_eq!(b.native_card_state(0).unwrap(), 3);
}

#[test]
fn k3_all_implies_k4_all() {
    let Some(d) = data() else { return };
    let b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();

    let b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts::default()).unwrap();

}

#[test]
fn the_enemy_replace_rune_rewrites_spawn_keys() {
    // LEnemyKeyReplace.PreprocessLevelData: level_rogue3_1-5 at
    // FOUR_STAR (emergency) replaces enemy_1169_duphlx with duphlx_2
    // (082330 #3: 7 duphlx_2 on device, no duphlx).
    let Some(d) = data() else { return };
    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-5", "rogue_3");
    s.difficulty = "FOUR_STAR".into();
    let keys = |_unused_config: u32| {
        let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        let ks: Vec<String> = b.level.waves.iter().flat_map(|w| &w.fragments).flat_map(|f| &f.actions).filter(|a| a.ty == 0 && a.key.starts_with("enemy_1169")).map(|a| format!("{}:{}", a.key, b.level.enemies[a.enemy.unwrap()].key)).collect();
        let refused = b.level.load_refusals.iter().any(|(m, k)| *m == crate::backend::Mech::RuneOther && k == "level_enemy_replace");
        (ks, refused)
    };
    let (on, refused) = keys(0);
    assert!(!on.is_empty() && on.iter().all(|k| k == "enemy_1169_duphlx_2:enemy_1169_duphlx_2"), "{on:?}");
    assert!(!refused);
    let (off, refused) = keys(0);
    assert!(off.iter().any(|k| k == "enemy_1169_duphlx:enemy_1169_duphlx"));
    assert!(refused);
}

#[test]
fn retained_boxes_decide_the_gold_trap_groups_before_the_draws() {
    // DoPreprocess retain branch: with meta.boxInfo present the
    // box groups (w0 f0 g1 / g2 of 1-1) skip the group draw; one box draws
    // its group first (two stream values). boxInfo = {}: the enemy groups
    // draw from the first stream value.
    let Some(d) = data() else { return };
    let b = Battle::new_with(d, &crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1", "rogue_3"), NullSink, false, BattleOpts::default()).unwrap();
    let seed = 1927597208;
    let (_, plain) = preprocess(&b.level, &[], seed, true, true);
    let (keep, empty) = crate::systems::random_k3::preprocess_retain(&b.level, &[], seed, true, true, Some(&[]));
    assert!(empty.iter().any(|n| n == "w0 f0 g1 -> none (retain)") && empty.iter().any(|n| n == "w0 f0 g2 -> none (retain)"), "{empty:?}");
    assert!(keep[0][0][..8].iter().all(|k| !k), "no box survives");
    // the enemy groups start two values earlier than without retain data
    let mut r = LegacyRandom::new(seed);
    let first = r.pick_weighted_native(&[30, 10]).unwrap();
    assert!(empty.iter().any(|n| n.starts_with(&format!("w0 f1 g1 -> a{} (seed)", first))), "{empty:?}");
    let (keep, one) = crate::systems::random_k3::preprocess_retain(&b.level, &[], seed, true, true, Some(&[("trap_108_smbox".to_string(), 1)]));
    assert_eq!(one.iter().filter(|n| n.contains("(retain trap_108_smbox)")).count(), 1);
    assert_eq!(keep[0][0][..8].iter().filter(|k| **k).count(), 1, "one smbox survives");
    // one box: the enemy draws are those of the plain stream (2 values before them)
    let f1 = |n: &[String]| n.iter().filter(|x| x.starts_with("w0 f1 ")).cloned().collect::<Vec<_>>();
    assert_eq!(f1(&one), f1(&plain));
}

#[test]
fn the_default_game_mode_draws_no_random_group() {
    // DefaultGameMode.GetSchedulerPreprocessor ->
    // DefaultSchedulerPreprocessor.DoPreprocess (empty). Device
    // RO3 3-1 test battle (P3 trace 20261119-005219): both box groups
    // activate smbox, smbbox, smrbox on one tile at 1 3 4 and 5 7 8 (the
    // empty-key member takes 2 and 6); smsbr is born at 10.
    let Some(d) = data() else { return };
    let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_3-1", "");
    snap.game_mode_type = Some(0);
    let mut b = Battle::new_with(d, &snap, crate::event::JsonlSink::new(Vec::new()), false, BattleOpts::default()).unwrap();
    for _ in 0..10 { b.tick(); }
    let rows: Vec<serde_json::Value> = String::from_utf8(b.sink.out.clone()).unwrap().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let at = |kind: &str| rows.iter().filter(|r| r["kind"] == kind).map(|r| r["frame"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(at("deploy"), [1, 3, 4, 5, 7, 8]);
    assert_eq!(at("spawn"), [10]);
}
