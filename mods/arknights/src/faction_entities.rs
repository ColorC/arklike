//! Tile membership and deferred manager entity removal.
//! Act27 OnUnitBorn 79d410, OnUnitFinish 79db10, OnUnitSwitchSide 79dcc0,
//! _DoRemoveEntities 79eec0; tile index follows the native rootTile, not pos.
use std::collections::BTreeMap;
use crate::{event::Side, faction_tiles::TileSide, world::Uid};

#[derive(Clone, Debug)]
pub struct EntityOnTile {
    pub tile: Option<usize>,
    pub side: Side,
    pub applied_side: TileSide,
    pub finished: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TileEntities {
    pub entities: BTreeMap<Uid, EntityOnTile>,
    /// Tile insertion order, matching native tile lists; never sort by UID.
    pub on_tile: BTreeMap<usize, Vec<Uid>>,
    removed: Vec<Uid>,
}

impl TileEntities {
    /// Duplicate birth is ignored as by _IsEntityValid in OnUnitBorn.
    pub fn born(&mut self, uid: Uid, tile: Option<usize>, side: Side) {
        if self.entities.contains_key(&uid) { return; }
        self.entities.insert(uid, EntityOnTile { tile, side, applied_side: TileSide::None, finished: false });
        if let Some(tile) = tile { self.on_tile.entry(tile).or_default().push(uid); }
    }
    fn leave_index(&mut self, uid: Uid, tile: Option<usize>) {
        if let Some(tile) = tile {
            if let Some(units) = self.on_tile.get_mut(&tile) {
                units.retain(|&unit|unit != uid);
                if units.is_empty() { self.on_tile.remove(&tile); }
            }
        }
    }
    pub fn root_changed(&mut self, uid: Uid, tile: Option<usize>) {
        let Some(entity) = self.entities.get(&uid) else { return; };
        if entity.finished || entity.tile == tile { return; }
        let old = entity.tile;
        self.leave_index(uid, old);
        self.entities.get_mut(&uid).unwrap().tile = tile;
        if let Some(tile) = tile { self.on_tile.entry(tile).or_default().push(uid); }
    }
    /// Side changes retain the same entity identity and invalidate cached Buff side.
    pub fn switch_side(&mut self, uid: Uid, side: Side) {
        if let Some(entity) = self.entities.get_mut(&uid) {
            if entity.finished || entity.side == side { return; }
            entity.side = side;
            entity.applied_side = TileSide::None;
        }
    }
    /// OnUnitFinish marks immediately; physical dictionary removal is deferred.
    /// A finished entity is no longer a tile target even before the next tick.
    pub fn finish(&mut self, uid: Uid) {
        let Some(entity) = self.entities.get_mut(&uid) else { return; };
        if entity.finished { return; }
        entity.finished = true;
        let tile = entity.tile;
        self.leave_index(uid, tile);
        self.removed.push(uid);
    }
    pub fn flush_finished(&mut self) {
        for uid in self.removed.drain(..) { self.entities.remove(&uid); }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn membership_tracks_birth_root_and_side_without_duplicate_entries() {
        let mut state = TileEntities::default();
        state.born(1, Some(4), Side::Enemy);
        state.born(2, Some(4), Side::Ally);
        state.born(0, Some(4), Side::Enemy);
        state.born(1, Some(9), Side::Ally);
        assert_eq!(state.on_tile[&4], vec![1,2,0]);
        assert_eq!(state.entities[&1].side, Side::Enemy);
        state.root_changed(1, Some(8));
        state.entities.get_mut(&1).unwrap().applied_side = TileSide::Enemy;
        state.switch_side(1, Side::Ally);
        assert_eq!(state.entities[&1].side, Side::Ally);
        assert_eq!(state.entities[&1].applied_side, TileSide::None);
        assert_eq!(state.on_tile[&4], vec![2,0]);
        assert_eq!(state.on_tile[&8].iter().copied().collect::<Vec<_>>(), vec![1]);
        state.root_changed(1, None);
        assert!(!state.on_tile.contains_key(&8));
    }
    #[test]
    fn finish_is_immediate_for_targets_and_deferred_for_entity_dictionary() {
        let mut state = TileEntities::default();
        state.born(3, Some(7), Side::Ally);
        state.finish(3);
        state.finish(3);
        assert!(state.entities[&3].finished);
        assert!(!state.on_tile.contains_key(&7));
        state.root_changed(3, Some(8));
        state.switch_side(3, Side::Enemy);
        assert!(state.on_tile.is_empty());
        assert_eq!(state.entities[&3].side, Side::Ally);
        state.flush_finished();
        assert!(state.entities.is_empty());
        state.flush_finished();
    }

    #[test]
    fn actual_birth_switch_finish_and_next_frame_use_the_shared_dictionary() {
        let data = crate::c10e_tests::data().expect("actual lifecycle fixture requires gamedata");
        let snap = crate::c13_tests::basic();
        let mut battle = crate::battle::Battle::new(data, &snap, crate::event::NullSink, false).unwrap();
        let uid = loop {
            battle.tick();
            if let Some(&uid) = battle.live_ops.first() { break uid; }
            assert!(battle.frame < 100, "actual deploy must execute");
        };
        let tile = battle.faction_root_tile_index(uid).unwrap();
        assert_eq!(battle.environments.entities.entities[&uid].tile, Some(tile));
        assert!(battle.environments.entities.on_tile[&tile].contains(&uid));
        battle.switch_unit_side(uid, Side::Enemy).unwrap();
        assert_eq!(battle.environments.entities.entities[&uid].side, Side::Enemy);
        battle.switch_unit_side(uid, Side::Ally).unwrap();
        battle.finish_unit(uid, None, "withdraw");
        assert!(battle.environments.entities.entities[&uid].finished);
        assert!(!battle.environments.entities.on_tile.get(&tile).is_some_and(|units|units.contains(&uid)));
        battle.tick();
        assert!(!battle.environments.entities.entities.contains_key(&uid));
    }

    #[test]
    fn actual_enemy_root_change_uses_cached_native_tile_not_display_position() {
        let data = crate::c10e_tests::data().expect("actual lifecycle fixture requires gamedata");
        let snap = crate::c13_tests::basic();
        let mut battle = crate::battle::Battle::new(data, &snap, crate::event::NullSink, false).unwrap();
        let uid = loop {
            battle.tick();
            if let Some(&uid) = battle.live_enemies.first() { break uid; }
            assert!(battle.frame < 100, "actual scheduler must spawn");
        };
        assert!(battle.environments.entities.entities.contains_key(&uid));
        let cell = crate::data::Cell { row: 0, col: 0 };
        battle.world.motion[uid as usize].current_tile = Some(cell);
        battle.world.pos[uid as usize] = (crate::fp::Fp::from_int(-100), crate::fp::Fp::from_int(-100));
        battle.root_tile_changed_event(uid);
        let index = (cell.row * battle.level.width + cell.col) as usize;
        assert_eq!(battle.environments.entities.entities[&uid].tile, Some(index));
        assert!(battle.environments.entities.on_tile[&index].contains(&uid));
        battle.world.motion[uid as usize].current_tile = None;
        battle.root_tile_changed_event(uid);
        assert_eq!(battle.environments.entities.entities[&uid].tile, None);
        assert!(!battle.environments.entities.on_tile.get(&index).is_some_and(|units|units.contains(&uid)));
    }
}
