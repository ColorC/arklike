use crate::battle::{ Battle, BattleOpts};
use crate::block_balancer::{calculate, extend_to_min_length};
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::steering::V2;
use crate::world::Blocker;

fn bits(v: V2) -> (u32, u32) { (v.x.to_bits(), v.y.to_bits()) }
fn length(v: V2) -> f32 { (v.x * v.x + v.y * v.y).sqrt() }

#[test]
fn block_balance_source_zero_strict_trigger_and_single_clockwise_step() {
    assert_eq!(extend_to_min_length(V2::ZERO, 0.5), V2::ZERO);
    assert_eq!(calculate(V2::ZERO, V2::ZERO, 0.5, &[V2::ZERO]), V2::ZERO);
    let target = V2 { x: 0.5, y: 0.0 };
    // Native 099e4540 is.1f*.1f and the trigger is strictly less.
    assert_eq!(calculate(V2::ZERO, target, 0.5, &[V2 { x: 0.5, y: 0.1 }]), target);
    // Middle-distance neighbors alone do not start separation.
    assert_eq!(calculate(V2::ZERO, target, 0.5, &[V2 { x: 0.5, y: 0.2 }]), target);
    let turned = calculate(V2::ZERO, target, 0.5, &[target]);
    assert!((turned.x - 0.46423835).abs() < 0.000001);
    assert!((turned.y + 0.18569534).abs() < 0.000001);
    assert!((length(turned) - 0.5).abs() < 0.000001);
    let just_inside = f32::from_bits(0.1f32.to_bits() - 1);
    assert!(calculate(V2::ZERO, target, 0.5, &[V2 { x: 0.5, y: just_inside }]).y < 0.0);
    assert_eq!(calculate(V2::ZERO, target, 0.5, &[target, V2 { x: 0.5, y: 0.5 }]), turned);
    let far_target = V2 { x: 0.6, y: 0.0 };
    assert!((length(calculate(V2::ZERO, far_target, 0.5, &[far_target])) - 0.6).abs() < 0.000001);
}

// The source accumulates vector contributions in list order. These ordinary
// finite inputs expose a one-ULP difference if the list is permuted.
const ORDER_POINTS: [V2; 3] = [
    V2 { x: 0.5, y: 0.0 },
    V2 { x: 0.45376584, y: 0.29490912 },
    V2 { x: 0.20276614, y: 0.0047318893 },
];

#[test]
fn block_balance_middle_contributions_keep_binary32_list_order() {
    let a = calculate(V2::ZERO, ORDER_POINTS[0], 0.5, &ORDER_POINTS);
    let b = calculate(V2::ZERO, ORDER_POINTS[0], 0.5,
        &[ORDER_POINTS[2], ORDER_POINTS[0], ORDER_POINTS[1]]);
    assert_eq!(bits(a), (0x3ef9ca61, 0xbde02ac0));
    assert_eq!(bits(b), (0x3ef9ca61, 0xbde02abf));
}

fn place(b: &mut Battle<NullSink>, uid: u32, p: V2) {
    let u = uid as usize;
    b.world.pos[u] = (Fp::from_f32(p.x), Fp::from_f32(p.y));
    if let Some(st) = &mut b.world.steer[u] { st.pos = p; }
}

/// Runs the block tweens (Enemy._MoveToBlockPosition ) to their end.
fn settle(b: &mut Battle<NullSink>) {
    while !b.block_tweens.is_empty() { b.tick_block_tweens(); }
}
fn position(b: &Battle<NullSink>, uid: u32) -> V2 {
    let p = b.world.pos[uid as usize];
    V2 { x: p.0.to_f64() as f32, y: p.1.to_f64() as f32 }
}

/// Real Battle deployment/spawn, then controlled copies of the same enemy
/// template. Tests invoke Character's production blocker tick and its actual
/// AddBlockee -> block_offset_to_min_dist path, without unrelated combat.
fn fixture(opts: BattleOpts) -> (Battle<NullSink>, u32, [u32; 4]) {
    let d = crate::c10e_tests::data().expect("gamedata for real block production test");
    let mut b = Battle::new_with(d, &crate::c13_tests::basic(), NullSink, false, opts).unwrap();
    let (op, first) = loop {
        b.tick();
        let op = b.live_ops.iter().copied().find(|&o|
            b.world.blocker[o as usize].is_some_and(|x| x.used == 0 && x.capacity > 0));
        let enemy = b.live_enemies.iter().copied().find(|&e| {
            let ec = b.world.enemy[e as usize].unwrap();
            b.world.blocked_by[e as usize].is_none() && !ec.flying && !ec.unblockable && b.enemy_has_combat(e)
        });
        if let (Some(op), Some(enemy)) = (op, enemy) { break (op, enemy); }
        assert!(b.frame < 8000, "deployed blocker and eligible enemy");
    };
    let u = first as usize;
    let ec = b.world.enemy[u].unwrap();
    let mut ids = [first; 4];
    for id in &mut ids[1..] {
        *id = b.world.spawn(Side::Enemy, b.world.class[u], b.world.pos[u], b.world.attrs[u]);
        b.world.enemy[*id as usize] = Some(ec);
        b.world.steer[*id as usize] = b.world.steer[u];
    }
    for &id in &ids {
        b.world.enemy[id as usize].as_mut().unwrap().block_cost = 1;
        b.world.abnormal[id as usize] = 0;
        b.world.mover[id as usize] = None;
    }
    b.live_enemies = ids.to_vec();
    b.world.blocker[op as usize] = Some(Blocker { capacity: 4, used: 0 });
    b.world.block_ticker[op as usize] = 0;
    b.world.abnormal[op as usize] = 0;
    place(&mut b, op, V2::ZERO);
    (b, op, ids)
}

#[test]
fn block_balance_real_battle_separates_three_blockees_and_crosses_grid_boundary() {
    let (mut b, op, ids) = fixture(BattleOpts {  ..Default::default() });
    b.live_enemies = ids[..3].to_vec();
    place(&mut b, op, V2 { x: 5.0, y: 1.0 });
    for &e in &ids[..3] { place(&mut b, e, V2 { x: 5.5, y: 1.0 }); }
    b.operator_block_tick(op);
    settle(&mut b);
    for &e in &ids[..3] { assert_eq!(b.world.blocked_by[e as usize], Some(op)); }
    assert_eq!(b.world.blocker[op as usize].unwrap().used, 3);
    let p: Vec<V2> = ids[..3].iter().map(|&e| position(&b, e)).collect();
    assert_eq!(p[0], V2 { x: 5.5, y: 1.0 });
    assert!(p[1].y < 1.0 && p[2].y > 1.0, "near and middle-distance source branches: {p:?}");
    for p in &p { assert!((length(V2 { x: p.x - 5.0, y: p.y - 1.0 }) - 0.5).abs() < 0.000001); }
    assert_eq!(b.native_grid(ids[0]).col, 6);
    assert_eq!(b.native_grid(ids[1]).col, 5);
    for &e in &ids[..3] {
        if let Some(st) = b.world.steer[e as usize] { assert_eq!(bits(st.pos), bits(position(&b, e))); }
    }
}

#[test]
fn block_balance_without_displacement_keeps_the_fixed_point_position() {
    let (mut b, op, ids) = fixture(BattleOpts::default());
    let enemy = ids[0];
    b.live_enemies = vec![enemy];
    place(&mut b, op, V2 { x: 4.0, y: 1.0 });
    let position = (Fp::from_ratio(47, 10), Fp::ONE);
    assert_ne!(position.0, Fp::from_f32(4.7));
    b.world.pos[enemy as usize] = position;
    b.world.steer[enemy as usize] = None;
    b.operator_block_tick(op);
    assert_eq!(b.world.blocked_by[enemy as usize], Some(op));
    assert_eq!(b.world.pos[enemy as usize], position);
}

#[test]
fn block_balance_real_battle_uses_registration_order_not_uid_or_live_list_order() {
    let (mut b, op, ids) = fixture(BattleOpts {  ..Default::default() });
    // UID order stores p0,p1,p2, while registration order is p2,p0,p1.
    for (i, &e) in ids[..3].iter().enumerate() {
        place(&mut b, e, ORDER_POINTS[i]);
        b.world.blocked_by[e as usize] = Some(op);
        b.world.block_seq[e as usize] = [2, 3, 1][i];
    }
    place(&mut b, ids[3], ORDER_POINTS[0]);
    b.world.blocker[op as usize].as_mut().unwrap().used = 3;
    b.block_counter = 3;
    b.operator_block_tick(op);
    settle(&mut b);
    assert_eq!(b.world.blocked_by[ids[3] as usize], Some(op));
    assert_eq!(bits(position(&b, ids[3])), (0x3ef9ca61, 0xbde02abf));
    assert_eq!(b.world.block_seq[ids[3] as usize], 4);
    // Release uses the existing registration relation, so removed entries
    // cannot remain separation neighbors on the next production search.
    b.release_block(ids[0]);
    assert_eq!(b.world.blocker[op as usize].unwrap().used, 3);
    assert_eq!(b.world.blocked_by[ids[0] as usize], None);
}

#[test]
fn a_blocked_enemy_moves_to_its_block_position_over_a_fifth_of_a_second() {
    // Enemy._MoveToBlockPosition: a 0.2 s BattleTweenMgr tween from
    // the map position (BattleTweenMgr.Tick, ticked in
    // BattleController.OnTick before the units). Device: P3
    // 20261117-191817 c6tb10, enemy_1000_gopro #2 blocked by char_123_fang at
    // (8, 3) in frame 986; mapPosition per frame 986..992.
    let (mut b, op, ids) = fixture(BattleOpts::default());
    let e = ids[0];
    b.live_enemies = vec![e];
    place(&mut b, op, V2 { x: 8.0, y: 3.0 });
    place(&mut b, e, V2 { x: 8.147100449, y: 2.884399891 });
    b.operator_block_tick(op);
    assert_eq!(b.world.blocked_by[e as usize], Some(op));
    let device = [(8.147100449, 2.884399891), (8.188099861, 2.852200031), (8.229100227, 2.819999933),
        (8.27009964, 2.787699938), (8.311100006, 2.755500078), (8.352100372, 2.72329998), (8.393099785, 2.691099882)];
    for (k, &(x, y)) in device.iter().enumerate() {
        if k > 0 { b.tick_block_tweens(); }
        let p = position(&b, e);
        assert!((p.x - x).abs() < 2e-4 && (p.y - y).abs() < 2e-4, "tick {k}: {p:?} vs ({x}, {y})");
    }
    settle(&mut b);
    let p = position(&b, e);
    assert!((p.x - 8.393099785).abs() < 2e-4 && (p.y - 2.691099882).abs() < 2e-4);
    // Enemy.ReleaseFromBlocker kills the tween without completing
    // it; the blocker side (Enemy.UnregisterBlocker ) leaves it on.
    for enemy_side in [true, false] {
        let (mut b, op, ids) = fixture(BattleOpts::default());
        let e = ids[0];
        b.live_enemies = vec![e];
        place(&mut b, op, V2 { x: 8.0, y: 3.0 });
        place(&mut b, e, V2 { x: 8.147100449, y: 2.884399891 });
        b.operator_block_tick(op);
        b.tick_block_tweens();
        let mid = position(&b, e);
        if enemy_side { b.release_block(e) } else { b.release_block_by_blocker(e) }
        assert_eq!(b.world.blocked_by[e as usize], None);
        b.tick_block_tweens();
        assert_eq!(position(&b, e) == mid, enemy_side);
    }
}
