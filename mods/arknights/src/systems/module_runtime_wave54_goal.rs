//! [STUB AddTempLifePoint/OnEnemyEnter] Distinct enemies and deployed UIDs
//! are the lifecycle keys. Skill packets retain their original formula input.
use crate::{battle::Battle,data::{Cell,DamageType,TileKind},equipment_talent_hosts::Kind as H,equipment_trait_hosts::Effect,event::Sink,fp::Fp,module_runtime_wave54_goal::Kind as K,world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(super) struct Runtime{born:BTreeSet<usize>,triggered:BTreeSet<Uid>,seen:BTreeSet<(Uid,Uid)>,started:BTreeMap<Uid,u32>,splash:bool}
impl<S:Sink> Battle<S>{
    fn goal54_plans(&self)->Vec<(Uid,K)>{
        if !self.ops.iter().any(|t|t.equipment_talent_hosts.iter().any(|p|matches!(p.kind,H::Wave54Goal(_)))){return vec![];}
        self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|match(o,&p.kind){(Some(o),H::Wave54Goal(k))=>Some((o,k.clone())),_=>None}).collect()
    }
    pub fn temporary_life(&self)->i64{self.relic_buff_event_runtime.shield}
    pub(crate) fn goal54_born(&mut self,o:Uid){
        for(s,k)in self.goal54_plans(){if s!=o{continue;}if let K::Goal{life,enabled:true,..}=k{let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;if self.equipment_talent_hosts_runtime.goal54.born.insert(ti){self.relic_buff_event_runtime.shield+=life;}}}
    }
    pub(crate) fn goal54_enter(&mut self,e:Uid,cell:Cell){
        if !self.world.alive[e as usize]||self.level.tile(cell).is_none_or(|t|t.kind!=TileKind::End){return;}
        for o in self.live_ops.clone(){if !self.world.alive[o as usize]||self.world.disappeared[o as usize]{continue;}
            for effect in self.equipment_trait_effects(o){if let Effect::GoalSp{ratio,..}=effect{if self.equipment_talent_hosts_runtime.goal54.seen.insert((o,e)){let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;if let Some(s)=&self.ops[ti].skill{self.modify_entity_sp(o,s.sp_cost.mul(ratio),false,"module_goal_entry_sp");}}}}
        }
        for(o,k)in self.goal54_plans(){if let K::Goal{levitate,enabled:true,..}=k{if self.equipment_talent_hosts_runtime.goal54.triggered.insert(o){for t in self.live_hostiles(){if self.world.alive[t as usize]&&!self.world.disappeared[t as usize]{self.literal_cc_status(o,t,"levitate",levitate);}}}}}
    }
    fn goal54_air(&self,t:Uid)->bool{self.world.motion[t as usize].mode==1||self.world.enemy[t as usize].is_some_and(|e|e.flying)||self.world.abnormal[t as usize]&crate::buff::ABN_LEVITATE!=0}
    pub(crate) fn goal54_attack_scale(&self,o:Uid,t:Uid)->Fp{if !self.goal54_air(t){return Fp::ONE;}self.goal54_plans().into_iter().filter_map(|(s,k)|match k{K::AirAttack{scale,..}if s==o=>Some(scale),_=>None}).max().unwrap_or(Fp::ONE)}
    pub(crate) fn goal54_fixed_pen(&self,o:Uid,dtype:DamageType)->Fp {
        if dtype!=DamageType::Magical{return Fp::ZERO;}
        self.equipment_trait_effects(o).into_iter().filter_map(|e|match e{Effect::GoalSp{penetration,..}=>Some(penetration),_=>None}).max().unwrap_or(Fp::ZERO)
    }
    pub(crate) fn goal54_hit(&mut self,o:Option<Uid>,t:Uid,amount:Fp){
        if amount<=Fp::ZERO||self.world.enemy[t as usize].is_none()||!self.goal54_air(t){return;}
        for(s,k)in self.goal54_plans(){if Some(s)==o{if let K::AirAttack{silence,..}=k{self.literal_cc_status(s,t,"silence",silence);}}}
    }
    pub(crate) fn goal54_skill_started(&mut self,o:Uid){self.equipment_talent_hosts_runtime.goal54.started.insert(o,self.frame);}
    fn goal54_skill_context(&self,o:Uid)->bool{self.skill_state(o).is_some_and(|s|s.active.is_some())||self.world.op_skill_cast[o as usize].is_some()||self.equipment_talent_hosts_runtime.goal54.started.get(&o)==Some(&self.frame)}
    pub(crate) fn goal54_splash_damage(&mut self,o:Uid,t:Uid,atk:Fp,dtype:DamageType,ratio:Fp,fixed:Fp){
        if self.equipment_talent_hosts_runtime.goal54.splash||!self.goal54_skill_context(o)||self.world.enemy[t as usize].is_none(){return;}
        for(s,k)in self.goal54_plans(){if s!=o{continue;}if let K::Splash{radius,enabled:true}=k{
            self.equipment_talent_hosts_runtime.goal54.splash=true;let center=self.world.pos[t as usize];
            for e in self.live_hostiles(){if e!=t&&self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&crate::route::distance(center,self.world.pos[e as usize])<=radius{self.deal_damage(o,e,atk,dtype,ratio,fixed);}}
            self.equipment_talent_hosts_runtime.goal54.splash=false;
        }}
    }
    pub(crate) fn goal54_splash_levitate(&mut self,o:Uid,t:Uid,duration:Fp){
        if self.equipment_talent_hosts_runtime.goal54.splash||!self.goal54_skill_context(o){return;}
        for(s,k)in self.goal54_plans(){if s!=o{continue;}if let K::Splash{radius,enabled:true}=k{
            self.equipment_talent_hosts_runtime.goal54.splash=true;let center=self.world.pos[t as usize];
            for e in self.live_hostiles(){if e!=t&&self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&crate::route::distance(center,self.world.pos[e as usize])<=radius{self.literal_cc_status(o,e,"levitate",duration);}}
            self.equipment_talent_hosts_runtime.goal54.splash=false;
        }}
    }
}
