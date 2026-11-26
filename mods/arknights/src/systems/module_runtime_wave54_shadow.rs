//! [STUB phatom_e_003_trait/SetMultiAppearSkillPendingToCast]
//! Real attacks change the two ordinary cards; real shadow births recast the host.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,equipment_trait_hosts::Effect,event::Sink,fp::Fp,module_runtime_wave54_shadow::Kind,passive,world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(super) struct Runtime{
    owner_credit:BTreeMap<usize,Fp>,token_credit:BTreeMap<usize,Fp>,
    attacks:BTreeMap<Uid,Vec<u32>>,attack_buffs:BTreeMap<Uid,u32>,
    shields:BTreeMap<Uid,Vec<(Fp,Fp,Fp)>>,
}
impl<S:Sink> Battle<S>{
    fn shadow54_config(&self,owner:Uid)->Option<(Fp,bool,bool,usize)>{
        let ti=self.world.op.get(owner as usize)?.as_ref()?.template as usize;
        self.ops[ti].equipment_trait_hosts.iter().find_map(|e|match e{Effect::Wave54Shadow(Kind::Attack{seconds,enabled:true,recast,slotless,cap})=>Some((*seconds,*recast,*slotless,*cap)),_=>None})
    }
    fn shadow54_owner(&self,uid:Uid)->Uid{self.world.unit_meta[uid as usize].token_host.unwrap_or(uid)}
    pub(crate) fn shadow54_slotless(&self,host:Uid,token:&str)->bool{
        self.shadow54_config(host).is_some_and(|(_,_,free,_)|free)&&self.passive_token_profile(host).is_some_and(|p|p.role==crate::talent_passive_tokens::Role::Shadow&&p.id==token)
    }
    pub(crate) fn shadow54_validate_token(&mut self,uid:Uid){
        let Some(host)=self.world.unit_meta[uid as usize].token_host else{return;};
        let ti=self.world.op[host as usize].as_ref().unwrap().template as usize;
        if !self.ops[ti].equipment_trait_hosts.iter().any(|e|matches!(e,Effect::Wave54Shadow(_))){self.refuse(crate::backend::Mech::CharPotentialTrustModule,"shadow token effect has no reciprocal owner trait".into());}
    }
    pub(crate) fn shadow54_spell(&mut self,uid:Uid,targets:&[Uid]){
        if targets.is_empty(){return;}
        let host=self.shadow54_owner(uid);
        let Some((seconds,_,_,_))=self.shadow54_config(host)else{return;};
        // Only the owner's ordinary shadow inherits this effect.
        if uid!=host&&!self.passive_token_profile(host).is_some_and(|p|p.role==crate::talent_passive_tokens::Role::Shadow&&p.id==self.world.unit_meta[uid as usize].id){return;}
        let ti=self.world.op[host as usize].as_ref().unwrap().template as usize;
        if self.cards[ti].on_field.is_some(){*self.equipment_talent_hosts_runtime.shadow54.owner_credit.entry(ti).or_default()+=seconds;}
        else{if let Err(why)=self.reduce_card_respawn(ti,seconds){self.refuse(crate::backend::Mech::Component,why);}}
        let mut cooling=false;
        for (o,at)in &mut self.passive_token_runtime.cards{if *o==host{*at=(*at-seconds).max(self.play_time);cooling=true;}}
        if !cooling&&self.live_ops.iter().any(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(host)){
            *self.equipment_talent_hosts_runtime.shadow54.token_credit.entry(ti).or_default()+=seconds;
        }
    }
    pub(crate) fn shadow54_after_spell(&mut self,uid:Uid){
        if let Some(stacks)=self.equipment_talent_hosts_runtime.shadow54.attacks.get_mut(&uid){for n in stacks.iter_mut(){*n=n.saturating_sub(1);}stacks.retain(|n|*n>0);self.shadow54_refresh_attack(uid);}
    }
    pub(crate) fn shadow54_owner_respawn(&mut self,uid:Uid,seconds:Fp)->Fp{
        let Some(ti)=self.world.op[uid as usize].as_ref().map(|o|o.template as usize)else{return seconds;};
        (seconds-self.equipment_talent_hosts_runtime.shadow54.owner_credit.remove(&ti).unwrap_or(Fp::ZERO)).max(Fp::ZERO)
    }
    pub(crate) fn shadow54_token_respawn(&mut self,host:Uid,seconds:Fp)->Fp{
        let ti=self.world.op[host as usize].as_ref().unwrap().template as usize;
        (seconds-self.equipment_talent_hosts_runtime.shadow54.token_credit.remove(&ti).unwrap_or(Fp::ZERO)).max(Fp::ZERO)
    }
    pub(crate) fn shadow54_token_born(&mut self,host:Uid,token:Uid){
        let Some((_,recast,_,cap))=self.shadow54_config(host)else{return;};
        if !self.passive_token_profile(host).is_some_and(|p|p.role==crate::talent_passive_tokens::Role::Shadow&&p.id==self.world.unit_meta[token as usize].id){return;}
        let ti=self.world.op[host as usize].as_ref().unwrap().template as usize;
        self.equipment_talent_hosts_runtime.shadow54.token_credit.remove(&ti);
        if !recast||!self.world.alive[host as usize]{return;}
        let Some(p)=self.passive_plan(host)else{self.refuse(crate::backend::Mech::CharPotentialTrustModule,"shadow recast passive skill missing".into());return;};
        match p.kind{
            passive::Kind::AttackStacks=>{
                let base=usize::from(self.literal_passive_attack_stacks(host)>0);
                let stacks=self.equipment_talent_hosts_runtime.shadow54.attacks.entry(host).or_default();
                if stacks.len()+base<cap{stacks.push(p.v("times").floor_int().max(0)as u32);self.shadow54_refresh_attack(host);}
            },
            passive::Kind::PhysicalBarrier=>{
                let Some(duration)=p.duration else{self.refuse(crate::backend::Mech::CharPotentialTrustModule,"shadow barrier duration missing".into());return;};
                let now=self.play_time;let base=usize::from(self.literal_passive_window(host));
                let effects=self.equipment_talent_hosts_runtime.shadow54.shields.entry(host).or_default();effects.retain(|(end,_,_)|*end>now);
                if effects.len()+base<cap{effects.push((now+duration,self.world.stats[host as usize].max_hp.mul(p.v("hp_ratio")),p.v("prob")));}
            },
            passive::Kind::RandomPush=>self.passive_appear(host,&p),
            _=>self.refuse(crate::backend::Mech::CharPotentialTrustModule,"shadow recast passive kind unsupported".into()),
        }
    }
    fn shadow54_refresh_attack(&mut self,uid:Uid){
        if let Some(b)=self.equipment_talent_hosts_runtime.shadow54.attack_buffs.remove(&uid){self.remove_buff(b,"shadow_appear_attack_refresh");}
        let n=self.equipment_talent_hosts_runtime.shadow54.attacks.get(&uid).map_or(0,|v|v.iter().copied().sum::<u32>());
        if n==0{return;}
        let Some(p)=self.passive_plan(uid)else{return;};
        let spec=self.buffs.register(BuffSpec::simple("shadow_appear_attack",SourceKind::Skill,None,vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk").mul(Fp::from_int(n as i64)))]));
        if let Some(b)=self.add_buff(spec,uid,Some(uid)){self.equipment_talent_hosts_runtime.shadow54.attack_buffs.insert(uid,b);}
    }
    pub(crate) fn shadow54_absorb(&mut self,uid:Uid,amount:Fp,dtype:DamageType)->Fp{
        if dtype!=DamageType::Physical||amount<=Fp::ZERO{return Fp::ZERO;}
        let Some(shields)=self.equipment_talent_hosts_runtime.shadow54.shields.get_mut(&uid)else{return Fp::ZERO;};
        shields.retain(|(end,_,_)|*end>self.play_time);let mut left=amount;
        // Text does not specify barrier consumption order; oldest extra cast
        // is consumed first and keeps its own original expiry.
        for(_,shield,_)in shields{let used=left.min(*shield);*shield-=used;left-=used;}
        amount-left
    }
    pub(crate) fn shadow54_evade_prob(&self,uid:Uid)->f64{
        // Each simultaneous appear skill retains its own physical dodge
        // chance. The original passive rolls separately before these extras.
        1.-self.equipment_talent_hosts_runtime.shadow54.shields.get(&uid).into_iter().flatten().filter(|(end,_,_)|*end>self.play_time).map(|(_,_,p)|1.-p.to_f64()).product::<f64>()
    }
    pub(crate) fn shadow54_finish(&mut self,uid:Uid){
        self.equipment_talent_hosts_runtime.shadow54.attacks.remove(&uid);self.equipment_talent_hosts_runtime.shadow54.shields.remove(&uid);
        if let Some(b)=self.equipment_talent_hosts_runtime.shadow54.attack_buffs.remove(&uid){self.remove_buff(b,"shadow_appear_owner_departed");}
    }
}
