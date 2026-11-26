//! Native input fixtures for the real phase_units Controller tail.
//! These tests do not claim ConveyorEnemyTileListener registration is built.
use crate::battle::{Battle};
use crate::buff::{BuffSpec, SourceKind};
use crate::controller_tick::{TileListener, UnitConveyorFlags};
use crate::controller_tick::source::ConveyorSourceState;
use crate::data::Cell;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::steering::V2;

fn input() -> (Battle<NullSink>, u32, usize) {
    let (mut b, enemy) = crate::c21_tests::battle_with_enemy().expect("native fixture enemy");
    let u = enemy as usize;
    let cell = (0..b.level.tiles.len()).find(|&i| {
        let col = i as i32 % b.level.width;
        col > 0 && col + 1 < b.level.width && b.pass_ground[i] && b.pass_ground[i + 1]
            && b.level.tiles[i].key == "tile_road" && b.level.tiles[i + 1].key == "tile_road"
    }).expect("two adjacent native passable cells");
    let row = cell as i32 / b.level.width;
    let col = cell as i32 % b.level.width;
    b.world.pos[u] = (Fp::from_int(col as i64), Fp::from_int(row as i64));
    b.world.motion[u].current_tile = Some(Cell { row, col });
    let state = b.world.steer[u].as_mut().expect("actual MoveController");
    state.pos = V2 { x: col as f32, y: row as f32 };
    state.velocity = V2 { x: 0.75, y: 0.25 };
    state.avoid = V2 { x: -0.2, y: 0.4 };
    state.ticker.count = 2;
    b.world.blocked_by[u] = None;
    (b, enemy, cell)
}

fn attach_native_input(b: &mut Battle<NullSink>, enemy: u32, tile: usize) {
    b.controller.tiles[tile].listeners.push(TileListener::Conveyor { id: 17, class: "ConveyorEnemyTileListener".into() });
    b.controller.sources.insert(17, ConveyorSourceState {
        has_locked_velocity: true, velocity_per_second: V2 { x: 0.3, y: 0.0 },
        applied_tiles: [tile].into_iter().collect(), target_validator: None,
    });
    b.controller.unit_flags.insert(enemy, UnitConveyorFlags { levitate: false, unbalanced: false, conveyor_immune: false });
}

#[test]
fn controller_tail_runs_during_born_and_preserves_ordinary_steering_memory() {
    let (mut b, enemy, tile) = input();
    attach_native_input(&mut b, enemy, tile);
    b.enemy_born.push((enemy, Fp::ONE));
    b.world.esm[enemy as usize].state = crate::enemy_sm::BORN;
    let before = b.world.pos[enemy as usize];
    b.tick();
    assert!(b.world.pos[enemy as usize].0 > before.0, "Controller executes after Born slot's early branch");
    let state = b.world.steer[enemy as usize].unwrap();
    assert_eq!(state.velocity, V2 { x: 0.75, y: 0.25 });
    assert_eq!(state.avoid, V2 { x: -0.2, y: 0.4 });
    assert_eq!(state.ticker.count, 2);
}

#[test]
fn independent_conveyor_is_not_gated_by_stun_or_unmovable() {
    for abnormal in [crate::buff::ABN_STUNNED, crate::buff::ABN_UNMOVABLE, crate::buff::ABN_UNMOVABLE_PRIVATE] {
        let (mut b, enemy, tile) = input();
        attach_native_input(&mut b, enemy, tile);
        let mut spec = BuffSpec::simple("controller_native_stop_fixture", SourceKind::EnemyTalent, None, vec![]);
        spec.abnormal = abnormal;
        let id = b.buffs.register(spec); b.add_buff(id, enemy, Some(enemy)).expect("stop buff");
        let before = b.world.pos[enemy as usize];
        b.tick();
        assert!(b.world.pos[enemy as usize].0 > before.0, "stop flag {abnormal} does not skip Conveyor layer");
        let state = b.world.steer[enemy as usize].unwrap();
        assert_eq!(state.velocity, V2 { x: 0.75, y: 0.25 });
        assert_eq!(state.avoid, V2 { x: -0.2, y: 0.4 });
        assert_eq!(state.ticker.count, 2);
    }
}

#[test]
fn blocker_gate_keeps_velocity_and_does_not_require_an_unreachable_source_host() {
    let (mut b, enemy, tile) = input();
    b.controller.tiles[tile].listeners.push(TileListener::Conveyor { id: 99, class: "ConveyorEnemyTileListener".into() });
    // Valid allocated identity; only the native relation getter is consumed.
    b.world.blocked_by[enemy as usize] = Some(enemy);
    let before = b.world.pos[enemy as usize];
    assert_eq!(b.enemy_controller_tick_result(enemy), Ok(false));
    assert_eq!(b.world.pos[enemy as usize], before);
    assert_eq!(b.world.steer[enemy as usize].unwrap().velocity, V2 { x: 0.75, y: 0.25 });
}

#[test]
fn attached_source_without_the_native_producer_refuses_and_does_not_move() {
    let (mut b, enemy, tile) = input();
    b.controller.tiles[tile].listeners.push(TileListener::Conveyor { id: 99, class: "ConveyorEnemyTileListener".into() });
    b.controller.unit_flags.insert(enemy, UnitConveyorFlags { levitate: false, unbalanced: false, conveyor_immune: false });
    let before = b.world.pos[enemy as usize];
    assert!(b.enemy_controller_tick_result(enemy).unwrap_err().contains("lockedVelocity/appliedTiles producer"));
    assert_eq!(b.world.pos[enemy as usize], before);
}

#[test]
fn empty_listener_tail_refreshes_root_tile_even_when_the_born_slot_does_not_move() {
    let (mut b, enemy, tile) = input();
    let u = enemy as usize;
    let old = b.world.motion[u].current_tile;
    let moved = Cell { row: tile as i32 / b.level.width, col: tile as i32 % b.level.width + 1 };
    b.world.pos[u] = (Fp::from_int(moved.col as i64), Fp::from_int(moved.row as i64));
    b.world.steer[u].as_mut().unwrap().pos = V2 { x: moved.col as f32, y: moved.row as f32 };
    b.enemy_born.push((enemy, Fp::ONE));
    b.world.esm[u].state = crate::enemy_sm::BORN;
    b.tick();
    assert_ne!(old, Some(moved));
    assert_eq!(b.world.motion[u].current_tile, Some(moved));
}

#[test]
fn controller_rollback_only_removes_the_independent_controller_tail() {
    let (mut b, enemy, tile) = input();
    attach_native_input(&mut b, enemy, tile);

    b.enemy_born.push((enemy, Fp::ONE));
    b.world.esm[enemy as usize].state = crate::enemy_sm::BORN;
    let before = b.world.pos[enemy as usize];
    b.tick();
    assert_eq!(b.world.pos[enemy as usize], before);
}
