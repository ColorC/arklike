//! [STUB PassiveAttachmentAbility/ON_BEFORE_EP_BREAK_START]
//! Shared ordinary damage/burst/range consumers for native module helpers.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind,OverrideType},data::DamageType,equipment_native_helpers::Kind,equipment_talent_hosts::{Kind as Host,Plan},event::Sink,fp::Fp,world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime{
    attaching:BTreeSet<Uid>,
    // ALL_THE_TIME marks belong to recipient cards, not deployed bodies.
    barriers:BTreeSet<(Uid,usize)>,
    barrier_sources:BTreeMap<usize,Uid>,
    shield_reduction:BTreeMap<(usize,String),Fp>,
}
impl<S:Sink> Battle<S>{
    pub(super) fn equipment_native_tick(&mut self,ti:usize,i:usize,o:Uid,p:&Plan,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>){
        match &p.kind{
            Host::Native(Kind::RangeHp{value})=>for t in self.world.registered_units.clone(){
                if !self.world.alive[t as usize]||self.world.disappeared[t as usize]||self.world.side[t as usize]!=self.world.side[o as usize]||!self.equipment_host_contains(o,t,false){continue;}
                let v=value.mul(Fp::from_int(if p.members.contains(&self.world.unit_meta[t as usize].id)||self.world.unit_meta[t as usize].filter_tags.iter().any(|s|s=="rhine"){2}else{1}));
                self.equipment_host_mod((ti,i,t,5),Some(o),vec![(Attr::MaxHp,FormulaItem::Multiplier,v)],wanted);
            },
            Host::Native(Kind::LowBarrier{hp,scale})=>{
                // slent2_e_003_t2[self].ON_BUFF_FINISH explicitly executes
                // FinishCardBuffByCard(_exceptOwner=false). A real source
                // detach therefore clears its marks, whereas a recipient's
                // own withdraw/redeploy leaves its ALL_THE_TIME card mark.
                let previous=self.equipment_talent_hosts_runtime.native.barrier_sources.insert(ti,o);
                if let Some(old)=previous.filter(|&old|old!=o){self.equipment_talent_hosts_runtime.native.barriers.retain(|(source,_)|*source!=old);}
                for t in self.live_ops.clone(){
                if !self.world.alive[t as usize]||!self.world.unit_meta[t as usize].actual_character||self.world.side[t as usize]!=self.world.side[o as usize]||!self.equipment_host_contains(o,t,false)||self.world.hp[t as usize]>=self.world.stats[t as usize].max_hp.mul(*hp){continue;}
                let Some(card)=self.world.op[t as usize].as_ref().map(|p|p.template as usize)else{self.refuse(crate::backend::Mech::Component,"low-health barrier recipient card missing".into());continue;};
                if card>=self.n_squad||self.cards[card].on_field!=Some(t){continue;}
                if !self.equipment_talent_hosts_runtime.native.barriers.insert((o,card)){continue;}
                let group=p.members.contains(&self.world.unit_meta[t as usize].id)||self.world.unit_meta[t as usize].filter_tags.iter().any(|s|s=="rhine");
                let amount=self.world.stats[o as usize].max_hp.mul(*scale).mul(Fp::from_int(if group{2}else{1}));
                self.grant_permanent_healing_shield(o,t,amount);
            }},
            _=>{},
        }
    }
    pub(crate) fn equipment_native_targets(&self,o:Uid,base:usize)->usize{
        self.equipment_host_sources().into_iter().filter_map(|(_,_,source,p)|match p.kind{Host::Native(Kind::AttackTargets{count})if source==Some(o)=>Some(count),_=>None}).fold(base,usize::max)
    }
    /// Receipt from an actual source ability's accepted direct/projectile hit,
    /// explicit skill emitter or authored ChannelingMeleeAttack pulse. The
    /// source family mask is validated as 31 (all five families) at compile.
    /// No HP-loss requirement: attachments still execute against a barrier.
    /// Arbitrary Buff/retaliation packets never publish this receipt.
    pub(crate) fn equipment_native_ability_hit(&mut self,o:Uid,target:Uid){
        if !self.world.alive[target as usize]||self.reborning(target)||self.world.abnormal[target as usize]&crate::buff::ABN_INVINCIBLE!=0||self.equipment_talent_hosts_runtime.native.attaching.contains(&o)||self.world.enemy[target as usize].is_none()||self.world.side[target as usize]==self.world.side[o as usize]{return;}
        self.equipment_talent_hosts_runtime.native.attaching.insert(o);
        self.equipment_wave47_ability_hit(o,target);
        for(_,_,source,p)in self.equipment_host_sources(){if source!=Some(o){continue;}
            match p.kind{
                Host::Native(Kind::HitCold{chance,life})=>{self.rng_rolls+=1;if self.rng.next_f64()<chance{self.literal_cc_status(o,target,"cold",life);}},
                Host::Native(Kind::HitBurnElement{scale})if self.world.element[target as usize].until[3]>self.play_time=>{self.deal_buff_damage(o,target,self.world.stats[o as usize].atk.mul(scale),DamageType::Elemental);},
                _=>{},
            }
        }
        self.equipment_talent_hosts_runtime.native.attaching.remove(&o);
    }
    pub(crate) fn equipment_native_burst(&mut self,target:Uid,element:usize){
        self.equipment_wave48_c_burst(target,element);
        if element!=3||self.world.enemy[target as usize].is_none(){return;}
        for(_,_,source,p)in self.equipment_host_sources(){let Some(o)=source else{continue;};
            if self.world.side[o as usize]==self.world.side[target as usize]{continue;}
            if let Host::Native(Kind::BurningAttack{attack,life,exclude_reborning})=p.kind{
                if exclude_reborning&&self.reborning(target){continue;}
                let mut s=BuffSpec::simple("module_burning_attack",SourceKind::Talent,Some(life),vec![(Attr::Atk,FormulaItem::Multiplier,attack)]);
                s.override_key="module_burning_attack".into();s.override_type=OverrideType::Extend;
                let s=self.buffs.register(s);self.add_buff(s,o,Some(o));
            }
        }
    }
    /// Only called after the shared ShieldSp probability succeeds. This is
    /// a card attribute reduction, retained across individual token UIDs.
    pub(crate) fn equipment_native_shield_proc(&mut self,o:Uid,t:Uid,p:&crate::talent_aura::Plan){
        let(Some(step),Some(cap))=(p.bb.get("respawn_time"),p.bb.get("respawn_time_max"))else{return;};
        let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;
        let value=self.equipment_talent_hosts_runtime.native.shield_reduction.entry((ti,self.world.unit_meta[t as usize].id.clone())).or_default();
        *value=(*value+*step).min(*cap);
    }
    pub(crate) fn equipment_native_token_respawn(&self,o:Uid,id:&str,base:Fp)->Fp{
        let Some(op)=self.world.op[o as usize].as_ref()else{return base;};
        let reduction=self.equipment_talent_hosts_runtime.native.shield_reduction.get(&(op.template as usize,id.to_string())).copied().unwrap_or(Fp::ZERO);
        (base-reduction).max(Fp::ZERO)
    }
}
