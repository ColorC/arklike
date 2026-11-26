//! [STUB CheckCost/ControlSourceTime/HpRatioToggleChecker/IfModifierTarget]
//! Ordinary settled damage, merchant payments and the existing battle clock.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,equipment_talent_hosts::{Kind as Host,Mods},equipment_talent_lifecycle::Kind,event::Sink,fp::Fp,world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime{
    held:BTreeMap<Uid,(u32,Mods)>,paid:BTreeMap<Uid,u32>,revives:BTreeMap<Uid,u32>,
    ramp_next:BTreeMap<Uid,Fp>,ramp:BTreeMap<Uid,u32>,
    locks:BTreeSet<(Uid,i64)>,floor:BTreeMap<Uid,(Fp,Fp)>,
}
impl<S:Sink> Battle<S>{
    fn equipment_lifecycle_plans(&self)->Vec<(Uid,Kind)>{self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|match(o,&p.kind){(Some(o),Host::Lifecycle(k))=>Some((o,k.clone())),_=>None}).collect()}
    fn lifecycle_mods(&self,o:Uid)->Mods{
        let mut paid=Fp::ZERO;let mut ramp=Fp::ZERO;let mut taunt=Fp::ZERO;
        let born=self.world.op[o as usize].as_ref().unwrap().deployed_at;
        for (owner,p)in self.equipment_lifecycle_plans(){if owner!=o{continue;}match p{
            Kind::PaidAttack{value,cap}=>paid=paid.max(value.mul(Fp::from_int(self.equipment_talent_hosts_runtime.lifecycle.paid.get(&o).copied().unwrap_or(0).min(cap) as i64))),
            Kind::QuietRamp{delay,taunt:level,value,cap,..}=>{
                ramp=ramp.max(value.mul(Fp::from_int(self.equipment_talent_hosts_runtime.lifecycle.ramp.get(&o).copied().unwrap_or(0).min(cap) as i64)));
                if self.play_time-born>=delay{taunt=taunt.min(level);}
            },_=>{},
        }}
        let mut mods=vec![];if paid+ramp>Fp::ZERO{mods.push((Attr::Atk,FormulaItem::Multiplier,paid+ramp));}if taunt<Fp::ZERO{mods.push((Attr::TauntLevel,FormulaItem::Addition,taunt));}mods
    }
    fn apply_lifecycle_mods(&mut self,o:Uid){
        let mods=self.lifecycle_mods(o);
        if let Some((b,old))=self.equipment_talent_hosts_runtime.lifecycle.held.get(&o){if !self.buffs.insts[*b as usize].finished&&*old==mods{return;}}
        if let Some((b,_))=self.equipment_talent_hosts_runtime.lifecycle.held.remove(&o){self.remove_buff(b,"module_lifecycle_update");}
        if mods.is_empty(){return;}
        let id=self.buffs.register(BuffSpec::simple("module_talent_lifecycle",SourceKind::Talent,None,mods.clone()));
        if let Some(b)=self.add_buff(id,o,Some(o)){self.equipment_talent_hosts_runtime.lifecycle.held.insert(o,(b,mods));}
    }
    pub(crate) fn tick_equipment_talent_lifecycle(&mut self){
        let sources=self.equipment_lifecycle_plans();let owners:BTreeSet<_>=sources.iter().map(|(o,_)|*o).collect();
        for &o in &owners{
            let interval=sources.iter().filter_map(|(owner,p)|if *owner==o{if let Kind::QuietRamp{interval,..}=p{Some(*interval)}else{None}}else{None}).filter(|v|*v>Fp::ZERO).min();
            if let Some(interval)=interval{
                // Retain the native one-second periodic phase. Damage clears
                // derived attack stacks, not the underlying periodic ticker.
                let born=self.world.op[o as usize].as_ref().unwrap().deployed_at;
                let mut next=self.equipment_talent_hosts_runtime.lifecycle.ramp_next.get(&o).copied().unwrap_or(born+interval);let mut count=0;
                while self.play_time>=next{count+=1;next+=interval;}
                self.equipment_talent_hosts_runtime.lifecycle.ramp_next.insert(o,next);
                let cap=sources.iter().filter_map(|(owner,p)|if *owner==o{if let Kind::QuietRamp{cap,..}=p{Some(*cap)}else{None}}else{None}).max().unwrap();
                let n=self.equipment_talent_hosts_runtime.lifecycle.ramp.entry(o).or_default();*n=n.saturating_add(count).min(cap);
            }
            if sources.iter().any(|(owner,p)|*owner==o&&matches!(p,Kind::HealthLocks{..})){
                let hp=self.world.hp[o as usize];let next=self.equipment_talent_before_hp(o,hp);if next!=hp{self.world.hp[o as usize]=next;}
            }
            self.apply_lifecycle_mods(o);
        }
        let ended:Vec<_>=self.equipment_talent_hosts_runtime.lifecycle.held.keys().copied().filter(|o|!owners.contains(o)).collect();
        for o in ended{if let Some((b,_))=self.equipment_talent_hosts_runtime.lifecycle.held.remove(&o){self.remove_buff(b,"module_lifecycle_source_end");}}
    }
    pub(crate) fn equipment_talent_merchant_paid(&mut self,o:Uid,amount:i64){
        if amount<=0{return;}
        let cap=self.equipment_lifecycle_plans().into_iter().filter_map(|(owner,p)|if owner==o{if let Kind::PaidAttack{cap,..}=p{Some(cap)}else{None}}else{None}).max();
        if let Some(cap)=cap{let n=self.equipment_talent_hosts_runtime.lifecycle.paid.entry(o).or_default();*n=n.saturating_add(1).min(cap);self.apply_lifecycle_mods(o);}
    }
    pub(crate) fn equipment_talent_lifecycle_taken(&mut self,dst:Uid,amount:Fp){
        if amount>Fp::ZERO&&self.equipment_lifecycle_plans().iter().any(|(o,p)|*o==dst&&matches!(p,Kind::QuietRamp{..})){
            self.equipment_talent_hosts_runtime.lifecycle.ramp.insert(dst,0);self.apply_lifecycle_mods(dst);
        }
    }
    pub(crate) fn equipment_talent_before_hp(&mut self,o:Uid,mut next:Fp)->Fp{
        next=self.wave54_hp_floor(o,next);
        let plans:Vec<_>=self.equipment_lifecycle_plans().into_iter().filter_map(|(owner,p)|(owner==o).then_some(p)).collect();let max=self.world.stats[o as usize].max_hp;
        if let Some(&(end,floor))=self.equipment_talent_hosts_runtime.lifecycle.floor.get(&o){if self.play_time<end{return next.max(max.mul(floor));}self.equipment_talent_hosts_runtime.lifecycle.floor.remove(&o);}
        let mut locks:BTreeMap<i64,(Fp,Fp,Fp)>=BTreeMap::new();
        for p in &plans{if let Kind::HealthLocks{thresholds,heal,floor,duration,..}=p{for t in thresholds{let v=locks.entry(t.raw()).or_default();v.0=v.0.max(*heal);v.1=v.1.max(*floor);v.2=v.2.max(*duration);}}}
        for (&threshold,&(heal,floor,duration))in locks.iter().rev(){
            if next<max.mul(Fp::from_raw(threshold))&&self.equipment_talent_hosts_runtime.lifecycle.locks.insert((o,threshold)){
                next=(next+max.mul(heal)).max(max.mul(floor)).min(max);self.equipment_talent_hosts_runtime.lifecycle.floor.insert(o,(self.play_time+duration,floor));return next;
            }
        }
        if next<=Fp::ZERO{for p in plans{if let Kind::CostRevive{cost,step,hp}=p{
            let n=self.equipment_talent_hosts_runtime.lifecycle.revives.get(&o).copied().unwrap_or(0);let need=cost.saturating_add(step.saturating_mul(n as i64));
            if need>0&&self.cost>=need{let before=self.cost;self.cost-=need;self.emit_cost_change(Some(o),"module_cost_revive",before,self.cost);self.equipment_talent_hosts_runtime.lifecycle.revives.insert(o,n+1);return max.mul(hp);}
        }}}
        next
    }
    fn unharmed_ground(&self,o:Uid,t:Uid)->bool{
        self.world.enemy[t as usize].is_some_and(|e|!e.flying)&&self.world.side[o as usize]!=self.world.side[t as usize]&&!self.passive_talent_was_hurt_by(o,t)
    }
    pub(crate) fn equipment_talent_lifecycle_scale(&self,src:Option<Uid>,dst:Uid,dtype:DamageType)->Fp{
        let Some(src)=src.filter(|_|dtype==DamageType::Physical)else{return Fp::ONE;};
        self.equipment_lifecycle_plans().into_iter().filter_map(|(o,p)|if o==src&&self.unharmed_ground(o,dst){if let Kind::UnharmedGround{damage,..}=p{Some(damage)}else{None}}else{None}).max().unwrap_or(Fp::ONE)
    }
    pub(crate) fn equipment_talent_stun_time_scale(&self,source:Option<Uid>,target:Uid,spec:u32)->Fp{
        // Native STUN identity only: sleep and levitate project to the same
        // displayed flag but are not stuns emitted by this talent's source.
        let b=&self.buffs.specs[spec as usize];
        if b.life.is_none()||!b.status_resistable||!b.native_abnormal_flags.as_ref().is_ok_and(|flags|*flags&1!=0){return Fp::ONE;}
        let Some(source)=source else{return Fp::ONE;};
        self.equipment_lifecycle_plans().into_iter().filter_map(|(o,p)|if o==source&&self.unharmed_ground(o,target){if let Kind::UnharmedGround{stun,..}=p{Some(stun)}else{None}}else{None}).max().unwrap_or(Fp::ONE)
    }
    pub(crate) fn equipment_talent_lifecycle_penetration(&self,o:Uid,dtype:DamageType)->Fp{
        if dtype!=DamageType::Physical{return Fp::ZERO;}
        self.equipment_lifecycle_plans().into_iter().filter_map(|(owner,p)|if owner==o{if let Kind::HealthLocks{penetration,above,..}=p{(self.world.hp[o as usize]>self.world.stats[o as usize].max_hp.mul(above)).then_some(penetration)}else{None}}else{None}).max().unwrap_or(Fp::ZERO)
    }
    pub(crate) fn equipment_talent_lifecycle_evade_chance(&self,dst:Uid,dtype:DamageType)->f64{
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return 0.0;}
        let Some(born)=self.world.op[dst as usize].as_ref().map(|c|c.deployed_at)else{return 0.0;};
        self.equipment_lifecycle_plans().into_iter().filter_map(|(o,p)|if o==dst{if let Kind::QuietRamp{delay,evade,..}=p{(self.play_time-born>=delay).then_some(evade)}else{None}}else{None}).fold(0.0_f64,f64::max)
    }
}
