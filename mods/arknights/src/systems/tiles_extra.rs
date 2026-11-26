//! Native ResetTileWhenCharacterLeave listener on the map root lifecycle.
use crate::battle::Battle;
use crate::event::Sink;
use crate::world::{Uid,World};

impl<S:Sink> Battle<S> {
    pub(crate) fn sync_tile_root(&mut self,uid:Uid) {
        let u=uid as usize;if self.tile_root_cells.len()<=u{self.tile_root_cells.resize(u+1,None);}
        let c=World::cell_of(self.world.pos[u]);
        let next=if self.world.alive[u]&&self.level.tile(c).is_some(){Some((c.row*self.level.width+c.col)as usize)}else{None};
        let previous=self.tile_root_cells[u];if previous==next{return;}
        self.tile_root_cells[u]=next;
        if let Some(i)=previous {self.tile_leave_unit(uid);self.tile_entity_left(i,uid);}
    }
    pub(crate) fn forget_tile_root(&mut self,uid:Uid) {
        if let Some(i)=self.tile_root_cells.get_mut(uid as usize).and_then(Option::take){self.tile_entity_left(i,uid);}
    }
    fn tile_entity_left(&mut self,index:usize,uid:Uid) {
        // OnEntityLeave first casts Entity to Character: enemies never reset.
        if self.world.op[uid as usize].is_none(){return;}
        let Some(p)=self.tile_plans.get_mut(index).and_then(Option::as_mut)else{return};
        let Some(r)=p.reset.as_mut()else{return};
        if r.exclude_keys.contains(&self.world.unit_meta[uid as usize].id){return;}
        let cell=crate::data::Cell{row:index as i32/self.level.width,col:index as i32%self.level.width};
        // 假设： M1 currently represents one native build slot.
        // The original predicate is !Tile.buildSlotsOverlapped, not an enemy
        // count or a flood-fill. Extra occupied slots require their own Host.
        if self.live_ops.iter().copied().any(|u|u!=uid&&self.world.alive[u as usize]&&World::cell_of(self.world.pos[u as usize])==cell) {
            self.refuse(crate::backend::Mech::SpecialTiles,"ResetTileWhenCharacterLeave multi-build-slot Host unresolved".into());return;
        }
        if let Some(n)=r.exclude_once.iter().position(|&u|u==uid){r.exclude_once.remove(n);return;}
        let r=r.clone();
        if r.options {
            let t=&self.level.tiles[index];
            if t.passable_mask!=r.original.passable_mask||t.height_type!=r.original.height_type||t.player_side_mask!=r.original.player_side_mask {
                self.refuse(crate::backend::Mech::SpecialTiles,"RestoreOptions passability/height/player-side notification Host unresolved".into());return;
            }
            let t=&mut self.level.tiles[index];t.height_type=r.original.height_type;t.buildable=r.original.buildable;
            t.advanced_buildable_mask=r.original.advanced_buildable_mask;t.passable_mask=r.original.passable_mask;t.player_side_mask=r.original.player_side_mask;
            if let Err(e)=self.update_native_passability(index) {self.refuse(crate::backend::Mech::SpecialTiles,e);return;}
        }
        if r.mode {
            let Some(initial)=self.tile_plans[index].as_ref().and_then(|p|p.dynamic.as_ref()).map(|d|d.initial_mode)else{self.refuse(crate::backend::Mech::SpecialTiles,"reset mode dynamic Host missing".into());return;};
            if let Err(e)=self.switch_tile_mode(cell,initial){self.refuse(crate::backend::Mech::SpecialTiles,e);}
        }
    }
}
