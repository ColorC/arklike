//! [STUB Talent/ActiveBuffAbility] Brands retain their source, tick independently
//! and spread through the normal death and damage hosts, including chain deaths.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,prefab_active_brand::Plan,world::Uid};use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime{marks:BTreeMap<(Uid,Uid),Mark>}
struct Mark{buff:u32,next:Fp}
impl<S:Sink> Battle<S>{
    fn brand_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.brand.clone()}
    fn brand_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    fn apply_active_brand(&mut self,owner:Uid,target:Uid,p:&Plan){if !self.world.alive[target as usize]||self.active_brand_runtime.marks.contains_key(&(owner,target)){return;}
        let spec=self.buffs.register(BuffSpec::simple("literal_spreading_brand",SourceKind::Talent,None,vec![(Attr::Atk,FormulaItem::Multiplier,p.t(0,"atk"))]));if let Some(buff)=self.add_buff(spec,target,Some(owner)){self.active_brand_runtime.marks.insert((owner,target),Mark{buff,next:self.play_time+Fp::ONE});}
    }
    pub(super) fn brand_attack(&mut self,owner:Uid,p:&Plan)->bool{let u=owner as usize;let mut targets=self.select_operator_targets(owner,usize::MAX);targets.truncate(p.v("max_target").floor_int() as usize);if targets.is_empty(){return true;}
        for(i,t)in targets.into_iter().enumerate(){if self.active_extra_roll(p.v("talent@prob")){self.apply_active_brand(owner,t,p);}let pre=self.world.hp[t as usize];
            // Assume the guaranteed on-damage brand is attached before its
            // attack packet, so the same ordinary magical-fragile Host applies.
            self.active_attack_deliver(owner,t,1,Fp::ONE,DamageType::Magical,i==0);let damage=(pre-self.world.hp[t as usize]).max(Fp::ZERO);let mut allies:Vec<_>=self.live_ops.iter().copied().filter(|&a|self.world.alive[a as usize]&&self.world.side[a as usize]==self.world.side[u]&&self.world.abnormal[a as usize]&crate::buff::ABN_HEAL_FREE==0&&self.active_extra_scope(owner,a)&&self.world.hp[a as usize]<self.world.stats[a as usize].max_hp).collect();allies.sort_by_key(|&a|self.world.hp[a as usize].div(self.world.stats[a as usize].max_hp));if let Some(&a)=allies.first(){let heal=damage.mul(p.heal);self.heal(owner,a,heal);if a!=owner{self.heal(owner,owner,heal.mul(p.t(1,"scale")));}}
        }self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn active_brand_scale(&self,target:Uid,dtype:DamageType)->Fp{if dtype!=DamageType::Magical{return Fp::ONE;}self.active_brand_runtime.marks.keys().filter(|(_,t)|*t==target).filter_map(|(o,_)|self.brand_running(*o).then(||self.brand_plan(*o).unwrap().t(0,"damage_scale"))).max().unwrap_or(Fp::ONE)}
    pub(crate) fn tick_active_brand(&mut self){let due=self.active_brand_runtime.marks.iter().filter(|((o,t),m)|self.brand_running(*o)&&self.world.alive[*t as usize]&&self.play_time>=m.next).map(|(&(o,t),_)|(o,t)).collect::<Vec<_>>();for(o,t)in due{if let Some(m)=self.active_brand_runtime.marks.get_mut(&(o,t)){m.next+=Fp::ONE;}let p=self.brand_plan(o).unwrap();self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("talent@s3_atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}}
    pub(crate) fn active_brand_death(&mut self,target:Uid){let owners=self.active_brand_runtime.marks.keys().filter_map(|&(o,t)|(t==target).then_some(o)).collect::<Vec<_>>();for owner in owners{let m=self.active_brand_runtime.marks.remove(&(owner,target)).unwrap();self.remove_buff(m.buff,"literal_brand_victim_died");if !self.brand_running(owner){continue;}let p=self.brand_plan(owner).unwrap();let pos=self.world.pos[target as usize];for t in self.live_hostiles(){if !self.world.alive[t as usize]||!self.target_side_matches(owner,t,2)||crate::route::distance(pos,self.world.pos[t as usize])>p.v("talent@range_radius"){continue;}self.apply_active_brand(owner,t,&p);self.deal_damage(owner,t,self.world.stats[owner as usize].atk.mul(p.v("talent@aoe_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}}}
    pub(super) fn brand_finish(&mut self,owner:Uid){let keys=self.active_brand_runtime.marks.keys().copied().filter(|(o,_)|*o==owner).collect::<Vec<_>>();for k in keys{let m=self.active_brand_runtime.marks.remove(&k).unwrap();self.remove_buff(m.buff,"literal_brand_skill_end");}}
}
