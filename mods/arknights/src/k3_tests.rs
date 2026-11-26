//! K3 (device calibration): predefined-trap block radius, random spawn
//! groups / packs (systems/random_k3.rs), the queue without the removed
//! actions and its `DepthLimitedQuickSort` order (systems/sched_k2.rs).

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::data::{Action, Fragment, Wave};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::RandomGroupPick;
use crate::systems::random_k3::preprocess;
use crate::systems::sched_k2::{depth_limited_quicksort, introsort, legacy_qsort};

fn basic() -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts::default()).unwrap())
}

fn tmpl(b: &Battle<NullSink>) -> Action {
    b.level.waves.iter().flat_map(|w| &w.fragments).flat_map(|f| &f.actions).find(|a| a.ty == 0 && a.enemy.is_some()).unwrap().clone()
}

fn member(t: &Action, key: &str, group: Option<&str>, pack: Option<&str>, weight: i64) -> Action {
    let mut a = t.clone();
    a.key = key.into();
    if key.is_empty() {
        a.enemy = None;
    }
    a.group = group.map(Into::into);
    a.pack = pack.map(Into::into);
    a.weight = weight;
    a.hidden = None;
    a.pre_delay = Fp::ZERO;
    a.count = 1;
    a
}

fn one_fragment(actions: Vec<Action>) -> Vec<Wave> {
    vec![Wave { pre_delay: Fp::ZERO, post_delay: Fp::ZERO, max_wait: Fp::from_int(-1), fragments: vec![Fragment { pre_delay: Fp::ZERO, actions }] }]
}

fn pick(group: &str, action: usize) -> RandomGroupPick {
    RandomGroupPick { wave: 0, fragment: 0, group: group.into(), action }
}

#[test]
fn quicksort_reproduces_the_device_1_1_creation_orders() {
    // level_rogue3_1-1 wave 0 fragment 1: 20 actions at time 0, groups
    // g1..g5 (a0/a1, a2/a3, a4/a5, a7/a8, a10/a11; even = liprr, odd =
    // liprr_2 except a7 = liprr_2 / a8 = liprr), a6 / a9 liprr_2, a12..a18
    // liprr, a19 in an off hidden group. The survivors of the draw, sorted
    // with all keys equal, give the device's uid order (040603 #1 and #4).
    let l2 = |a: usize| matches!(a, 1 | 3 | 5 | 6 | 7 | 9 | 11);
    let order = |chosen: [usize; 5]| -> String {
        let mut keep: Vec<usize> = chosen.to_vec();
        keep.extend([6, 9]);
        keep.sort();
        keep.extend(12..19);
        depth_limited_quicksort(&mut keep, &|_, _| 0);
        keep.iter().map(|&a| if l2(a) { "2" } else { "1" }).collect()
    };
    assert_eq!(order([1, 2, 5, 8, 10]), "11111112122121");
    assert_eq!(order([0, 2, 4, 7, 11]), "11111111112222");
    // the client's LegacySortUtil.qsort gives the same two orders
    let legacy = |chosen: [usize; 5]| -> String {
        let mut keep: Vec<usize> = chosen.to_vec();
        keep.extend([6, 9]);
        keep.sort();
        keep.extend(12..19);
        legacy_qsort(&mut keep, &|_, _| 0);
        keep.iter().map(|&a| if l2(a) { "2" } else { "1" }).collect()
    };
    assert_eq!(legacy([1, 2, 5, 8, 10]), "11111112122121");
    assert_eq!(legacy([0, 2, 4, 7, 11]), "11111111112222");
    // the 14 survivors under IntrospectiveSort stay in array order (<= 16)
    let mut a: Vec<usize> = (0..14).collect();
    introsort(&mut a, &|_, _| 0);
    assert_eq!(a, (0..14).collect::<Vec<_>>());
}

#[test]
fn quicksort_orders_keys_and_falls_back_to_heapsort() {
    let mut a: Vec<(i32, usize)> = (0..200).map(|i| ((i * 7919 % 37) as i32, i)).collect();
    depth_limited_quicksort(&mut a, &|x, y| x.0.cmp(&y.0) as i32);
    assert!(a.windows(2).all(|w| w[0].0 <= w[1].0));
    // equal keys: one Hoare pass reverses, the halves are sorted again
    let mut a: Vec<usize> = (0..5).collect();
    depth_limited_quicksort(&mut a, &|_, _| 0);
    assert_eq!(a, vec![3, 4, 2, 0, 1]);
}

#[test]
fn a_pick_removes_the_losers_and_their_packs() {
    let Some(mut b) = basic() else { return };
    let t = tmpl(&b);
    let k = t.key.clone();
    // level_rogue3_1-2 wave 0 fragment 1 shape: two members, each with a
    // pack mate outside the group.
    b.level.waves = one_fragment(vec![
        member(&t, &k, Some("g1"), Some("a1"), 50),
        member(&t, &k, None, Some("a1"), 0),
        member(&t, &k, Some("g1"), Some("a2"), 50),
        member(&t, &k, None, Some("a2"), 50),
        member(&t, &k, None, None, 0),
    ]);
    let (keep, notes) = preprocess(&b.level, &[pick("g1", 0)], 1, true, false);
    assert_eq!(keep[0][0], vec![true, true, false, false, true]);
    assert_eq!(notes, vec!["w0 f0 g1 -> a0 (snapshot)".to_string()]);
    let (keep, _) = preprocess(&b.level, &[pick("g1", 2)], 1, true, false);
    assert_eq!(keep[0][0], vec![false, false, true, true, true]);
    // rogue_1 (`RoguelikeSchedulerPreprocessor`): no pack pass
    let (keep, _) = preprocess(&b.level, &[pick("g1", 2)], 1, false, false);
    assert_eq!(keep[0][0], vec![false, true, true, true, true]);
}

#[test]
fn a_chosen_empty_member_is_removed_with_its_pack() {
    let Some(mut b) = basic() else { return };
    let t = tmpl(&b);
    let k = t.key.clone();
    b.level.waves = one_fragment(vec![member(&t, "", Some("g"), Some("p"), 85), member(&t, &k, Some("g"), None, 5), member(&t, &k, None, Some("p"), 0)]);
    let (keep, _) = preprocess(&b.level, &[pick("g", 0)], 1, true, false);
    assert_eq!(keep[0][0], vec![false, false, false]);
}

#[test]
fn without_a_pick_the_own_stream_draws_and_hidden_members_take_part() {
    let Some(mut b) = basic() else { return };
    let t = tmpl(&b);
    let k = t.key.clone();
    let mut hidden = member(&t, &k, Some("g"), None, 1);
    hidden.hidden = Some("off".into());
    b.level.waves = one_fragment(vec![hidden, member(&t, &k, Some("g"), None, 1)]);
    let mut seen = [false; 2];
    for seed in 0..64 {
        let (keep, notes) = preprocess(&b.level, &[], seed, true, false);
        assert_eq!(keep[0][0].iter().filter(|&&x| x).count(), 1);
        assert!(notes[0].ends_with("(stream)"));
        seen[keep[0][0].iter().position(|&x| x).unwrap()] = true;
    }
    assert_eq!(seen, [true, true], "the hidden member is drawn too");
    // a pick that is not a member falls back to the stream
    let (_, notes) = preprocess(&b.level, &[pick("g", 7)], 3, true, false);
    assert!(notes[0].contains("not a member"));
}

#[test]
fn removed_actions_leave_the_queue() {
    // _DealFragment only sees the actions DoPreprocess left: a removed
    // loser adds no wait (QUEUE_REMOVE); switched back it is an invalid
    // item that still waits (the K2 queue).
    let Some(d) = data() else { return };
    let t = tmpl(&basic().unwrap());
    let k = t.key.clone();
    let mut late = member(&t, &k, Some("g"), None, 1);
    late.pre_delay = Fp::from_int(2);
    let mut after = member(&t, &k, None, None, 0);
    after.pre_delay = Fp::ZERO;
    let waves = vec![
        Wave { pre_delay: Fp::ZERO, post_delay: Fp::ZERO, max_wait: Fp::from_int(-1), fragments: vec![Fragment { pre_delay: Fp::ZERO, actions: vec![member(&t, &k, Some("g"), None, 1), late] }, Fragment { pre_delay: Fp::ZERO, actions: vec![after] }] },
    ];
    let run = |remove_loser: bool| {
        let mut snap = crate::c13_tests::basic();
        snap.random_group_picks = vec![pick("g", 0)];
        let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        b.level.waves = waves.clone();
        let picks = snap.random_group_picks.clone();
        let (s, _) = crate::systems::scheduler::Scheduler::new_k3(&b.level, &[], &picks, 1, true, remove_loser, false, None, None);
        b.sched = s;
        let mut out = Vec::new();
        let mut seen = b.spawned;
        while out.len() < 2 && b.frame < 400 {
            b.tick();
            if b.spawned > seen {
                out.push(b.frame);
                seen = b.spawned;
            }
        }
        out
    };
    let now = run(true);
    let k2 = run(false);
    assert_eq!(now.len(), 2);
    assert!(k2[1] >= now[1] + 55, "the loser's 2 s wait: {now:?} vs {k2:?}");
}

#[test]
fn predefined_traps_block_within_their_prefab_radius() {
    // Trap.get_blockRadiusSquare = _blockRadiusSquare (+0x57c).
    assert_eq!(crate::systems::movement::trap_block_radius_square("trap_097_hstone"), Some(0.2));
    assert_eq!(crate::systems::movement::trap_block_radius_square("char_no_such"), None);
}

#[test]
fn respawn_timer_and_redeploy_cost_steps() {
    use crate::systems::deploy::respawn_ticks;
    // remaining -= FP dt (143165440 / 2^32, a little under 1/30) until <= 0
    assert_eq!(respawn_ticks(0), 0);
    assert_eq!(respawn_ticks(1), 31);
    assert_eq!(respawn_ticks(70), 2101);
    let Some(mut b) = basic() else { return };
    b.ops[0].cost = 10;
    let costs: Vec<i64> = (0..4)
        .map(|n| {
            b.cards[0].mult_cnt = n;
            b.card_cost(0)
        })
        .collect();
    assert_eq!(costs, vec![10, 15, 20, 20]);
}

fn retreat_snapshot(redeploy_at: Option<u32>) -> crate::snapshot::Snapshot {
    let mut s = crate::c13_tests::basic();
    let first = s.deploy_script[0].clone();
    s.deploy_script.truncate(1);
    if let Some(t) = redeploy_at {
        s.deploy_script.push(crate::snapshot::DeployOrder { tick: t, ..first.clone() });
    }
    s.retreat_script = vec![crate::snapshot::RetreatOrder { tick: 40, char_id: first.char_id.clone() }];
    s
}

#[test]
fn a_retreat_refunds_half_the_paid_cost_and_recycles_the_card() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &retreat_snapshot(None), NullSink, false, BattleOpts::default()).unwrap();
    while b.frame < 39 {
        b.tick();
    }
    let uid = b.cards[0].on_field.expect("deployed");
    let (paid, pre, deployed) = (b.cards[0].paid, b.cost, b.deployed);
    b.tick();
    assert!(!b.world.alive[uid as usize]);
    // Character.Withdraw: min((int)(0.5 x paid), (int)(1.0 x data cost))
    let natural = if b.cost > pre + paid / 2 { 1 } else { 0 };
    assert_eq!(b.cost - natural, (pre + paid / 2).min(b.level.options.max_cost));
    assert_eq!(b.deployed, deployed - 1);
    assert_eq!((b.cards[0].on_field, b.cards[0].mult_cnt), (None, 1));
    assert_eq!(b.cards[0].ready_frame, 40 + crate::systems::deploy::respawn_ticks(b.ops[0].respawn_time));
    assert!(!b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::PlayerRetreat));
}

#[test]
fn a_redeploy_waits_for_the_card_and_pays_the_next_step() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &retreat_snapshot(Some(41)), NullSink, false, BattleOpts::default()).unwrap();
    let ready = loop {
        b.tick();
        if b.frame == 40 {
            break b.cards[0].ready_frame;
        }
    };
    let step = b.card_cost(0);
    assert!(step > b.ops[0].cost);
    b.cost = 99;
    b.level.options.max_cost = 99;
    while b.frame < ready - 1 {
        b.tick();
        assert!(b.cards[0].on_field.is_none(), "deployed at {} before the card is back at {ready}", b.frame);
    }
    b.tick();
    assert!(b.cards[0].on_field.is_some(), "redeployed at {ready}");
    assert_eq!(b.cards[0].paid, step);
    // Redeployment is the ordinary default path; there is no legacy toggle.
    let s = retreat_snapshot(Some(41));
    let again = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    assert_eq!(again.deploy_queue.len(), s.deploy_script.len());
    assert!(!again.refused.iter().any(|(m, _)| *m == crate::backend::Mech::OperatorRespawn));
}

#[test]
fn a_born_delay_spawns_earlier_and_holds_the_enemy() {
    // Scheduler._DealAction: time - delayToBorn; BornState counts it down.
    let Some(d) = data() else { return };
    let run = |delayed: bool| {
        let mut b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        let t = tmpl(&b);
        if delayed {b.level.enemies[t.enemy.unwrap()].prefab = "enemy_10002_trtrsl".into();} // _delayToBorn 1.0; ordinary fixture has zero.
        let mut a = member(&t, &t.key, None, None, 0);
        a.pre_delay = Fp::from_int(2);
        b.level.waves = one_fragment(vec![a]);
        b.sched = crate::systems::scheduler::Scheduler::new(&b.level, &[], &mut crate::rng::LegacyRandom::new(1));
        while b.spawned == 0 && b.frame < 300 {
            b.tick();
        }
        let spawn = b.frame;
        let uid = b.live_enemies[0];
        let mut born_until = spawn;
        while b.frame < spawn + 90 {
            b.tick();
            if b.enemy_born.iter().any(|&(u, _)| u == uid) {
                born_until = b.frame;
            }
        }
        (spawn, born_until, b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::EnemyBornDelay))
    };
    let (s, m, refused) = run(true);
    let (s_zero, m_zero, refused_zero) = run(false);
    assert!(!refused && !refused_zero);
    // spawned at 2 s - 1 s; BORN through the 29th tick after it (1 s of FP
    // dt, the FSM skipped), none switched back
    assert_eq!((s, m - s), (31, 29));
    assert_eq!((s_zero,m_zero-s_zero),(61,0),"a real zero-delay asset has no early birth or BORN wait");
}

#[test]
fn only_on_tile_start_means_no_delay_on_a_start_tile() {
    // Enemy.get_delayToBorn: `_onlyDelayToBornOnTileStart` ->
    // 0 on tile_start / tile_flystart, `_delayToBorn` elsewhere.
    let Some(mut b) = basic() else { return };
    let t = tmpl(&b);
    let e = t.enemy.unwrap();
    b.level.enemies[e].prefab = "enemy_10103_mjcppp".into(); // (1.0, only on tile start)
    let start = b.level.routes[t.route].as_ref().unwrap().start;
    let key = b.level.tile(start).unwrap().key.clone();
    let d = b.born_delay_of(&t);
    if key == "tile_start" || key == "tile_flystart" {
        assert_eq!(d, 0.0);
    } else {
        assert_eq!(d, 1.0);
    }
    b.level.enemies[e].prefab = "enemy_10002_trtrsl".into();
    assert_eq!(b.born_delay_of(&t), 1.0);
}

/// Review round 1 (F4): a redeploy order whose card is not READY waits in
/// place; a later due order of another card is not held behind it (only
/// cost / the unit limit keep the queue FIFO).
#[test]
fn a_waiting_redeploy_does_not_hold_later_orders() {
    let Some(d) = data() else { return };
    let mut s = retreat_snapshot(Some(41));
    let second = crate::c13_tests::basic().deploy_script[1].clone();
    s.deploy_script.push(crate::snapshot::DeployOrder { tick: 42, ..second.clone() });
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    while b.frame < 41 {
        b.tick();
    }
    b.cost = 99;
    b.level.options.max_cost = 99;
    let ready = b.cards[0].ready_frame;
    assert!(ready > 44);
    while b.frame < 44 {
        b.tick();
    }
    let ti = (0..b.n_squad).find(|&i| b.ops[i].char_id == second.char_id).unwrap();
    assert!(b.cards[0].on_field.is_none(), "the redeploy waits for its card");
    assert!(b.cards[ti].on_field.is_some(), "{} deployed behind the waiting redeploy", second.char_id);
    assert_eq!(b.deploy_queue.len(), 1);
    while b.frame <= ready {
        b.tick();
    }
    assert!(b.cards[0].on_field.is_some(), "redeployed once READY");
}

#[test]
fn legacy_qsort_reproduces_the_device_s2_3_spawn_sides() {
    // level_sub_02-03 wave 0 fragment 1 as `_DealAction` queues it:
    // (actionType, preDelay, count, interval, side). Two PREVIEW_CURSOR
    // actions (count forced to 2, interval 0.3), then nine left SPAWN
    // actions and their nine right twins at the same times. Device:
    // Android rule-spec S2-3-a and S2-3-b (identical, seed-independent).
    let left: [(f32, i64, f32); 9] = [(14.0, 8, 12.3), (27.0, 7, 12.3), (40.0, 6, 12.3), (41.0, 6, 12.3), (63.0, 4, 12.3), (80.0, 1, 12.3), (96.0, 1, 21.0), (117.0, 1, 21.0), (127.5, 2, 2.5)];
    let mut acts: Vec<(u8, f32, i64, f32, char)> = vec![(1, 2.0, 1, 1.0, '-'), (1, 2.0, 4, 7.0, '-')];
    acts.extend(left.iter().map(|&(p, c, i)| (0, p, c, i, 'L')));
    acts.extend(left.iter().map(|&(p, c, i)| (0, p, c, i, 'R')));
    let mut items: Vec<(f32, char)> = Vec::new();
    for &(ty, pre, count, interval, side) in &acts {
        let t = 0.0_f32 + pre;
        let (n, iv) = if ty == 1 { (2, 0.3_f32) } else { (count, interval) };
        for k in 0..n {
            items.push((t + iv * k as f32, side));
        }
    }
    assert_eq!(items.len(), 76);
    let cmp = |a: &(f32, char), b: &(f32, char)| if a.0 < b.0 { -1 } else if a.0 > b.0 { 1 } else { 0 };
    let sides = |v: &[(f32, char)]| v.iter().map(|x| x.1).filter(|&c| c != '-').collect::<String>();
    let device = "RLRLLRLRLRLRLRRLLRRLLRLRRLRLLRLRRLLRRLLRRLRLLRRLRLRLLRLRLRRLRLLRRLRLRLRL";
    let mut a = items.clone();
    legacy_qsort(&mut a, &cmp);
    assert!(a.windows(2).all(|w| w[0].0 <= w[1].0));
    assert_eq!(sides(&a), device);
    // the.NET DepthLimitedQuickSort (median-of-three) does not
    let mut b = items;
    depth_limited_quicksort(&mut b, &cmp);
    assert_ne!(sides(&b), device);
}
