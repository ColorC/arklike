//! Enemy.OnTick tail: independent MoveController, then current tile.
use crate::battle::{ Battle};
use crate::controller_tick::{self, TileListener};
use crate::event::Sink;
use crate::fp::Fp;
use crate::steering::{Grid, V2};
use crate::world::Uid;

impl<S: Sink> Battle<S> {
    /// Call from phase_units after every enemy FSM/BORN/REBORN slot. The
    /// function's own alive check also excludes Unit.OnTick deaths/exits.
    pub(crate) fn enemy_controller_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        if !self.world.alive[u]
            || self.world.enemy[u].is_none() || self.world.steer[u].is_none() {
            return;
        }
        if let Err(why) = self.enemy_controller_tick_result(uid) {
            self.refuse(crate::backend::Mech::SteeringCursor, why);
            return;
        }
        self.update_enemy_current_tile(uid, false);
    }

    /// Result boundary is retained for direct branch tests; missing original
    /// fields/validator/provider never turn into a successful no-op.
    pub(crate) fn enemy_controller_tick_result(&mut self, uid: Uid) -> Result<bool, String> {
        let u = uid as usize;
        let dt = self.dt.to_f64() as f32;
        if !dt.is_finite() { return Err("MoveController.OnTick non-finite deltaTime Host is unavailable".into()); }
        if dt <= f32::from_bits(0x3727_c5ac) { return Ok(false); }
        {}
        let Some(cell) = self.world.motion[u].current_tile else { return Ok(false); };
        if cell.row < 0 || cell.col < 0 || cell.row >= self.level.height || cell.col >= self.level.width {
            return Err("MoveController.OnTick cached rootTile is outside its actual map".into());
        }
        let tile_index = (cell.row * self.level.width + cell.col) as usize;
        let tile = self.controller.tiles.get(tile_index).ok_or("MoveController.OnTick Tile.m_listeners Host is unavailable")?;
        // Current81 Tile.ctor creates the list and Init clears it. With a
        // proven no-source list, all CanApply outcomes have the same lack of
        // side effects. This is not a default for unknown list contents.
        if tile.listeners.iter().all(|listener| matches!(listener, TileListener::Other { .. })) {
            return Ok(false);
        }
        // Enemy.get_isInCombat reads real block relations, not FSM
        // state. It may skip an unimplemented source while genuinely held.
        let in_combat = self.world.blocked_by[u].is_some()
            || self.world.blocked_by.iter().any(|blocker| *blocker == Some(uid));
        if in_combat { return Ok(false); }
        let flags = self.controller.unit_flags.get(&uid)
            .ok_or("MoveController._CanApplyConveyorMove native levitate/unbalanced/AbnormalImmune(44) Host is unavailable")?;
        if !controller_tick::flow::can_apply(true, in_combat, flags.levitate, flags.unbalanced, flags.conveyor_immune) {
            return Ok(false);
        }
        let mut velocity = V2::ZERO;
        for listener in &tile.listeners {
            match listener {
                TileListener::Other { .. } => {}
                TileListener::Unresolved { id, class } => {
                    return Err(format!("MoveController.OnTick listener {class}#{id} has unresolved IConveyorTileVelocitySource identity"));
                }
                TileListener::Conveyor { id, class } => {
                    if class != "ConveyorEnemyTileListener" {
                        return Err(format!("MoveController.OnTick native source class {class}#{id} is not installed"));
                    }
                    let source = self.controller.sources.get(id)
                        .ok_or_else(|| format!("ConveyorEnemyTileListener#{id} native lockedVelocity/appliedTiles producer is not installed (A-1501)"))?;
                    source.accumulate(Some(tile_index), uid, &mut velocity, |validator, _entity| {
                        Err(format!("ConveyorEnemyTileListener TargetValidator#{validator} native Check Host is not installed (A-1501)"))
                    })?;
                }
            }
        }
        if controller_tick::clamp::is_zero(velocity) { return Ok(false); }
        let steer = self.world.steer[u].ok_or("MoveController state is unavailable")?;
        let origin = V2 { x: self.world.pos[u].0.to_f64() as f32, y: self.world.pos[u].1.to_f64() as f32 };
        let delta = V2 { x: velocity.x * dt, y: velocity.y * dt };
        let clamped = controller_tick::clamp::clamp_delta(origin, delta, steer.half_width,
            &mut |grid| self.conveyor_can_enter(uid, grid))?;
        if controller_tick::clamp::is_zero(clamped) { return Ok(false); }
        let fresh = V2 { x: self.world.pos[u].0.to_f64() as f32, y: self.world.pos[u].1.to_f64() as f32 };
        let position = V2 { x: clamped.x + fresh.x, y: clamped.y + fresh.y };
        self.world.pos[u] = (Fp::from_f32(position.x), Fp::from_f32(position.y));
        // SetPosition updates actual position; controller memory survives.
        if let Some(state) = self.world.steer[u].as_mut() { state.pos = position; }
        Ok(true)
    }

    /// : valid && (pathMotionMode passable || TileTypesMask bit1).
    fn conveyor_can_enter(&self, uid: Uid, grid: Grid) -> Result<bool, String> {
        if grid.row < 0 || grid.col < 0 || grid.row >= self.level.height || grid.col >= self.level.width {
            return Ok(false);
        }
        let index = (grid.row * self.level.width + grid.col) as usize;
        let mode = self.world.motion[uid as usize].path_mode;
        if !(0..=1).contains(&mode) {
            return Err(format!("Conveyor native pathMotionMode {mode} has no installed native WALK/FLY passable map"));
        }
        let passable = {
            self.native_check_passable(mode,crate::data::Cell{row:grid.row,col:grid.col})?
        };
        if passable { return Ok(true); }
        let mask = self.controller.tile_type_masks.get(index).copied().flatten()
            .ok_or("Conveyor Tile.get_TileTypesMask producer is unavailable; cannot guess its bit1 from tileKey")?;
        Ok(mask & 2 != 0)
    }
}
