//! Enemy / Entity motion setters and the actual root tile state.
use crate::battle::{ Battle};
use crate::data::{Cell, TileKind};
use crate::enemy_sm;
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::world::{Uid, World};

#[derive(Clone, Copy, Debug)]
pub struct MotionState {
    /// Entity.changeableMotionMode (+0x94), independent of the route's mode.
    pub mode: i32,
    /// Entity.pathMotionMode (+0x15c), retained for ResetMotionMode.
    pub path_mode: i32,
    /// Enemy.States.Blackboard.isHanging (+0x10), written by MoveController.
    pub is_hanging: bool,
    /// Enemy.m_currentTile (+0x358); None when outside the map.
    pub current_tile: Option<Cell>,
}

impl MotionState {
    pub fn at(pos: (Fp, Fp)) -> Self {
        Self { mode: 0, path_mode: 0, is_hanging: false, current_tile: Some(World::cell_of(pos)) }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn init_motion(&mut self, uid: Uid, mode: i32) {
        let u = uid as usize;
        let cell = World::cell_of(self.world.pos[u]);
        self.world.motion[u] = MotionState {
            mode, path_mode: mode, is_hanging: false,
            current_tile: if self.delay_update_tile_for_enemy {self.level.tile(cell).map(|_| cell)} else {None},
        };
        self.init_enemy_locate_tiles(uid);
    }

    /// : hidden -> false; MOVE and !blackboard.isHanging.
    pub(crate) fn enemy_is_moving_by_self(&self, uid: Uid) -> bool {
        let u = uid as usize;
        self.world.enemy[u].is_some() && !self.world.disappeared[u]
            && self.world.esm[u].state == enemy_sm::MOVE && !self.world.motion[u].is_hanging
    }

    /// Entity.set_changeableMotionMode, Enemy.Change/ResetMotionMode
    /// /05. The release occurs even when the setter's value is unchanged.
    pub(crate) fn change_motion_mode(&mut self, uid: Uid, mode: i32, reset: bool) -> bool {
        let u = uid as usize;
        if u >= self.world.len() {
            return false;
        }
        let mode = if reset { self.world.motion[u].path_mode } else { mode };
        if !(0..=2).contains(&mode) {
            self.refuse(crate::backend::Mech::Component, format!("motion mode {mode} outside declared enum"));
            return false;
        }
        let old = self.world.motion[u].mode;
        self.world.motion[u].mode = mode;
        if let Some(ref mut enemy) = self.world.enemy[u] {
            enemy.flying = mode == 1;
        }
        if old != mode {
            // Buff.OnMotionModeChanged runs event 0x3b after the write.
            self.owner_motion_mode_changed_event(uid);
            if old==1||mode==1 {self.lifecycle_signal(uid,if mode==1{super::relic_buff_lifecycle::Signal::Takeoff}else{super::relic_buff_lifecycle::Signal::Land});}
            // 假设： M1 has a vector-backed spatial Host instead of
            // GameMode's dynamic-tree proxy lists. All selectors read the new
            // motion in this call; secondary collider tile occupancy and special
            // tile friction remain outside this root-tile Host.
            let before = self.world.attrs[u];
            self.recompute_attrs(uid, &before);
        }
        if self.world.enemy[u].is_some() {
            self.release_block(uid);
        }
        // Enemy.ReleaseBlock / Character overrides clear their own
        // BlockManager after detaching from a blocker.
        let children: Vec<_> = self.world.blocked_by.iter().enumerate()
            .filter_map(|(i, blocker)| (*blocker == Some(uid)).then_some(i as Uid)).collect();
        for child in children { self.release_block(child); }
        true
    }

    ///  ->: force bypasses the same-tile test. Assign the
    /// actual current tile before Tile.AddEnemy / OnRootTileChanged callbacks.
    pub fn update_enemy_current_tile(&mut self, uid: Uid, force: bool) -> bool {
        let u = uid as usize;
        if self.world.enemy[u].is_none() {
            return false;
        }
        let cell = World::cell_of(self.world.pos[u]);
        let next = self.level.tile(cell).map(|_| cell);
        let old = self.world.motion[u].current_tile;
        if !force && next == old { return true; }
        self.world.motion[u].current_tile = next;
        if next.is_some() {
            // HoleTile.OnEnemyEnter is invoked by AddEnemy even on a forced
            // remove/add to the same tile (the normal spawn only initializes it).
            if self.world.motion[u].mode == 0 && self.level.tile(cell).is_some_and(|t| t.kind == TileKind::Hole) {
                // [STUB ON_BEFORE_FALLDOWN] Tile.AddEnemy is the live fall producer too.
                self.route_lifecycle_before_fall(uid);
                if !self.world.alive[u] {return true;}
                if self.sm_enabled(uid) {
                    let from = self.world.esm[u].state;
                    self.world.esm[u].state = enemy_sm::FALL_DOWN;
                    let r = self.world.uref(uid);
                    self.emit(Kind::StateChange, Some(r), None, || Payload::State { from, to: enemy_sm::FALL_DOWN });
                }
                self.fell += 1;
                self.finish_unit(uid, None, "fall_down");
                return true;
            }
            self.root_tile_changed_event(uid);
            self.goal54_enter(uid,cell);
        }
        if let Err(why)=self.refresh_enemy_locate_tiles(uid){self.refuse(crate::backend::Mech::Component,why);return false;}
        true
    }
}
