//! [STUB ActiveBuffAbility/Heal/Barrier] Selected prose uses ordinary HP,
//! shield, heal, SP and attribute Buff hosts, including effects after skill end.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,prefab_active_wz::{Kind,Plan},world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(super) struct Runtime{
    charged:BTreeSet<Uid>,full_trait:BTreeSet<Uid>,decay:BTreeMap<Uid,Fp>,
    next:BTreeMap<Uid,Fp>,auras:BTreeMap<(Uid,Uid),(Fp,u32)>,protected:BTreeMap<Uid,Vec<Uid>>,
}
impl<S:Sink> Battle<S>{
    pub(crate) fn prepare_active_wz(&mut self,o:Uid)->bool{
        if !self.active_wz_plan(o).is_some_and(|p|p.kind==Kind::Charged){return false;}
        let s=self.skill_state(o).unwrap();let cost=self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        let enhanced=s.charges>0&&s.sp>=cost;
        if enhanced{self.active_wz_runtime.support.charged.insert(o);}else{self.active_wz_runtime.support.charged.remove(&o);}
        true
    }
    pub(super) fn active_wz_charged(&self,o:Uid)->bool{self.active_wz_runtime.support.charged.contains(&o)}
    pub(crate) fn active_wz_cast_duration(&self,o:Uid,base:Fp)->Fp{self.active_wz_plan(o).filter(|p|p.kind==Kind::Charged&&self.active_wz_charged(o)).map_or(base,|p|p.v("enhanced_duration"))}
    pub(super) fn active_wz_skill_spec(&mut self,o:Uid,spec:u32)->u32{
        let Some(p)=self.active_wz_plan(o).filter(|p|p.kind==Kind::Charged&&self.active_wz_charged(o))else{return spec;};
        let mut s=self.buffs.specs[spec as usize].clone();s.life=Some(p.v("enhanced_duration"));self.buffs.register(s)
    }
    pub(crate) fn active_wz_deploy(&mut self,o:Uid){
        self.active_wz_funnel_deploy(o);
        let Some(p)=self.active_wz_plan(o).filter(|p|p.kind==Kind::ReflectBurn)else{return;};
        if self.buffs.contains_enabled(o,"literal_passive_taunt",Some(o)){return;}
        let spec=self.buffs.register(BuffSpec::simple("literal_passive_taunt",SourceKind::Skill,None,vec![(Attr::TauntLevel,FormulaItem::Addition,p.v("taunt_level"))]));self.add_buff(spec,o,Some(o));
    }
    pub(super) fn active_wz_support_cast(&mut self,o:Uid,p:&Plan){
        self.active_wz_runtime.support.next.insert(o,self.play_time+Fp::ONE);
        if p.kind==Kind::Unavoidable{
            let full=self.buffs.by_owner[o as usize].iter().any(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).key=="literal_liberator_ramp"&&self.buffs.spec_of(b).mods[0].2>=p.traits["atk"]);
            if full{self.active_wz_runtime.support.full_trait.insert(o);}
        }
        if p.kind==Kind::Barrier{
            let hp=self.world.hp[o as usize];self.active_attack_hp_loss(o,hp.mul(p.v("hp_ratio")));
            if self.world.alive[o as usize]{let max=self.world.stats[o as usize].max_hp;
                self.stack_healing_shield(o,max.mul(p.v("scale")),max.mul(p.v("max_scale")),Fp::ONE+self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize].skill.as_ref().unwrap().duration);
                self.active_wz_runtime.support.decay.insert(o,-p.v("shield_decrease"));
            }
        }
    }
    pub(super) fn active_wz_support_hit(&mut self,o:Uid,t:Uid,p:&Plan){
        if p.kind==Kind::Charged&&self.active_wz_charged(o)&&self.play_time<self.world.element[t as usize].until[3]{
            self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("attack@ep_damage_scale")),DamageType::Elemental,Fp::ZERO,Fp::ZERO);
        }
        if p.kind==Kind::Unavoidable&&self.active_wz_runtime.support.full_trait.contains(&o){
            self.active_attack_deliver(o,t,1,p.talent["atk_scale"],DamageType::Physical,false);
        }
    }
    fn active_wz_heal_targets(&self,o:Uid)->Vec<Uid>{
        let mut ts=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[o as usize]&&self.active_extra_scope(o,t)&&self.world.abnormal[t as usize]&(crate::buff::ABN_HEAL_FREE|crate::buff::ABN_ALLY_TARGET_FREE)==0&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp).collect::<Vec<_>>();
        ts.sort_by_key(|&t|(self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));ts
    }
    pub(super) fn active_wz_heal_attack(&mut self,o:Uid,p:&Plan)->bool{
        if !matches!(p.kind,Kind::ResistHeal|Kind::TalentHeal){return false;}
        let mut ts=self.active_wz_heal_targets(o);ts.truncate(if p.kind==Kind::TalentHeal{p.v("attack@max_target").floor_int() as usize}else{1});
        if ts.is_empty(){return true;}
        let u=o as usize;self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();
        for t in ts{
            let mut scale=*p.traits.get("heal_scale").expect("selected healing trait scale");
            if self.support_kind(o,crate::trait_support::Kind::Blessing){scale=self.support_trait(o).unwrap().value;}
            else if self.support_kind(o,crate::trait_support::Kind::FarHeal) {scale=Fp::ONE;}
            else if p.kind==Kind::ResistHeal{
                // Prose leaves the close/far boundary unspecified: assume Manhattan distance >2 tiles is far.
                let a=World::cell_of(self.world.pos[u]);let b=World::cell_of(self.world.pos[t as usize]);if (a.row-b.row).abs()+(a.col-b.col).abs()<=2{scale=Fp::ONE;}
            }
            self.heal(o,t,self.world.stats[u].atk.mul(scale));
            if p.kind==Kind::ResistHeal{
                let spec=self.buffs.register(BuffSpec::simple("literal_heal_resistance",SourceKind::Skill,Some(p.v("attack@status_resistance[limit]")),vec![(Attr::OneMinusStatusResistance,FormulaItem::Addition,p.v("attack@one_minus_status_resistance"))]));self.add_buff(spec,t,Some(o));
            }
        }
        true
    }
    pub(super) fn active_wz_reflect(&mut self,src:Option<Uid>,t:Uid,d:DamageType,_amount:Fp,attack:Option<crate::damage_context::SourceAttackType>){
        if !self.active_wz_running(t)||!matches!(d,DamageType::Physical|DamageType::Magical|DamageType::True){return;}
        let Some(o)=src.filter(|&o|o!=t&&self.world.alive[o as usize]&&self.world.side[o as usize]!=self.world.side[t as usize])else{return;};
        // Shared normal attack packets have no attackType yet; treat those enemy-source packets as attacks.
        if attack.is_some_and(|a|a.bits()&3==0){return;}
        let Some(p)=self.active_wz_plan(t).filter(|p|p.kind==Kind::ReflectBurn)else{return;};
        self.element_damage(t,o,3,p.v("ep_damage_ratio"));
    }
    pub(crate) fn active_wz_protect(&self,t:Uid,d:DamageType,amount:Fp)->Fp{
        if !matches!(d,DamageType::Physical|DamageType::Magical){return amount;}
        let protect=self.active_wz_runtime.support.protected.iter().filter(|(o,ts)|self.world.alive[**o as usize]&&ts.contains(&t)&&self.small_c_protected_targets(**o).is_none()).filter_map(|(&o,_)|self.active_wz_plan(o).and_then(|p|p.talent.get("damage_resistance").copied())).max().unwrap_or(Fp::ZERO);
        amount.mul(Fp::ONE-protect)
    }
    pub(super) fn tick_active_wz_support(&mut self){
        self.active_wz_runtime.support.protected.retain(|o,_|self.world.alive[*o as usize]);
        let stale=self.active_wz_runtime.support.auras.keys().copied().filter(|(o,t)|!self.world.alive[*o as usize]||!self.world.alive[*t as usize]).collect::<Vec<_>>();for k in stale{let(_,b)=self.active_wz_runtime.support.auras.remove(&k).unwrap();self.remove_buff(b,"literal_recovery_unit_removed");}
        let decay=self.active_wz_runtime.support.decay.clone();for(o,rate)in decay{
            if !self.world.alive[o as usize]{self.clear_healing_shield(o);self.active_wz_runtime.support.decay.remove(&o);continue;}
            if self.active_wz_running(o){continue;}
            let left=self.healing_shield_amount(o).unwrap_or(Fp::ZERO)-rate.mul(self.dt);
            if left>Fp::ZERO{self.grant_healing_shield(o,o,left,left,self.dt+self.dt,None);}else{self.clear_healing_shield(o);self.active_wz_runtime.support.decay.remove(&o);}
        }
        for o in self.live_ops.clone(){let Some(p)=self.active_wz_plan(o)else{continue;};
            if p.kind==Kind::ReflectBurn{self.active_wz_deploy(o);}
            if !matches!(p.kind,Kind::ResistHeal|Kind::TalentHeal){continue;}
            let alive=self.world.alive[o as usize];let active=alive&&self.active_wz_running(o);
            if p.kind==Kind::TalentHeal{
                let canonical=self.small_c_protected_targets(o);
                let mut ts=canonical.clone().unwrap_or_else(||self.active_wz_runtime.support.protected.remove(&o).unwrap_or_default());
                ts.retain(|&t|alive&&self.world.alive[t as usize]&&self.active_extra_scope(o,t));
                // Prose leaves the tie-break unspecified: keep eligible recipients, then use deployment order.
                for &t in &self.live_ops{if canonical.is_some()||ts.len()==2{break;}if alive&&t!=o&&self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[o as usize]&&self.active_extra_scope(o,t)&&!ts.contains(&t){ts.push(t);}}
                self.active_wz_runtime.support.protected.insert(o,ts.clone());
                if active&&self.play_time>=*self.active_wz_runtime.support.next.get(&o).unwrap(){
                    self.active_wz_runtime.support.next.insert(o,self.play_time+p.v("attack@xingzh_s_2[heal].interval"));
                    for t in ts{self.heal_from(Some(o),t,self.world.stats[o as usize].atk.mul(p.v("attack@xingzh_s_2[heal].atk_to_hp_recovery_ratio")));}
                }
            }else{
                for t in self.live_ops.clone(){let wanted=alive&&self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[o as usize]&&self.active_extra_scope(o,t)&&self.world.attrs[t as usize].get(Attr::OneMinusStatusResistance)<Fp::ONE;
                    let value=self.world.stats[o as usize].atk.mul(p.talent.get("atk_to_hp_recovery_ratio").copied().unwrap_or(Fp::ZERO)).mul(if active{p.v("talent_scale")}else{Fp::ONE});let k=(o,t);
                    if self.active_wz_runtime.support.auras.get(&k).is_some_and(|&(v,b)|wanted&&v==value&&!self.buffs.insts[b as usize].finished){continue;}
                    if let Some((_,b))=self.active_wz_runtime.support.auras.remove(&k){self.remove_buff(b,"literal_recovery_aura_changed");}
                    if wanted{let spec=self.buffs.register(BuffSpec::simple("literal_resistant_recovery",SourceKind::Talent,None,vec![(Attr::HpRecoveryPerSec,FormulaItem::Addition,value)]));if let Some(b)=self.add_buff(spec,t,Some(o)){self.active_wz_runtime.support.auras.insert(k,(value,b));}}
                }
            }
        }
    }
    pub(super) fn finish_active_wz_support(&mut self,o:Uid,why:&str){
        self.active_wz_runtime.support.charged.remove(&o);self.active_wz_runtime.support.full_trait.remove(&o);
        if matches!(why,"owner_dead"|"retreat"|"fake_death"){
            self.active_wz_runtime.support.protected.remove(&o);self.active_wz_runtime.support.decay.remove(&o);
            let ks=self.active_wz_runtime.support.auras.keys().copied().filter(|(s,_)|*s==o).collect::<Vec<_>>();for k in ks{let(_,b)=self.active_wz_runtime.support.auras.remove(&k).unwrap();self.remove_buff(b,"literal_recovery_owner_removed");}
        }
    }
}
