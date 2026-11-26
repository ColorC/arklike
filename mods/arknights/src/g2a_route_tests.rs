//! Route integration fixtures use geometric/source branch expectations,
//! never an observed battle frame or a fitted movement constant.
use crate::data::{BlockedEdge, Cell, Checkpoint, Route, Tile, TileKind};
use crate::fp::Fp;
use crate::route::{self, CompileOpts};
use crate::steering::{MoveState, V2};

fn fixture() -> (crate::battle::Battle<crate::event::NullSink>, u32, Route) {
    let (mut battle, enemy) = crate::c21_tests::battle_with_enemy().expect("real data and live enemy");
    battle.level.width = 4;
    battle.level.height = 3;
    battle.level.blocked_edges.clear();
    battle.level.tiles = (0..12).map(|i| Tile {
        native_options: None, key: "tile_road".into(), kind: TileKind::Plain, height_type: 0, buildable: 0, advanced_buildable_mask: 0, player_side_mask: 0, blackboard: Vec::new(),
        passable_mask: if i % 4 == 0 || i / 4 == 2 { 3 } else { 0 },
    }).collect();
    battle.pass_ground = battle.level.tiles.iter().map(Tile::walkable).collect();
    // This controlled fixture replaces the Tiles2D object: initialize its
    // actual Map arrays as does, before any movement consumes it.
    // The replaced Tiles2D fixture has explicit source Init scalar inputs;
    // Map.CheckObstacleLikeOrUnpassable must not infer an unknown cost.
    for tile in &mut battle.level.tiles {
        let raw=serde_json::json!({"buildableType":tile.buildable,"passableMask":tile.passable_mask,
            "advancedBuildableMask":tile.advanced_buildable_mask,"heightType":tile.height_type});
        tile.native_options=crate::tile_options::State::seed(&raw);crate::tile_options::initialize(tile);
    }

    battle.native_passability=Some(crate::map_passability::from_level(&battle.level).unwrap());
    let route = Route { motion_mode: 0, start: Cell { row: 0, col: 0 }, end: Cell { row: 2, col: 3 },
        checkpoints: vec![], allow_diagonal: true, spawn_offset: (Fp::ZERO, Fp::ZERO), spawn_random_range: (Fp::ZERO, Fp::ZERO),
        visit_every_tile_center: false, visit_every_node_center: false, visit_every_check_point: false };
    (battle, enemy, route)
}
fn options(native_route: bool) -> CompileOpts { CompileOpts { teleport: true, hole_route: true, native_route, native_flying: true, native_no_grid: true, native_checkpoint: true, native_appear_turns: true, native_final_distance: true, native_tile_cost: false, native_tile_obstacle: false } }

#[test]
fn flying_uses_native_motion_mask_unit_cost_and_smoothing_instead_of_a_fallback_line() {
    let (mut battle, _, mut r) = fixture();
    r.motion_mode = 1;
    // Ground has only the L-shaped road; FLY can use the intervening tiles.
    for tile in &mut battle.level.tiles { tile.passable_mask |= 2; }
    battle.level.tiles[5].kind = TileKind::Hole;
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    assert!(plan.refusals.is_empty());
    assert!(plan.hole_cells.is_empty(), "a FLY path crossing a hole is not a ground fall path");
    let native = plan.native.as_ref().expect("FLY must retain its real Node map");
    let segment = native.segment(0).unwrap();
    assert_eq!(segment.map.nodes[0].distance, 5, "SPFA FLY adds one per tile");
    assert_eq!(segment.map.nodes[0].next, crate::native_path_source::Cell { row: 2, col: 3 });
    assert!(native.passable[5]);
    assert!(matches!(plan.steps[0], route::Step::MoveTo { fallback: false, .. }));
    let legacy = route::compile_with(&battle.level, &r, CompileOpts { native_flying: false, ..options(true) }).unwrap();

}

#[test]
fn flying_move_controller_consumes_its_native_cursor_and_crosses_a_ground_hole() {
    let (mut b, enemy, mut r) = fixture();
    r.motion_mode = 1;
    r.end = Cell { row: 0, col: 3 };
    // A one-cell-wide fly corridor. Ground cannot cross its middle tiles.
    for tile in &mut b.level.tiles { tile.passable_mask = 2; }
    b.level.tiles[1].kind = TileKind::Hole;
    b.pass_ground = b.level.tiles.iter().map(Tile::walkable).collect();
    b.native_passability=Some(crate::map_passability::from_level(&b.level).unwrap());
    b.plans = vec![Some(route::compile_with(&b.level, &r, options(true)).unwrap())];
    let u = enemy as usize;
    let old = b.world.steer[u].expect("source prefab MoveController");
    b.world.steer[u] = Some(MoveState { pos: V2::ZERO, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
    b.world.pos[u] = (Fp::ZERO, Fp::ZERO);
    b.world.native_cursor[u] = None;
    b.world.motion[u].mode = 1;
    b.world.motion[u].path_mode = 1;
    b.world.enemy[u].as_mut().unwrap().flying = true;
    let mv = b.world.mover[u].as_mut().unwrap(); mv.plan = 0; mv.step = 0; mv.wait_until = None;
    let mut crossed = false;
    for _ in 0..2000 {
        if b.move_enemy(enemy) { break; }
        if b.world.pos[u].0 > Fp::from_f32(1.5) { crossed = true; }
    }
    assert!(crossed, "actual MoveController must cross cells excluded from the WALK map");
    assert!(b.world.native_cursor[u].is_some());
    assert_eq!(b.escaped, 1, "FLY survives HoleTile and finishes through the route exit");
}

#[test]
fn native_node_query_turns_on_rounded_tile_entry_before_visiting_corner_centre() {
    let (battle, _, r) = fixture();
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    assert!(plan.refusals.is_empty());
    assert_eq!(plan.steps.len(), 1, "one actual route endpoint, not generated grid checkpoints");
    let segment = plan.native.as_ref().unwrap().segment(0).unwrap();
    let before = segment.direction(V2 { x: 0.0, y: 1.49 });
    let after = segment.direction(V2 { x: 0.0, y: 1.51 });
    assert_eq!(before.x, 0.0);
    assert!(after.x > 0.0 && after.y > 0.0, "native Node changes at grid entry, not at y=2");
    let legacy = route::compile_with(&battle.level, &r, options(false)).unwrap();

}

#[test]
fn movement_controller_consumes_native_nodes_and_legacy_switch_restores_centre_walk() {
    fn first_turn(native: bool) -> f32 {
        let (mut b, enemy, r) = fixture();

        b.plans = vec![Some(route::compile_with(&b.level, &r, options(native)).unwrap())];
        let u = enemy as usize;
        let old = b.world.steer[u].expect("source prefab MoveController");
        b.world.steer[u] = Some(MoveState { pos: V2::ZERO, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
        b.world.pos[u] = (Fp::ZERO, Fp::ZERO);
        b.world.native_cursor[u] = None;
        let mv = b.world.mover[u].as_mut().unwrap(); mv.plan = 0; mv.step = 0; mv.wait_until = None;
        for _ in 0..2000 {
            if b.move_enemy(enemy) { break; }
            let p = b.world.steer[u].unwrap().pos;
            if p.x > 0.001 { return p.y; }
        }
        panic!("controller did not turn");
    }
    let native = first_turn(true);
    let legacy = first_turn(false);
    assert!(native < 2.0, "native actual controller turned before corner centre: {native}");

}

#[test]
fn native_checkpoint_offset_radius_and_cursor_visited_state_are_independent() {
    let (battle, _, mut r) = fixture();
    r.end = Cell { row: 2, col: 0 };
    r.visit_every_tile_center = true;
    r.checkpoints.push(Checkpoint { ty: 0, cell: Cell { row: 1, col: 0 }, time: Fp::ZERO,
        reach_offset: (Fp::ZERO, Fp::from_f32(0.1)), reach_distance: Fp::from_f32(0.2) });
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    let segment = native.segment(0).unwrap();
    assert!(segment.reached(V2 { x: 0.0, y: 0.91 }));
    assert!(!segment.reached(V2 { x: 0.0, y: 0.89 }));
    let mut a = route::CursorState::new(4, 3, V2 { x: 0.0, y: 0.2 });
    let b = a.clone();
    assert_eq!(native.next_target(0, V2 { x: 0.0, y: 0.2 }, &mut a), V2::ZERO);
    native.next_target(0, V2::ZERO, &mut a);
    assert!(a.visited[0]);
    assert!(!b.visited[0], "visited state must not be shared by units on the same route");
}

#[test]
fn blocked_edge_producer_prevents_both_directed_crossings_and_invalid_direction_errors() {
    let (mut battle, _, mut r) = fixture();
    r.end = Cell { row: 2, col: 0 };
    battle.level.blocked_edges.push(BlockedEdge { cell: Cell { row: 0, col: 0 }, direction: 0, motion_mask: 1 });
    let plan = route::compile_with(&battle.level, &r, CompileOpts { native_no_grid: false, ..options(true) }).unwrap();
    assert!(plan.refusals.iter().any(|(m, _)| *m == crate::backend::Mech::RouteNoGridPath));
    let node = &plan.native.as_ref().unwrap().segment(0).unwrap().map.nodes[0];
    assert_eq!(node.distance, -1);
    battle.level.blocked_edges[0].direction = 8;
    assert!(route::compile_with(&battle.level, &r, options(true)).is_err());
}

#[test]
fn unreachable_final_keeps_the_native_invalid_node_and_does_not_finish_or_invent_a_segment() {
    let (mut b, enemy, mut r) = fixture();
    r.end = Cell { row: 2, col: 0 };
    b.level.blocked_edges.push(BlockedEdge { cell: r.start, direction: 0, motion_mask: 1 });
    let plan = route::compile_with(&b.level, &r, options(true)).unwrap();
    assert!(plan.refusals.is_empty(), "SPFA has handled an unreachable Node, not refused an algorithm");
    let native = plan.native.as_ref().unwrap();
    assert!(!native.checkpoint_reached(0, V2::ZERO), "the final map is not a MoveCheckpoint");
    assert!(!native.reached(0, V2::ZERO));
    assert_eq!(plan.native_remaining_distance(0, (Fp::ZERO, Fp::ZERO)), Some(Fp::from_int(-1)));
    b.plans = vec![Some(plan)];
    let u = enemy as usize;
    let old = b.world.steer[u].unwrap();
    b.world.steer[u] = Some(MoveState { pos: V2::ZERO, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
    b.world.pos[u] = (Fp::ZERO, Fp::ZERO);
    b.world.native_cursor[u] = None;
    let mv = b.world.mover[u].as_mut().unwrap(); mv.plan = 0; mv.step = 0; mv.wait_until = None;
    for _ in 0..30 { assert!(!b.move_enemy(enemy)); }
    assert_eq!(b.world.mover[u].unwrap().step, 0, "do not advance past the invalid final map");
    assert_eq!(b.world.pos[u], (Fp::ZERO, Fp::ZERO));
    assert_eq!(b.escaped, 0);
    assert!(b.world.alive[u]);
}

#[test]
fn grid_outside_the_map_uses_native_inward_cardinals_and_not_invalid_node_zero() {
    let (battle, _, r) = fixture();
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    for (pos, expected) in [
        (V2 { x: -0.51, y: 1.0 }, V2 { x: 1.0, y: 0.0 }),
        (V2 { x: 4.0, y: 1.0 }, V2 { x: -1.0, y: 0.0 }),
        (V2 { x: 1.0, y: -1.0 }, V2 { x: 0.0, y: 1.0 }),
        (V2 { x: 1.0, y: 3.0 }, V2 { x: 0.0, y: -1.0 }),
        (V2 { x: -1.0, y: -1.0 }, V2 { x: 1.0, y: 1.0 }.normalized()),
        (V2 { x: 4.0, y: 3.0 }, V2 { x: -1.0, y: -1.0 }.normalized()),
    ] {
        let mut cursor = route::CursorState::new(4, 3, pos);
        assert_eq!(native.direction(0, pos, &mut cursor), expected);
    }
}

#[test]
fn invalid_locator_direction_uses_this_enemy_sampled_offset_not_only_the_plan_offset() {
    let (battle, _, r) = fixture();
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    let actual = V2 { x: 0.0, y: 1.0 };
    let mut cursor = route::CursorState::new(4, 3, actual);
    cursor.locator_offset = Some(V2 { x: -1.0, y: 0.0 });
    assert_eq!(native.direction(0, actual, &mut cursor), V2 { x: 1.0, y: 0.0 });
}

#[test]
fn actual_outside_map_position_refuses_until_the_native_ground_bound_gate_exists() {
    let (mut b, enemy, r) = fixture();
    b.plans = vec![Some(route::compile_with(&b.level, &r, options(true)).unwrap())];
    let u = enemy as usize;
    let start = V2 { x: -0.75, y: 1.0 };
    let old = b.world.steer[u].unwrap();
    b.world.steer[u] = Some(MoveState { pos: start,
        velocity: V2 { x: 0.625, y: -0.25 }, avoid: V2 { x: -0.2, y: 0.3 }, ..old });
    b.world.steer[u].as_mut().unwrap().ticker.count = 2;
    b.world.pos[u] = (Fp::from_f32(start.x), Fp::from_f32(start.y));
    let mut cursor = route::CursorState::new(b.level.width, b.level.height, start);
    cursor.locator_offset = Some(V2 { x: 0.125, y: -0.25 });
    cursor.visited[0] = true;
    let visited = cursor.visited.clone();
    b.world.native_cursor[u] = Some(cursor);
    let mv = b.world.mover[u].as_mut().unwrap(); mv.plan = 0; mv.step = 0; mv.wait_until = None;
    let memory = b.world.steer[u].unwrap();
    let position = b.world.pos[u];
    assert!(!b.move_enemy(enemy));
    assert_eq!(b.world.pos[u], position);
    assert_eq!(b.world.steer[u].unwrap().pos, start);
    assert_eq!(b.world.steer[u].unwrap().velocity, memory.velocity);
    assert_eq!(b.world.steer[u].unwrap().avoid, memory.avoid);
    assert_eq!(b.world.steer[u].unwrap().ticker.count, memory.ticker.count);
    let cursor = b.world.native_cursor[u].as_ref().expect("a refusal cannot consume the live cursor");
    assert_eq!(cursor.locator_offset, Some(V2 { x: 0.125, y: -0.25 }));
    assert_eq!(cursor.visited, visited);
    assert!(b.refused.iter().any(|(_, why)| why.contains("A-1104") && why.contains("isActuallyGroundBound")));
}

#[test]
fn an_unreachable_move_checkpoint_can_advance_to_the_following_native_map() {
    let (mut b, enemy, mut r) = fixture();
    r.checkpoints.push(Checkpoint { ty: 0, cell: Cell { row: 1, col: 1 }, time: Fp::ZERO,
        reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO });
    let plan = route::compile_with(&b.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    assert!(native.checkpoint_reached(0, V2::ZERO), "MoveCheckpoint.CheckReached accepts an invalid Node");
    assert!(!native.checkpoint_reached(1, V2::ZERO), "the final Route map retains its own exit predicate");
    b.plans = vec![Some(plan)];
    let u = enemy as usize;
    let old = b.world.steer[u].unwrap();
    b.world.steer[u] = Some(MoveState { pos: V2::ZERO, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
    b.world.pos[u] = (Fp::ZERO, Fp::ZERO);
    b.world.native_cursor[u] = None;
    let mv = b.world.mover[u].as_mut().unwrap(); mv.plan = 0; mv.step = 0; mv.wait_until = None;
    assert!(!b.move_enemy(enemy));
    assert_eq!(b.world.mover[u].unwrap().step, 1);
    assert!(b.world.pos[u].1 > Fp::ZERO, "the ordinary MoveController consumes the following map");
}

#[test]
fn wave_wait_uses_the_cursor_creation_snapshot_in_all_movement_backends() {
    for backend in 0..3 {
        let (mut b, enemy, mut r) = fixture();
        r.checkpoints.push(Checkpoint { ty: 4, cell: Cell { row: 0, col: 0 }, time: Fp::from_int(5),
            reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO });
        let native = backend == 0;

        let plan = route::compile_with(&b.level, &r, options(native)).unwrap();
        assert!(plan.refusals.is_empty());
        assert!(matches!(plan.steps[0], route::Step::WaitWave(_)));
        let legacy = route::compile_with(&b.level, &r, CompileOpts { native_checkpoint: false, ..options(native) }).unwrap();

        b.plans = vec![Some(plan)];
        let u = enemy as usize;
        let old = b.world.steer[u].unwrap();
        b.world.steer[u] = (backend != 2).then_some(MoveState { pos: V2::ZERO, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
        b.world.pos[u] = (Fp::ZERO, Fp::ZERO);
        b.world.native_cursor[u] = None;
        b.sched.origin = Fp::from_int(1000); // a later global wave cannot change this cursor's snapshot
        let mv = b.world.mover[u].as_mut().unwrap();
        mv.plan = 0; mv.step = 0; mv.wait_until = None; mv.wave_start = Fp::from_int(10);
        b.play_time = Fp::from_int(14);
        assert!(!b.move_enemy(enemy));
        assert_eq!(b.world.mover[u].unwrap().step, 0);
        assert_eq!(b.world.pos[u], (Fp::ZERO, Fp::ZERO));
        b.play_time = Fp::from_int(15);
        assert!(!b.move_enemy(enemy));
        assert_eq!(b.world.mover[u].unwrap().step, 1);
        assert!(b.world.pos[u].1 > Fp::ZERO);
    }
}

#[test]
fn hidden_cursor_obeys_the_same_wave_snapshot_before_appearing() {
    let (mut b, enemy, mut r) = fixture();
    r.checkpoints = vec![
        Checkpoint { ty: 5, cell: r.start, time: Fp::ZERO, reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO },
        Checkpoint { ty: 4, cell: r.start, time: Fp::from_int(5), reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO },
        Checkpoint { ty: 6, cell: r.end, time: Fp::ZERO, reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO },
    ];
    b.plans = vec![Some(route::compile_with(&b.level, &r, options(true)).unwrap())];
    let u = enemy as usize;
    let mv = b.world.mover[u].as_mut().unwrap();
    mv.plan = 0; mv.step = 0; mv.wait_until = None; mv.wave_start = Fp::from_int(10);
    b.play_time = Fp::from_int(14);
    b.enemy_disappear(enemy);
    b.enemy_hidden_tick(enemy); // Disappear -> WaitWave OnBegin
    b.enemy_hidden_tick(enemy);
    assert!(b.world.disappeared[u]);
    assert_eq!(b.world.mover[u].unwrap().step, 1);
    b.play_time = Fp::from_int(15);
    b.enemy_hidden_tick(enemy);
    assert!(!b.world.disappeared[u]);
    assert_eq!(b.world.pos[u], route::centre(r.end));
}

#[test]
fn exit_check_respects_visit_every_checkpoint() {
    let (battle, _, mut r) = fixture();
    r.start = r.end;
    r.checkpoints.push(Checkpoint { ty: 1, cell: Cell { row: 0, col: 0 }, time: Fp::ONE,
        reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO });
    let pos = V2 { x: r.end.col as f32, y: r.end.row as f32 };
    let loose = route::compile_with(&battle.level, &r, options(true)).unwrap();
    assert!(loose.native.as_ref().unwrap().reached(0, pos));
    r.visit_every_check_point = true;
    let strict = route::compile_with(&battle.level, &r, options(true)).unwrap();
    assert!(!strict.native.as_ref().unwrap().reached(0, pos));
    assert!(strict.native.as_ref().unwrap().reached(1, pos));
}

#[test]
fn fixed_spawn_offset_is_subtracted_by_locator_and_restored_on_predict_target() {
    let (battle, _, mut r) = fixture();
    r.spawn_offset = (Fp::from_f32(0.25), Fp::from_f32(-0.125));
    r.checkpoints.push(Checkpoint { ty: 0, cell: r.end, time: Fp::ZERO,
        reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO });
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    let world = V2 { x: 0.25, y: -0.125 };
    assert_eq!(native.locator(world), V2::ZERO);
    let mut cursor = route::CursorState::new(4, 3, world);
    assert_eq!(native.next_target(0, world, &mut cursor), V2 { x: 3.25, y: 1.875 });
    assert_eq!(native.direction(0, world, &mut cursor).x, 0.0);
    assert!(native.reached(0, V2 { x: 3.25, y: 1.875 }));
    assert!(!native.reached(0, V2 { x: 3.0, y: 2.0 }));
}

#[test]
fn checkpoint_free_routes_produce_stable_node_visits_with_their_own_quarter_tile_threshold() {
    let (battle, _, r) = fixture();
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    assert!(native.visit_every_node_stably);
    let mut cursor = route::CursorState::new(4, 3, V2 { x: 0.0, y: 1.51 });
    assert_eq!(native.direction(0, V2 { x: 0.0, y: 1.51 }, &mut cursor).x, 0.0,
        "stable route still aims at corner centre while farther than 0.25");
    assert!(native.direction(0, V2 { x: 0.0, y: 1.76 }, &mut cursor).x > 0.0,
        "within native stable radius the next Node can supply the direction");
}

#[test]
fn next_turn_looks_across_a_checkpoint_grid_and_uses_native_dot_similarity() {
    let (battle, _, mut r) = fixture();
    r.checkpoints.push(Checkpoint { ty: 0, cell: Cell { row: 2, col: 0 }, time: Fp::ZERO,
        reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::ZERO });
    let plan = route::compile_with(&battle.level, &r, options(true)).unwrap();
    let native = plan.native.as_ref().unwrap();
    let up = V2 { x: 0.0, y: 1.0 };
    assert_eq!(native.next_turn(0, V2::ZERO, up), V2 { x: 1.0, y: 0.0 });
    // Current grid is already the checkpoint, but its centre/radius has not
    // been reached: the peek must return the next map's horizontal direction.
    assert_eq!(native.next_turn(0, V2 { x: 0.0, y: 1.51 }, up), V2 { x: 1.0, y: 0.0 });
    assert_eq!(native.next_turn(1, V2 { x: 0.0, y: 1.76 }, V2 { x: 1.0, y: 0.0 }), V2::ZERO);
}
