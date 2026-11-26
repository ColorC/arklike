//! BuffTile membership hooks. Buffs keep the normal BuffStore lifetime,
//! trigger, attribute and event paths; the tile only owns their enter/leave
//! association (BuffTile.ApplyBuffs rule-spec ).

use crate::battle::Battle;
use crate::event::{Side, Sink};
use crate::world::{Uid, World};

impl<S: Sink> Battle<S> {
    pub(crate) fn register_tile_specs(&mut self) {
        for i in 0..self.tile_plans.len() {
            let Some(mut p) = self.tile_plans[i].take() else { continue };
            let mut register = |p: &mut crate::tiles::TilePlan| {
                for (buffs, specs) in [(&p.ally_buffs, &mut p.ally_specs), (&p.enemy_buffs, &mut p.enemy_specs)] {
                    for cb in buffs {
                        let spec=crate::systems::components::spec_of(cb,crate::buff::SourceKind::Tile,&mut self.programs);
                        if let Some(g)=&spec.graph {self.graph_ev_mask|=g.ev_mask();}
                        let id=self.buffs.register(spec);
                        if !cb.peek.is_empty(){self.spec_peek.insert(id,cb.peek.clone());}
                        specs.push(id);
                    }
                }
            };
            register(&mut p);
            if let Some(mut d)=p.dynamic.take() {
                for mode in &mut d.modes {register(mode);}
                p.dynamic=Some(d);
            }
            self.tile_plans[i]=Some(p);
        }
        self.has_programs|=!self.programs.is_empty();
    }

    /// DynamicBuffTile.SwitchMode / Fixed. This is the
    /// common map-side entry for nodes and environment controllers.
    pub(crate) fn switch_tile_mode(&mut self, cell:crate::data::Cell, next:i32)->Result<bool,String> {
        if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width {return Ok(false);}
        let index=(cell.row*self.level.width+cell.col) as usize;
        let Some(p)=self.tile_plans.get_mut(index).and_then(Option::as_mut) else {return Ok(false)};
        let Some(d)=p.dynamic.as_mut() else {return Ok(false)};
        if !d.set_mode(next)? {return Ok(false);}
        let (fixed,apply_enemy)=(d.fixed,d.apply_enemy_on_switch);
        d.mode_plan()?;
        // Native buildSlot character first, then its own enemy list.
        let mut targets:Vec<Uid>=self.live_ops.iter().copied().filter(|&u|World::cell_of(self.world.pos[u as usize])==cell).collect();
        if apply_enemy {targets.extend(self.live_enemies.iter().copied().filter(|&u|World::cell_of(self.world.pos[u as usize])==cell));}
        for uid in targets {
            if !self.world.alive[uid as usize] {continue;}
            if fixed && !self.tile_accepts(index,uid) {continue;}
            self.tile_apply_dynamic(index,uid);
        }
        self.creep_mode_switched(index,next);
        Ok(true)
    }

    /// Tile.Trigger unlimited, visible layer-zero subset. Normal
    /// failure of OnTrigger does not change Trigger's successful return.
    pub(crate) fn trigger_tile(&mut self,cell:crate::data::Cell)->bool {
        let Some(t)=self.level.tile(cell) else {return false};
        let index=(cell.row*self.level.width+cell.col)as usize;
        let p=self.tile_plans.get(index).and_then(Option::as_ref);
        if p.is_some_and(|p|p.cast.is_some()){return self.cast_tile_trigger(cell);}
        if p.is_some_and(|p|p.creep.is_some()){
            return match self.creep_tile_on_trigger(cell){Ok(_)=>true,Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);false}};
        }
        if t.kind==crate::data::TileKind::Unsupported {
            self.refuse(crate::backend::Mech::SpecialTiles,format!("{}: Trigger Host not installed",t.key));return false;
        }
        true
    }

    fn tile_blacklisted(&self,uid:Uid)->Result<bool,String> {
        let Some(op)=self.world.op[uid as usize].as_ref() else {return Ok(false)};
        let template=&self.ops[op.template as usize];
        match crate::tiles::token_tile_flag(&template.char_id) {
            Some(value)=>Ok(value),
            None if matches!(template.profession.as_str(),"TOKEN"|"TRAP")=>Err(format!("token {}: tokenCanBeOverlapDontAddTileBuff asset field missing",template.char_id)),
            None=>Ok(false),
        }
    }

    pub(crate) fn tile_accepts(&self,cell:usize,uid:Uid)->bool {
        self.tile_plans.get(cell).and_then(Option::as_ref).is_some_and(|p|self.tile_plan_accepts(p,uid))
    }

    pub(crate) fn tile_plan_accepts(&self,p:&crate::tiles::TilePlan,uid:Uid)->bool {
        let u=uid as usize;
        let side=self.world.side[u].mask();
        let motion=if self.world.enemy[u].is_some_and(|e|e.flying){2}else{1};
        let same=p.source_side==side;let ab=self.world.abnormal[u];
        let free=p.source_side!=0&&((p.tf&&!same&&ab&crate::buff::ABN_TARGET_FREE_SET!=0)||(p.atf&&same&&ab&crate::buff::ABN_ALLY_TARGET_FREE!=0));
        let non_character={self.world.op[u].is_none()};
        !free&&p.target_side&side!=0&&p.target_motion&motion!=0&&p.target_category&self.world.unit_meta[u].category!=0&&(p.profession_mask==0 || (self.world.op[u].is_some() && self.passes_masks(uid,(p.profession_mask,0))) || non_character)
    }

    fn tile_specs_for_unit(&self, p:&crate::tiles::TilePlan, uid:Uid)->Result<Vec<crate::buff::SpecId>,String> {
        let u=uid as usize;
        {}
        let (specs,error)=if self.world.enemy[u].is_some() {(&p.enemy_specs,&p.enemy_bind_error)}
        else if self.world.side[u]!=Side::Neutral && (self.world.op[u].is_some() || self.world.unit_meta[u].native_kind=="Entity") {(&p.ally_specs,&p.character_bind_error)}
        else {return Err(format!("tile Buff target {} has no supported CLR owner Host",self.world.unit_meta[u].id));};
        if let Some(error)=error {return Err(format!("tile target {}: {error}",self.world.unit_meta[u].id));}
        Ok(specs.clone())
    }

    fn tile_enter_unit(&mut self,cell:usize,uid:Uid) {
        match self.tile_blacklisted(uid) {
            Ok(false)=>{},Ok(true)=>return,
            Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);return;},
        }
        let u=uid as usize;
        if self.tile_membership.len()<=u {self.tile_membership.resize(u+1,None);}
        let plan=self.tile_plans[cell].as_ref().expect("compiled tile plan");
        let clear=plan.clear_on_leave;
        let specs=match self.tile_specs_for_unit(plan,uid) {
            Ok(specs)=>specs,Err(reason)=>{self.refuse(crate::backend::Mech::SpecialTiles,reason);return;}
        };
        self.tile_membership[u]=Some(cell);
        for spec in specs {
            let id=self.add_buff(spec,uid,Some(uid));
            if clear {if let Some(id)=id {
                if self.tile_membership[u]==Some(cell)&&self.world.alive[u] {self.tile_buff_ids.entry((cell,uid)).or_default().push(id);}
                else if self.buffs.insts.get(id as usize).is_some_and(|b|!b.finished){self.remove_buff(id,"tile_leave");}
            }}
            if !self.world.alive[u]||self.tile_membership[u]!=Some(cell){break;}
        }
        if self.world.alive[u] && self.tile_membership[u]==Some(cell) {self.tile_apply_dynamic(cell,uid);}
    }

    fn tile_apply_dynamic(&mut self,cell:usize,uid:Uid) {
        match self.tile_blacklisted(uid) {
            Ok(false)=>{},Ok(true)=>return,
            Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);return;},
        }
        let u=uid as usize;
        let Some(d)=self.tile_plans[cell].as_ref().and_then(|p|p.dynamic.as_ref()) else {return};
        let mode=match d.mode_plan() {Ok(p)=>p,Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);return;}};
        let specs=match self.tile_specs_for_unit(mode,uid) {
            Ok(specs)=>specs,Err(reason)=>{self.refuse(crate::backend::Mech::SpecialTiles,reason);return;}
        };
        let old=self.tile_dynamic_buff_ids.remove(&(cell,uid)).unwrap_or_default();
        for id in old {if !self.buffs.insts[id as usize].finished {self.remove_buff(id,"tile_mode");}}
        if !self.world.alive[u] {return;}
        if self.tile_membership.len()<=u {self.tile_membership.resize(u+1,None);}
        self.tile_membership[u]=Some(cell);
        for spec in specs {
            if let Some(id)=self.add_buff(spec,uid,Some(uid)) {
                if self.world.alive[u] && self.tile_membership[u]==Some(cell) {self.tile_dynamic_buff_ids.entry((cell,uid)).or_default().push(id);}
                else if !self.buffs.insts[id as usize].finished {self.remove_buff(id,"tile_leave");}
            }
            if !self.world.alive[u] || self.tile_membership[u]!=Some(cell) {break;}
        }
    }

    /// Remove only the instances this tile granted to this unit. Native
    /// ClearBuffs (rule-spec same-name body for ) clears the tracked
    /// ID list as well; clear-on-leave=false grants are deliberately unheld.
    pub(crate) fn tile_leave_unit(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(cell) = self.tile_membership.get_mut(u).and_then(Option::take) else { return };
        let mut held = self.tile_buff_ids.remove(&(cell, uid)).unwrap_or_default();
        held.extend(self.tile_dynamic_buff_ids.remove(&(cell,uid)).unwrap_or_default());
        for id in held {
            if self.buffs.insts.get(id as usize).is_some_and(|b| !b.finished) {
                self.remove_buff(id, "tile_leave");
            }
        }
    }

    /// Synchronise one unit at spawn, locate/root-tile change and removal.
    /// `target_side` is the absolute SideType mask produced when the tile
    /// compiler initialises TargetOptions from its source side.
    pub(crate) fn tile_sync_unit(&mut self, uid: Uid) {
        let u = uid as usize;
        self.sync_tile_root(uid);
        if self.tile_membership.len() <= u {
            self.tile_membership.resize(u + 1, None);
        }
        if !self.world.alive.get(u).copied().unwrap_or(false) {
            self.tile_leave_unit(uid);
            return;
        }
        let pos = World::cell_of(self.world.pos[u]);
        let cell = if pos.row >= 0 && pos.col >= 0 && pos.row < self.level.height && pos.col < self.level.width {
            Some((pos.row * self.level.width + pos.col) as usize)
        } else {
            None
        };
        let eligible = cell.filter(|&cell|self.tile_accepts(cell,uid) || (self.tile_membership[u]==Some(cell) && self.tile_dynamic_buff_ids.contains_key(&(cell,uid))));
        if self.tile_membership[u] == eligible {
            return;
        }
        self.tile_leave_unit(uid);
        let Some(cell) = eligible else { return };
        // Leave graphs may kill or move the unit. Do not apply the old
        // destination after that side effect; the caller will resynchronise.
        if !self.world.alive[u] || World::cell_of(self.world.pos[u]) != pos {
            return;
        }
        self.tile_enter_unit(cell,uid);
    }

    /// 假设： Map-phase safety synchronisation also observes a
    /// motion/category change while the unit stays in the same root tile.
    /// Immediate spawn/move/death hooks preserve their own native ordering;
    /// this scan never adds a second buff while membership is unchanged.
    pub(crate) fn phase_tiles(&mut self) {
        if self.tile_plans.iter().all(Option::is_none) {
            return;
        }
        for uid in 0..self.world.len() as Uid {
            self.tile_sync_unit(uid);
        }
    }
}
