//! [STUB GameTagToggleChecker/GlobalAuraAbility] Shared mode clause consumers.
use crate::{attributes::{Attr,FormulaItem as F},battle::Battle,data::DamageType,equipment_talent_hosts::Kind as H,event::{Sink,Side},fp::Fp,module_runtime_wave54_modes::Kind as K,world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(super) struct Runtime{next:BTreeMap<(Uid,usize,Uid),Fp>,sp:BTreeMap<(Uid,usize),Fp>}
impl<S:Sink> Battle<S>{
    fn mode54_plans(&self)->Vec<(Uid,K)>{self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|match(o,&p.kind){(Some(o),H::Wave54Modes(k))=>Some((o,k.clone())),_=>None}).collect()}
    fn mode54_attack_sp_unit(&self,t:Uid,all:bool)->bool{
        self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&self.world.side[t as usize]==Side::Ally&&self.world.unit_meta[t as usize].actual_character&&self.world.op[t as usize].as_ref().is_some_and(|op|{let t=&self.ops[op.template as usize];(all||t.profession=="SNIPER")&&t.skill.as_ref().is_some_and(|s|s.sp_type&2!=0)})
    }
    pub(super) fn mode54_tick(&mut self,ti:usize,i:usize,source:Option<Uid>,k:&K,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>){
        let Some(o)=source else{return;};
        match k {
            K::SelfRecovery{speed,ratio,enabled:true}=>self.equipment_host_mod((ti,i,o,0),Some(o),vec![(Attr::AttackSpeed,F::Addition,*speed),(Attr::HpRecoveryPerSecByMaxHpRatio,F::Addition,*ratio)],wanted),
            K::FloatDamage{interval,scale,speed,enabled,..}=>{
                for t in self.live_ops.clone(){if self.world.alive[t as usize]&&!self.world.disappeared[t as usize]{self.equipment_host_mod((ti,i,t,0),Some(o),vec![(Attr::AttackSpeed,F::Addition,*speed)],wanted);}}
                if !enabled{return;}
                for t in self.live_hostiles(){let key=(o,i,t);
                    let affected=self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&(self.world.abnormal[t as usize]&crate::buff::ABN_LEVITATE!=0||self.literal_is_unbalanced(t));
                    if !affected{self.equipment_talent_hosts_runtime.mode54.next.remove(&key);continue;}
                    let next=self.equipment_talent_hosts_runtime.mode54.next.entry(key).or_insert(self.play_time+*interval);
                    if self.play_time>=*next{*next+=*interval;self.deal_buff_damage(o,t,self.world.stats[o as usize].atk.mul(*scale),DamageType::Magical);}
                }
            },
            K::AttackSp{interval,sp,attack,enabled,..}=>{
                let next=self.equipment_talent_hosts_runtime.mode54.sp.entry((o,i)).or_insert(self.world.op[o as usize].as_ref().unwrap().deployed_at+*interval);
                let due=self.play_time>=*next;if due{*next+=*interval;}
                for t in self.live_ops.clone(){if !self.mode54_attack_sp_unit(t,*enabled){continue;}
                    if due{self.modify_entity_sp(t,*sp,false,"module_attack_sp_interval");}
                    if *enabled&&*attack>Fp::ZERO&&self.skill_state(t).is_some_and(|s|s.active.is_some()){self.equipment_host_mod((ti,i,t,0),Some(o),vec![(Attr::Atk,F::Multiplier,*attack)],wanted);}
                }
            },_=>{},
        }
    }
    pub(crate) fn mode54_mass_delta(&self,t:Uid)->i64{
        if self.world.enemy[t as usize].is_none(){return 0;}
        self.mode54_plans().into_iter().filter_map(|(_,k)|match k{K::Weight{delta,enabled:true}=>Some(delta),_=>None}).sum()
    }
    pub(crate) fn mode54_spell(&mut self,o:Uid,targets:&[Uid]){
        if targets.is_empty(){return;}
        for(s,k)in self.mode54_plans(){if s!=o{continue;}if let K::AttackSp{hit,enabled:true,..}=k{for t in self.live_ops.clone(){if self.mode54_attack_sp_unit(t,true){self.modify_entity_sp(t,hit,false,"module_attack_sp_onattack");}}}}
    }
    pub(crate) fn mode54_hit(&mut self,o:Option<Uid>,t:Uid,normal:bool,amount:Fp){
        if !normal||amount<=Fp::ZERO||self.world.enemy[t as usize].is_none(){return;}
        for(s,k)in self.mode54_plans(){if Some(s)!=o{continue;}if let K::FloatDamage{duration,enabled:true,..}=k{if duration>Fp::ZERO&&(self.skill_state(s).is_some_and(|x|x.active.is_some())||self.world.abnormal[t as usize]&crate::buff::ABN_LEVITATE!=0){self.literal_cc_status(s,t,"levitate",duration);}}}
    }
    pub(crate) fn mode54_lowest_count(&self,o:Uid,ordinary:usize)->usize{
        self.mode54_plans().into_iter().find_map(|(s,k)|match k{K::PullLowest{skill_targets:Some(n),enabled:true,..}if s==o&&self.skill_state(o).is_some_and(|s|s.active.is_some())=>Some(ordinary.saturating_add(n)),_=>None}).unwrap_or(ordinary)
    }
    pub(crate) fn mode54_lowest_supplied_by_skill(&self,o:Uid)->bool {
        self.skill_state(o).is_some_and(|s|s.active.is_some())&&self.active_buff_text_plan(o).and_then(|p|p.lp_attack.clone()).is_some_and(|p|matches!(p.kind,crate::prefab_active_lp_attack::Kind::TalentRoot|crate::prefab_active_lp_attack::Kind::TalentStun))
    }
    pub(crate) fn mode54_lowest_hit(&mut self,o:Uid,t:Uid){
        for(s,k)in self.mode54_plans(){if s==o{if let K::PullLowest{force,skill_force,enabled:true,..}=k{self.literal_cc_shift(o,t,if self.skill_state(o).is_some_and(|s|s.active.is_some()){skill_force}else{force},true);}}}
    }
}
