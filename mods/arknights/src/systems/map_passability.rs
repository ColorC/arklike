//! The shared Map field input of movement, conveyor and Tile transactions.
use crate::battle::{Battle};
use crate::data::Cell;
use crate::event::Sink;
use crate::world::Uid;

impl<S:Sink> Battle<S> {
    pub(crate) fn native_passable_values(&self,motion:i32)->Result<&[bool],String>{
        let maps=self.native_passability.as_ref().ok_or("Map passability Host not installed")?;
        let p=maps.plane(motion)?;
        if maps.width!=self.level.width || maps.height!=self.level.height || p.width!=self.level.width || p.height!=self.level.height
            || (p.width as usize).checked_mul(p.height as usize)!=Some(p.values.len()) {
            return Err("Map passable array/actual Tiles2D Host shape mismatch".into());
        }
        Ok(&p.values)
    }
    pub(crate) fn native_check_passable(&self,motion:i32,cell:Cell)->Result<bool,String>{
        //  first CheckGridValid; invalid does not read +68.
        if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return Ok(false);}
        let values=self.native_passable_values(motion)?;
        Ok(values[(cell.row*self.level.width+cell.col)as usize])
    }
    pub(crate) fn native_check_obstacle_or_unpassable(&self,motion:i32,cell:Cell)->Result<bool,String>{
        crate::map_passability::obstacle_or_unpassable(motion,||self.native_check_passable(motion,cell),||{
            // CheckPassable(true) already established valid coordinates, but
            // a missing represented Tile is still a null-Host error.
            let index=cell.row as usize*self.level.width as usize+cell.col as usize;
            let tile=self.level.tiles.get(index).ok_or("Map.CheckObstacleLikeOrUnpassable actual Tile missing")?;
            //  +250 -> slot17 -> Tile/HoleTile.isObstacleLike
            // (virtual-dispatch, tile_obstacle.json). Word/unknown cost still Err.
            crate::tile_path_obstacle::is_obstacle_like(tile)
        })
    }
    /// The cached plane and the lazy neighbour predicate are distinct native
    /// inputs of; reflection continues to use only CheckPassable.
    pub(crate) fn native_move_delta(&self,uid:Uid,st:&mut crate::steering::MoveState,
        map:&crate::steering::PassMap,direction:crate::steering::V2,dt:f32,speed:f32)->Result<(crate::steering::V2,bool),String>{
        {}
        let motion={self.world.motion[uid as usize].path_mode};
        // A7: SeparateMoveController: the separation ticker
        // fires before the base force, every _separationTickPeriod ticks.
        // Neighbours are Map.GetAdjacentTilesEnemies: live
        // enemies on the owner's tile and its neighbours. 假设：the static
        // offset list is the 8-neighbourhood, and the dynamic-tree branch
        // (RemoteConfig) is off; the per-neighbour component veto is not read.
        if speed>0.0 { if let Some(mut s)=st.sep { if s.ticker.tick() {
            let me=crate::world::World::cell_of(self.world.pos[uid as usize]);
            let pos=st.pos;
            let others=self.live_enemies.iter().map(|&u|u as usize).filter(|&u|u!=uid as usize&&!self.world.disappeared[u])
                .filter(|&u|{let c=crate::world::World::cell_of(self.world.pos[u]);(c.row-me.row).abs()<=1&&(c.col-me.col).abs()<=1})
                .map(|u|self.world.steer[u].map(|m|m.pos).unwrap_or(crate::steering::V2{x:self.world.pos[u].0.to_f64() as f32,y:self.world.pos[u].1.to_f64() as f32}));
            s.last=s.force(pos,others);
            s.ticker.next();
        } st.sep=Some(s); } }
        crate::steering::move_delta_with(st,map,direction,dt,speed,self.level.options.steering_enabled,
            &mut |c|self.native_check_obstacle_or_unpassable(motion,Cell{row:c.row,col:c.col}))
    }
    ///  L96-128 supplies Entity.pathMotionMode to the avoidance
    /// input; Enemy L137-139 uses the same property for reflection.
    pub(crate) fn movement_passability(&self,uid:Uid)->Result<Option<Vec<bool>>,String>{
        {
            let mode={self.world.motion[uid as usize].path_mode};
            return Ok(Some(self.native_passable_values(mode)?.to_vec()));
        }

    }
    /// Only synchronizes the actual Map.UpdatePassableMap field write.
    /// It does not implement the enclosing Token/Restore route transaction.
    pub(crate) fn update_native_passability(&mut self,index:usize)->Result<(),String>{
        {}
        let tile=self.level.tiles.get(index).ok_or("Map.UpdatePassableMap actual Tile missing")?;
        if self.level.width<=0{return Err("Map.UpdatePassableMap actual width unavailable".into());}
        let mask=i32::try_from(tile.passable_mask).map_err(|_|"Tile.passableMask native int32 unavailable")?;
        let cell=Cell{row:index as i32/self.level.width,col:index as i32%self.level.width};
        self.native_passability.as_mut().ok_or("Map passability Host not installed")?.update(cell,mask)
    }
}
