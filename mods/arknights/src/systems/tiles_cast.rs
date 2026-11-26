//! CastTile's original action lists, on the common node/damage host.
use crate::battle::Battle;
use crate::data::Cell;
use crate::event::Sink;
use crate::fp::Fp;
use crate::systems::nodes::Ctx;
use crate::world::{Uid, World};

impl<S: Sink> Battle<S> {
    /// 假设： Start the native UniformRandomTrigger coroutines
    /// after map/predefined creation, before the first simulation frame.
    pub(crate) fn init_cast_tiles(&mut self) {
        self.tile_cast_left.resize(self.tile_plans.len(), None);
        for i in 0..self.tile_plans.len() {
            self.reset_cast_tile_clock(i);
        }
    }

    fn reset_cast_tile_clock(&mut self, i: usize) {
        let Some(c) = self.tile_plans[i].as_ref().and_then(|p| p.cast.as_ref()) else {return};
        // UniformRandomTrigger MoveNext uses randomImp.Range(float),
        // not Map.random. RandomExtensions.Range retains a draw at min=max.
        let (min,max)=(c.cd_min,c.cd_max);
        let duration=(max-min)*(self.rng.next_f64() as f32)+min;
        self.tile_cast_left[i]=Some(Fp::from_f32(duration));
    }

    /// 假设： Use the existing fixed Map slot for these waits.
    /// The native coroutine-manager yield phase still needs a separate Host.
    pub(crate) fn phase_cast_tiles(&mut self) {
        for i in 0..self.tile_cast_left.len() {
            let Some(left)=self.tile_cast_left[i].as_mut() else {continue};
            *left-=self.dt;
            if *left>Fp::ZERO {continue;}
            let cell=Cell{row:i as i32/self.level.width,col:i as i32%self.level.width};
            self.cast_tile_trigger(cell);
            self.reset_cast_tile_clock(i);
        }
    }

    pub(crate) fn cast_tile_trigger(&mut self, cell: Cell) -> bool {
        if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return false;}
        let i=(cell.row*self.level.width+cell.col) as usize;
        let Some(c)=self.tile_plans[i].as_ref().and_then(|p|p.cast.clone()) else {return false};
        let epoch=self.node_refusal_epoch;
        // OnTrigger: trigger list, buildSlot, resident enemies,
        // then extra-range targets. A false action-list result does not
        // skip the later independent lists; an unimplemented Host propagates.
        self.run_list(&Ctx{tile:Some(cell),..Default::default()},&c.on_trigger);
        if self.node_refusal_epoch!=epoch{return false;}
        let slot=self.op_at_cell[i].filter(|&u|self.world.alive[u as usize]);
        if let Some(u)=slot {self.cast_tile_on(i,cell,u,true,&c);}
        if self.node_refusal_epoch!=epoch{return false;}
        let residents:Vec<Uid>=self.live_enemies.iter().copied()
            .filter(|&u|self.world.alive[u as usize]&&World::cell_of(self.world.pos[u as usize])==cell).collect();
        for u in &residents {
            self.cast_tile_on(i,cell,*u,false,&c);
            if self.node_refusal_epoch!=epoch{return false;}
        }
        let centre=crate::route::centre(cell);
        // PhysicsRange candidate sorting uses the represented instance order.
        // 假设： Runtime scale changes and Unity contact epsilon
        // remain outside the static circle-only candidate Host.
        for u in 0..self.world.len() as Uid {
            let ui=u as usize;
            if !self.world.alive[ui]||slot==Some(u)||residents.contains(&u)||!self.tile_accepts(i,u){continue;}
            if self.world.enemy[ui].is_some()&&c.only_combat_enemy&&self.world.esm[ui].state!=crate::enemy_sm::COMBAT {continue;}
            let radius=if let Some(e)=self.world.enemy[ui] {
                crate::tiles_cast::enemy_radius(&self.level.enemies[e.template as usize].key)
            } else if let Some(op)=self.world.op[ui].as_ref() {
                crate::tiles_cast::character_radius(&self.ops[op.template as usize].char_id)
            } else {Err(format!("CastTile target {u}: no represented Character/Enemy collider"))};
            let radius=match radius {Ok(r)=>r,Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);return false}};
            let p=self.world.pos[ui];
            match crate::physical_range::circles_overlap((centre.0.to_f64(),centre.1.to_f64()),c.extra_radius,(p.0.to_f64(),p.1.to_f64()),radius) {
                Ok(true)=>self.cast_tile_on(i,cell,u,false,&c),
                Ok(false)=>{},
                Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e.to_string());return false},
            }
            if self.node_refusal_epoch!=epoch{return false;}
        }
        true
    }

    fn cast_tile_on(&mut self, i:usize, cell:Cell, uid:Uid, slot:bool, plan:&crate::tiles_cast::CastPlan) {
        if !self.world.alive[uid as usize]||!self.tile_accepts(i,uid){return;}
        let cx=Ctx{target:Some(uid),tile:Some(cell),..Default::default()};
        let epoch=self.node_refusal_epoch;
        if slot {self.run_list(&cx,&plan.to_slot);}
        if self.node_refusal_epoch==epoch {self.run_list(&cx,&plan.actions);}
    }
}
