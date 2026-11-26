//! Source-derived geometry for Enemy.Init: every enemy keeps its
//! own negative Route.GetSpawnOffset, while the native Node maps stay shared.
use crate::attributes::Attr;
use crate::battle::Battle;
use crate::data::{Cell, Checkpoint, Route, Tile, TileKind};
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::route::{self, CompileOpts, CursorState};
use crate::steering::{MoveState, V2};

const OFFSETS: [V2; 2] = [V2 { x: 0.25, y: -0.375 }, V2 { x: -0.25, y: 0.375 }];

fn world(locator: V2, offset: V2) -> V2 {
    V2 { x: locator.x + offset.x, y: locator.y + offset.y }
}
fn fixed(p: V2) -> (Fp, Fp) { (Fp::from_f32(p.x), Fp::from_f32(p.y)) }
fn close(a: V2, b: V2) {
    assert!((a.x - b.x).abs() < 0.00001 && (a.y - b.y).abs() < 0.00001, "{a:?} != {b:?}");
}
fn cursor(locator: V2, offset: V2) -> CursorState {
    let mut c = CursorState::new(7, 5, locator);
    c.locator_offset = Some(V2 { x: -offset.x, y: -offset.y });
    c
}
fn route() -> Route {
    Route {
        motion_mode: 0, start: Cell { row: 1, col: 1 }, end: Cell { row: 3, col: 5 },
        checkpoints: vec![Checkpoint { ty: 0, cell: Cell { row: 3, col: 1 }, time: Fp::ZERO,
            reach_offset: (Fp::ZERO, Fp::ZERO), reach_distance: Fp::from_f32(0.2) }],
        allow_diagonal: true, spawn_offset: (Fp::from_f32(0.0625), Fp::from_f32(0.0625)),
        spawn_random_range: (Fp::ZERO, Fp::ZERO),
        visit_every_tile_center: false, visit_every_node_center: false, visit_every_check_point: true,
    }
}
fn options() -> CompileOpts { CompileOpts { teleport: true, hole_route: true, native_route: true, native_flying: true, native_no_grid: true, native_checkpoint: true, native_appear_turns: true, native_final_distance: true, native_tile_cost: false, native_tile_obstacle: false } }
fn fixture() -> (Battle<NullSink>, [u32; 2]) {
    let (mut b, first) = crate::c21_tests::battle_with_enemy().expect("gamedata and live enemy");
    b.level.width = 7;
    b.level.height = 5;
    b.level.blocked_edges.clear();
    b.level.tiles = (0..35).map(|_| Tile {
        native_options: None, key: "tile_road".into(), kind: TileKind::Plain, height_type: 0, buildable: 0,
        advanced_buildable_mask: 0, player_side_mask: 0, passable_mask: 3, blackboard: Vec::new(),
    }).collect();
    b.pass_ground = vec![true; 35];
    // Install the replaced fixture Map, rather than retain the old arrays.
    // The replaced Tiles2D fixture has explicit source Init scalar inputs;
    // Map.CheckObstacleLikeOrUnpassable must not infer an unknown cost.
    for tile in &mut b.level.tiles {
        let raw=serde_json::json!({"buildableType":tile.buildable,"passableMask":tile.passable_mask,
            "advancedBuildableMask":tile.advanced_buildable_mask,"heightType":tile.height_type});
        tile.native_options=crate::tile_options::State::seed(&raw);crate::tile_options::initialize(tile);
    }

    b.native_passability=Some(crate::map_passability::from_level(&b.level).unwrap());
    b.op_at_cell = vec![None; 35];
    b.level.options.steering_enabled = false;
    b.level.options.move_multiplier = Fp::ONE;
    b.dt = Fp::from_f32(0.0625);

    b.plans = vec![Some(route::compile_with(&b.level, &route(), options()).unwrap())];
    assert!(b.plans[0].as_ref().unwrap().refusals.is_empty());
    let u = first as usize;
    let second = b.world.spawn(Side::Enemy, b.world.class[u], b.world.pos[u], b.world.attrs[u]);
    let v = second as usize;
    b.world.enemy[v] = b.world.enemy[u];
    b.world.mover[v] = b.world.mover[u];
    b.world.steer[v] = b.world.steer[u];
    b.world.enemy[u].as_mut().unwrap().life_point_reduce = 0;
    b.world.enemy[v].as_mut().unwrap().life_point_reduce = 0;
    b.live_enemies = vec![first, second];
    // The fixture installs exactly two managed enemies on its shared plan.
    b.sched.wave_live = 2;
    for &e in &[first, second] {
        let u = e as usize;
        b.world.attrs[u].fin[Attr::MoveSpeed.idx()] = Fp::ONE;
        b.world.native_facing[u] = Default::default();
        let mv = b.world.mover[u].as_mut().unwrap();
        mv.plan = 0;
        mv.step = 0;
        mv.wait_until = None;
    }
    (b, [first, second])
}
fn place(b: &mut Battle<NullSink>, enemy: u32, locator: V2, offset: V2, step: u16) {
    let u = enemy as usize;
    let p = world(locator, offset);
    let old = b.world.steer[u].expect("source MoveController");
    b.world.steer[u] = Some(MoveState { pos: p, velocity: V2::ZERO, avoid: V2::ZERO, ..old });
    b.world.pos[u] = fixed(p);
    b.world.native_cursor[u] = Some(cursor(locator, offset));
    b.world.mover[u].as_mut().unwrap().step = step;
    b.init_motion(enemy, 0);
}

#[test]
fn shared_plan_queries_translate_each_cursor_and_keep_legacy_none_offset() {
    let (b, _) = fixture();
    let plan = b.plans[0].as_ref().unwrap();
    let native = plan.native.as_ref().unwrap();
    let p = V2 { x: 1.0, y: 1.25 };
    for offset in OFFSETS {
        let mut c = cursor(p, offset);
        let at = world(p, offset);
        assert_eq!(native.cursor_locator(at, &c), p);
        assert_eq!(native.next_target(0, at, &mut c), world(V2 { x: 1.0, y: 3.0 }, offset));
        assert_eq!(native.direction(0, at, &mut c), V2 { x: 0.0, y: 1.0 });
        assert_eq!(native.cursor_next_turn(0, at, V2 { x: 0.0, y: 1.0 }, &c), V2 { x: 1.0, y: 0.0 });
        assert_eq!(plan.native_remaining_distance_for(0, fixed(at), Some(&c)), Some(Fp::from_f32(5.75)));
        let end = world(V2 { x: 5.0, y: 3.0 }, offset);
        assert!(!native.cursor_reached(0, end, &c), "visitEveryCheckPoint still gates the exit");
        assert!(native.cursor_reached(1, end, &c));
        assert!(!native.cursor_reached(1, V2 { x: 5.0, y: 3.0 }, &c));
    }
    let mut old = CursorState::new(7, 5, p);
    assert_eq!(old.locator_offset, None);
    let at = world(p, V2 { x: 0.0625, y: 0.0625 });
    assert_eq!(native.cursor_locator(at, &old), native.locator(at));
    assert_eq!(native.next_target(0, at, &mut old), V2 { x: 1.0625, y: 3.0625 });
    assert_eq!(native.cursor_next_turn(0, at, V2 { x: 0.0, y: 1.0 }, &old), native.next_turn(0, at, V2 { x: 0.0, y: 1.0 }));
    assert_eq!(plan.native_remaining_distance_for(0, fixed(at), Some(&old)), plan.native_remaining_distance(0, fixed(at)));
    let end = V2 { x: 5.0625, y: 3.0625 };
    assert_eq!(native.cursor_reached(1, end, &old), native.reached(1, end));
}

#[test]
fn visit_flags_use_instance_locator_and_translate_the_selected_node_centre() {
    let (b, _) = fixture();
    let p = V2 { x: 1.0, y: 1.375 };
    for flag in 0..3 {
        let mut r = route();
        r.visit_every_tile_center = flag == 0;
        r.visit_every_node_center = flag == 1;
        if flag == 2 { r.checkpoints.clear(); }
        let plan = route::compile_with(&b.level, &r, options()).unwrap();
        let native = plan.native.as_ref().unwrap();
        let mut a = cursor(p, OFFSETS[0]);
        let mut other = cursor(p, OFFSETS[1]);
        for (c, offset) in [(&mut a, OFFSETS[0]), (&mut other, OFFSETS[1])] {
            let at = world(p, offset);
            assert_eq!(native.next_target(0, at, c), world(V2 { x: 1.0, y: 1.0 }, offset), "visit flag {flag}");
            assert_eq!(native.direction(0, at, c), V2 { x: 0.0, y: -1.0 }, "visit flag {flag}");
        }
        native.next_target(0, world(V2 { x: 1.0, y: 1.0 }, OFFSETS[0]), &mut a);
        if flag != 2 {
            assert!(a.visited[8]);
            assert!(!other.visited[8], "a second enemy must retain its own unvisited centre");
        }
    }
}

#[test]
fn production_movement_facing_and_combat_distance_use_two_offsets_on_one_plan() {
    let (mut b, enemies) = fixture();
    let p = V2 { x: 1.0, y: 1.25 };
    for i in 0..2 { place(&mut b, enemies[i], p, OFFSETS[i], 0); }
    assert_eq!(b.world.mover[enemies[0] as usize].unwrap().plan, b.world.mover[enemies[1] as usize].unwrap().plan);
    for i in 0..2 {
        let u = enemies[i] as usize;
        assert_eq!(b.remaining_distance(enemies[i]), Fp::from_f32(5.75));
        assert!(!b.move_enemy(enemies[i]));
        let actual = b.world.steer[u].unwrap().pos;
        assert_eq!(actual.x, p.x + OFFSETS[i].x);
        assert!(actual.y > p.y + OFFSETS[i].y);
        assert_eq!(b.world.native_facing[u].last_move_dir, (0.0, 1.0));
        assert_eq!(b.world.native_facing[u].face_to, (1.0, 0.0), "the cursor's upcoming right turn drives vertical-move facing");
    }
    let a = b.world.steer[enemies[0] as usize].unwrap().pos;
    let z = b.world.steer[enemies[1] as usize].unwrap().pos;
    close(V2 { x: a.x - OFFSETS[0].x, y: a.y - OFFSETS[0].y }, V2 { x: z.x - OFFSETS[1].x, y: z.y - OFFSETS[1].y });
    place(&mut b, enemies[1], V2 { x: 1.0, y: 1.5 }, OFFSETS[1], 0);
    assert_eq!(b.remaining_distance(enemies[1]), Fp::from_f32(5.5), "selection distance follows this enemy's progress");
    assert_eq!(b.plans.len(), 1, "one shared Node map, no per-enemy plan copies");
}

#[test]
fn production_checkpoint_radius_and_predictor_snap_use_the_instance_offset() {
    let (mut b, enemies) = fixture();
    for i in 0..2 {
        place(&mut b, enemies[i], V2 { x: 1.0, y: 2.875 }, OFFSETS[i], 0);
        assert!(!b.move_enemy(enemies[i]));
        let u = enemies[i] as usize;
        assert_eq!(b.world.mover[u].unwrap().step, 1, "checkpoint radius is tested in locator coordinates");
        assert!(b.world.native_facing[u].last_move_dir.0 > 0.99);
    }
    let a = b.world.native_facing[enemies[0] as usize].last_move_dir;
    let z = b.world.native_facing[enemies[1] as usize].last_move_dir;
    close(V2 { x: a.0, y: a.1 }, V2 { x: z.0, y: z.1 });
    for i in 0..2 {
        place(&mut b, enemies[i], V2 { x: 1.0, y: 2.96875 }, OFFSETS[i], 0);
        assert!(!b.move_enemy(enemies[i]));
        let u = enemies[i] as usize;
        assert_eq!(b.world.steer[u].unwrap().pos, world(V2 { x: 1.0, y: 3.0 }, OFFSETS[i]));
        assert_eq!(b.world.mover[u].unwrap().step, 1, "the snapped world target also passes its locator checkpoint test");
    }
}

#[test]
fn production_exit_is_translated_per_enemy_instead_of_shared_plan_or_other_enemy() {
    let (mut b, enemies) = fixture();
    let end = V2 { x: 5.0, y: 3.0 };
    place(&mut b, enemies[0], end, OFFSETS[0], 1);
    place(&mut b, enemies[1], end, OFFSETS[1], 1);
    let other_exit = world(end, OFFSETS[0]);
    let u = enemies[1] as usize;
    b.world.pos[u] = fixed(other_exit);
    b.world.steer[u].as_mut().unwrap().pos = other_exit;
    assert!(b.move_enemy(enemies[0]));
    assert!(!b.world.alive[enemies[0] as usize]);
    assert!(!b.move_enemy(enemies[1]), "the first enemy's exit is not the second enemy's exit");
    assert!(b.world.alive[u]);
    place(&mut b, enemies[1], end, OFFSETS[1], 1);
    assert!(b.move_enemy(enemies[1]));
    assert!(!b.world.alive[u]);
    assert_eq!(b.escaped, 2);
}
