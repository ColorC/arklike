//! [STUB PassiveAttachmentAbility/OutputDamage/Blockee]
//! Ordinary target lists, settled packets and the shared fragile max layer.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,equipment_talent_damage::Kind,equipment_talent_hosts::Kind as Host,event::Sink,fp::Fp,world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Runtime{scorch:BTreeMap<Uid,(u32,Fp,Fp)>}
impl<S:Sink> Battle<S>{
    fn equipment_damage_plans(&self)->Vec<(Uid,Kind)>{
        self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|match(o,&p.kind){(Some(o),Host::Damage(k))=>Some((o,k.clone())),_=>None}).collect()
    }
    pub(crate) fn equipment_talent_attack_targets(&self,o:Uid,targets:&mut Vec<Uid>){
        let cap=self.equipment_damage_plans().into_iter().filter_map(|(a,k)|if a==o{if let Kind::ColdTargets{count,..}=k{Some(count)}else{None}}else{None}).max().unwrap_or(targets.len());
        let cap=self.equipment_native_targets(o,cap);
        for t in self.select_operator_targets(o,cap){if targets.len()>=cap{break;}if !targets.contains(&t){targets.push(t);}}
    }
    pub(crate) fn equipment_talent_damage_done(&mut self,src:Option<Uid>,dst:Uid,normal:bool,amount:Fp,dtype:DamageType){
        self.wave53_damage_done(src,dst,normal,amount,dtype);
        self.wave54_damage(src,dst,normal,amount);
        self.mode54_hit(src,dst,normal,amount);
        if matches!(dtype,DamageType::Physical|DamageType::Magical){self.goal54_hit(src,dst,amount);}
        self.equipment_wave48_a_hit(src,dst,normal,amount);
        self.equipment_wave48_c_normal_hit(src,dst,normal);
        let Some(src)=src else{return;};
        if self.world.enemy[dst as usize].is_none()||self.world.side[src as usize]==self.world.side[dst as usize]{return;}
        for (o,p)in self.equipment_damage_plans(){if o!=src{continue;}
            match p{
                Kind::ColdTargets{chance,duration,..}if normal=>{self.rng_rolls+=1;if self.rng.next_f64()<chance{self.literal_cc_status(o,dst,"cold",duration);}},
                Kind::Scorch{chance,attack,fragile,duration}if amount>Fp::ZERO=>{
                    self.rng_rolls+=1;if self.rng.next_f64()>=chance{continue;}
                    if let Some((old,_,_))=self.equipment_talent_hosts_runtime.damage.scorch.remove(&dst){self.remove_buff(old,"module_scorch_refresh");}
                    let mut spec=BuffSpec::simple("module_scorch",SourceKind::Talent,Some(duration),vec![(Attr::Atk,FormulaItem::Multiplier,attack)]);
                    spec.override_key="module_scorch".into();spec.independent_source=false;
                    let id=self.buffs.register(spec);
                    if let Some(buff)=self.add_buff(id,dst,Some(o)){self.equipment_talent_hosts_runtime.damage.scorch.insert(dst,(buff,self.play_time+duration,fragile));}
                },
                _=>{},
            }
        }
    }
    pub(crate) fn equipment_talent_fragile(&self,dst:Uid,ty:DamageType)->Fp{
        let mut scale=self.wave53_fragile(dst,ty).max(self.equipment_wave47_fragile(dst,ty)).max(self.equipment_wave48_a_fragile(dst,ty));
        if ty==DamageType::Magical{if let Some(&(buff,end,value))=self.equipment_talent_hosts_runtime.damage.scorch.get(&dst){if self.play_time<end&&!self.buffs.insts[buff as usize].finished{scale=scale.max(value);}}}
        if ty==DamageType::Physical{for(o,p)in self.equipment_damage_plans(){if let Kind::BlockedFragile{scale:value,..}=p{if self.world.blocked_by[dst as usize]==Some(o)&&self.world.side[dst as usize]!=self.world.side[o as usize]{scale=scale.max(value);}}}}
        scale
    }
    pub(crate) fn equipment_talent_output_scale(&self,src:Option<Uid>,ty:DamageType)->Fp{
        let Some(src)=src else{return Fp::ONE;};let mut scale=Fp::ONE;
        if ty!=DamageType::Elemental{for(_,_,source,p)in self.equipment_host_sources(){let Some(o)=source else{continue;};if let Host::Damage(Kind::GroupOutput{scale:value})=p.kind{
            if self.world.unit_meta[src as usize].actual_character&&self.world.side[src as usize]==self.world.side[o as usize]&&(p.members.contains(&self.world.unit_meta[src as usize].id)||self.world.unit_meta[src as usize].filter_tags.contains(&p.tag)){scale=scale.max(value);}
        }}}
        for (o,p)in self.equipment_damage_plans(){if o!=src{continue;}if let Kind::InjuredAllyOutput{scale:value}=p{
            if self.live_ops.iter().copied().any(|t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].actual_character&&self.world.side[t as usize]==self.world.side[o as usize]&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp&&self.equipment_host_contains(o,t,false)){scale=scale.max(value);}
        }}scale
    }
    pub(crate) fn equipment_talent_damage_heal_scale(&self,dst:Uid)->Fp{
        let mut scale=Fp::ONE;for(o,p)in self.equipment_damage_plans(){if o!=dst{continue;}if let Kind::BlockedFragile{healing:Some((base,low,ratio)),..}=p{scale=scale.max(if self.world.hp[dst as usize]<self.world.stats[dst as usize].max_hp.mul(ratio){low}else{base});}}scale
    }
}
