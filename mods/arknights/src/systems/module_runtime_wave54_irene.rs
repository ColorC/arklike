//! [STUB irene_e_004/irene_e_004[area]/SpawnCharacterByUid]
//! Areas outlive their caster and are replaced by that card's next deployment.
use crate::{battle::Battle,data::{Cell,DamageType},equipment_talent_hosts::Kind as H,event::Sink,fp::Fp,module_runtime_wave54_irene::Kind as K,snapshot::Direction,world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone)]
struct Area { owner:Uid, cell:Cell, direction:Direction, cells:BTreeSet<(i32,i32)>, scale:Fp, levitate:Fp, return_on_land:bool }
#[derive(Default)]
pub(super) struct Runtime { areas:BTreeMap<usize,Area>, floating:BTreeSet<Uid> }

impl<S:Sink> Battle<S> {
    fn irene54_plans(&self,ti:usize)->Vec<K> {
        self.ops[ti].equipment_talent_hosts.iter().filter_map(|p|if let H::Wave54Irene(k)=&p.kind{Some(k.clone())}else{None}).collect()
    }
    fn irene54_contains(&self,a:&Area,t:Uid)->bool {
        let c=World::cell_of(self.world.pos[t as usize]);a.cells.contains(&(c.row,c.col))
    }
    fn irene54_air(&self,t:Uid)->bool {self.changeable_motion_mode(t)==1 || self.world.enemy[t as usize].is_some_and(|e|e.flying)}

    pub(crate) fn irene54_deploy(&mut self,o:Uid) {
        let Some(op)=self.world.op[o as usize].as_ref()else{return;};
        let (ti,cell,direction)=(op.template as usize,op.tile,op.range_dir);
        // TEXT says "other operators"; native area excludes TOKEN/TRAP.
        if self.world.unit_meta[o as usize].actual_character && !matches!(self.ops[ti].profession.as_str(),"TOKEN"|"TRAP") {
            let areas=self.equipment_talent_hosts_runtime.irene54.areas.clone();
            for (owner_ti,a) in areas {
                if owner_ti==ti || !self.irene54_contains(&a,o){continue;}
                for e in self.live_hostiles() {
                    if self.world.alive[e as usize] && !self.world.disappeared[e as usize] && !self.irene54_air(e) && self.irene54_contains(&a,e) {
                        if self.literal_cc_status(a.owner,e,"levitate",a.levitate).is_some(){self.equipment_talent_hosts_runtime.irene54.floating.insert(e);}
                    }
                }
            }
        }
        for k in self.irene54_plans(ti) {match k {
            K::Deploy{sp,enabled:true,..}=>{self.modify_entity_sp(o,sp,false,"module_irene_deploy_sp");},
            K::Area{scale,levitate,return_on_land,enabled:true}=>{
                // Skill range is the selected skill's real table grid; S1's
                // null rangeId inherits the ordinary attack grid.
                let range=self.ops[ti].skill_range.as_ref().unwrap_or(&self.ops[ti].range);
                let cells=range.iter().map(|&(r,c)|{let(r,c)=super::deploy::rotate(r,c,direction);(cell.row+r,cell.col+c)}).collect();
                self.equipment_talent_hosts_runtime.irene54.areas.insert(ti,Area{owner:o,cell,direction,cells,scale,levitate,return_on_land});
            },_=>{}
        }}
    }

    pub(crate) fn irene54_respawn(&self,ti:usize,secs:Fp)->Fp {
        self.irene54_plans(ti).into_iter().fold(secs,|v,k|if let K::Deploy{respawn,enabled:true,..}=k{v.mul(respawn)}else{v})
    }

    pub(crate) fn irene54_taken_scale(&self,t:Uid,dtype:DamageType)->Fp {
        if dtype!=DamageType::Physical || self.world.enemy[t as usize].is_none() || !self.irene54_air(t){return Fp::ONE;}
        // Native DamageScale is nonstackable: overlapping areas take highest.
        self.equipment_talent_hosts_runtime.irene54.areas.values().filter(|a|self.irene54_contains(a,t)).map(|a|a.scale).max().unwrap_or(Fp::ONE)
    }

    fn irene54_can_return(&mut self,ti:usize,a:&Area)->bool {
        if ti>=self.n_squad || self.cards[ti].on_field.is_some() || self.frame<self.cards[ti].ready_frame
            || self.passive_uses_slot(ti)&&!self.act44_card_slotless(ti)&&self.act44_current_deployed()>=self.level.options.character_limit {return false;}
        let Some(tile)=self.level.tile(a.cell)else{return false;};
        let idx=(a.cell.row*self.level.width+a.cell.col)as usize;
        if self.op_at_cell[idx].is_some(){return false;}
        if crate::equipment_native_deck_misc::has_plan(&self.ops[ti]) {
            if !crate::equipment_native_deck_misc::additional_buildable(&self.ops[ti],tile){return false;}
        }else if tile.buildable & (if self.ops[ti].melee{1}else{2}) == 0 {return false;}
        if !self.small_c_deploy_tile_allowed(ti,a.cell)||!self.runtime_module_deploy_tile_allowed(ti,a.cell){return false;}
        match crate::equipment_native_deck_misc::advanced_allows(&self.ops[ti],tile) {Ok(true)=>{},Ok(false)=>return false,Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);return false;}}
        match self.casting_rope_tile_deployable(a.cell) {Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);false}}
    }

    pub(crate) fn irene54_tick(&mut self) {
        if self.equipment_talent_hosts_runtime.irene54.areas.is_empty(){return;}
        let floating:BTreeSet<_>=self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&self.world.abnormal[e as usize]&crate::buff::ABN_LEVITATE!=0).collect();
        let ended=self.equipment_talent_hosts_runtime.irene54.floating.difference(&floating).copied().collect::<Vec<_>>();
        self.equipment_talent_hosts_runtime.irene54.floating=floating;
        let areas=self.equipment_talent_hosts_runtime.irene54.areas.clone();
        for(ti,a)in areas {
            if !a.return_on_land || !ended.iter().any(|&e|self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&self.irene54_contains(&a,e)) || !self.irene54_can_return(ti,&a){continue;}
            let o=match self.try_deploy_squad_unit(ti,a.cell,a.direction,0) {
                Ok(uid)=>uid,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);continue;},
            };
            let Some(cost)=self.ops[ti].skill.as_ref().map(|s|s.sp_cost)else{self.refuse(crate::backend::Mech::OperatorSkillState,"module return has no selected skill".into());continue;};
            self.modify_entity_sp(o,cost,true,"module_irene_return_sp");
            // Native TriggerSkill explicitly uses checkBeforeTrigger=false;
            // the shared unchecked entry retains the complete real skill body.
            if !self.cast_skill_without_check(o,"module_return"){self.refuse(crate::backend::Mech::OperatorSkillState,"module return could not activate the selected skill".into());}
        }
    }
}
