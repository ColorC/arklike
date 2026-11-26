//! K2 (device calibration): the scheduler as the native coroutine chain
//! (systems/sched_k2.rs).

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::data::{Action, Fragment, Wave};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::systems::sched_k2::{delay_to_born, introsort, wait_frames};

/// `BattleController.deltaPlayTime` as float (FP 143165440 / 2^32).
fn dt() -> f32 {
    (143165440.0_f64 / 4294967296.0) as f32
}

#[test]
fn wait_frames_round_to_even_with_a_one_frame_floor() {
    // AsyncUtil.<WaitForFixedSeconds>d__0.
    assert_eq!(wait_frames(0.0, dt()), 1);
    assert_eq!(wait_frames(-1.0, dt()), 1);
    assert_eq!(wait_frames(0.3, dt()), 9);
    assert_eq!(wait_frames(1.0, dt()), 30);
    assert_eq!(wait_frames(2.7, dt()), 81);
    assert_eq!(wait_frames(0.5 * dt(), dt()), 1); // 0.5 -> 0 (to even) -> floor 1
    assert_eq!(wait_frames(2.5 * dt(), dt()), 2); // 2.5 -> 2 (to even)
}

#[test]
fn queue_sort_is_dotnet_introsort() {
    // <= 16 items: insertion sort, stable for equal keys.
    let mut a: Vec<(i32, usize)> = (0..16).map(|i| (0, i)).collect();
    introsort(&mut a, &|x, y| x.0.cmp(&y.0) as i32);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
    // 19 equal keys (the size of level_rogue3_1-1 wave 0 fragment 1):
    // median-of-three partition, then insertion sort -- not stable.
    let mut a: Vec<(i32, usize)> = (0..19).map(|i| (0, i)).collect();
    introsort(&mut a, &|x, y| x.0.cmp(&y.0) as i32);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, 16, 15, 14, 13, 12, 11, 10, 17, 9, 7, 6, 5, 4, 3, 2, 1, 8, 18]);
    // keys still end up ordered
    let mut a: Vec<(i32, usize)> = (0..40).map(|i| ((i * 7919 % 13) as i32, i)).collect();
    introsort(&mut a, &|x, y| x.0.cmp(&y.0) as i32);
    assert!(a.windows(2).all(|w| w[0].0 <= w[1].0));
}

#[test]
fn delay_to_born_reads_the_prefab_field() {
    assert_eq!(delay_to_born("enemy_10002_trtrsl"), (1.0, false));
    assert_eq!(delay_to_born("enemy_10103_mjcppp"), (1.0, true));
    assert_eq!(delay_to_born("enemy_1116_liprr"), (0.0, false));
}

fn spawn_action(template: &Action, pre: f32, count: i64) -> Action {
    Action { pre_delay: Fp::from_f32(pre), count, interval: Fp::ZERO, group: None, pack: None, hidden: None, auto_preview: false, auto_display: false, block_fragment: false, ..template.clone() }
}

/// A battle on the basic fixture whose waves are replaced by `waves`
/// (`valid` per action as given); returns the frames of the first `n`
/// spawns (or fewer by `max` frames).
fn spawn_frames(opts: BattleOpts, waves: Vec<Wave>, invalid: &[(usize, usize, usize)], n: usize, max: u32) -> (Vec<u32>, Battle<NullSink>) {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, opts).unwrap();
    b.level.waves = waves;
    b.sched = crate::systems::scheduler::Scheduler::new(&b.level, &[], &mut crate::rng::LegacyRandom::new(1));
    for &(w, f, a) in invalid {
        b.sched.valid[w][f][a] = false;
    }
    let mut out = Vec::new();
    let mut seen = b.spawned;
    while out.len() < n && b.frame < max {
        b.tick();
        while seen < b.spawned {
            out.push(b.frame);
            seen += 1;
        }
    }
    (out, b)
}

fn first_spawn(b: &Battle<NullSink>) -> Action {
    b.level.waves.iter().flat_map(|w| &w.fragments).flat_map(|f| &f.actions).find(|a| a.ty == 0 && a.enemy.is_some()).unwrap().clone()
}

fn template_action() -> Action {
    let d = data().unwrap();
    let b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts::default()).unwrap();
    first_spawn(&b)
}

fn wave(frags: Vec<Vec<Action>>, max_wait: f32) -> Wave {
    Wave { pre_delay: Fp::ZERO, post_delay: Fp::ZERO, max_wait: Fp::from_f32(max_wait), fragments: frags.into_iter().map(|actions| Fragment { pre_delay: Fp::ZERO, actions }).collect() }
}

#[test]
fn every_executed_queue_item_costs_one_frame() {
    // ExecuteActionQueue d__21 yields each executor; _DoSpawn
    // d__126 yields the frame token once. The coroutine starts
    // before frame 1, its zero predelay costs one frame.
    if data().is_none() {
        return;
    }
    let t = template_action();
    let w = || vec![wave(vec![vec![spawn_action(&t, 0.0, 3)]], -1.0)];
    let (k, _) = spawn_frames(BattleOpts::default(), w(), &[], 3, 200);
    assert_eq!(k, vec![1, 2, 3]);
    let (old, _) = spawn_frames(BattleOpts {  ..Default::default() }, w(), &[], 3, 200);

}

#[test]
fn an_invalid_item_keeps_its_wait_but_costs_no_frame() {
    // Waits are relative to the previous item; `isValid` false skips the
    // executor. A at 0, B (invalid) at 0.5 s, C at 1.0 s: A frame 1, then
    // 15 + 15 frames from frame 2.
    if data().is_none() {
        return;
    }
    let t = template_action();
    let frags = vec![vec![spawn_action(&t, 0.0, 1), spawn_action(&t, 0.5, 1), spawn_action(&t, 1.0, 1)]];
    let (k, _) = spawn_frames(BattleOpts::default(), vec![wave(frags, -1.0)], &[(0, 0, 1)], 2, 400);
    assert_eq!(k, vec![1, 32]);
}

#[test]
fn auto_preview_companions_take_their_frames() {
    // _DealAction: an autoPreviewRoute SPAWN at 3 s queues a
    // PREVIEW_CURSOR (2 items, 0.3 s apart) at 0 s; each yields once.
    if data().is_none() {
        return;
    }
    let t = template_action();
    let mut a = spawn_action(&t, 3.0, 1);
    a.auto_preview = true;
    let (k, _) = spawn_frames(BattleOpts::default(), vec![wave(vec![vec![a.clone()]], -1.0)], &[], 1, 400);
    // preview 1 (frame 1), +1, wait 9, preview 2 (frame 11), +1, wait 81.
    assert_eq!(k, vec![93]);
    a.auto_preview = false;
    let (k, _) = spawn_frames(BattleOpts::default(), vec![wave(vec![vec![a]], -1.0)], &[], 1, 400);
    assert_eq!(k, vec![91]);
}

#[test]
fn wave_cap_hands_over_with_enemies_alive_and_clears_the_wave() {
    // _DealWave: WaitWhileForFixedSeconds(maxTimeWaitingForNextWave,
    // _CheckWaveNotFinish) when a next wave exists, then
    // m_managedWaveEnemies.Clear and WaitForPostDelay.
    if data().is_none() {
        return;
    }
    let t = template_action();
    let waves = vec![wave(vec![vec![spawn_action(&t, 0.0, 1)]], 1.0), wave(vec![vec![spawn_action(&t, 0.0, 1)]], -1.0)];
    let (k, b) = spawn_frames(BattleOpts::default(), waves, &[], 2, 400);
    // spawn 1; queue ends 2; block wait tested 3 -> wave wait made 3,
    // tested from 4, cap 30 tests -> 33; post delay 1 -> 34; predelay 1 -> 35.
    assert_eq!(k, vec![1, 35]);
    assert_eq!(b.sched.unmanaged.len(), 1, "the wave 0 enemy was let go of");
    assert_eq!(b.sched.wave_live, 1, "only the wave 1 enemy counts");
}

#[test]
fn action_spawn_flags_are_gameplay_state() {
    if data().is_none() {
        return;
    }
    let t = template_action();
    let mut a = spawn_action(&t, 0.0, 1);
    a.managed_by_scheduler = false;
    a.dont_block_wave = true;
    a.unharmful_and_always_count_as_killed = true;
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts::default()).unwrap();
    let uid = 0usize;
    b.world.enemy[uid] = Some(crate::world::EnemyComp {
        template: 0, block_cost: 1, apply_way: 1, range_radius: Fp::ONE,
        life_point_reduce: 1, flying: false, unblockable: false,
        unharmful: false, always_count_as_killed: false,
    });
    b.sched.wave_live = 1;
    b.apply_action_spawn_options(uid as crate::world::Uid, &a);
    let enemy = b.world.enemy[uid].unwrap();
    assert!(enemy.unharmful && enemy.always_count_as_killed);
    assert_eq!(b.sched.wave_live, 0);
    assert!(b.sched.unmanaged.contains(&(uid as crate::world::Uid)));
}
