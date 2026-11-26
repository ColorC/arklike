//! [STUB ActiveBuffAbility] Literal attacks use shared packets and natural cooldowns.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,prefab_active_wz::{Kind,Plan},world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime{pub(super) funnel:super::prefab_active_wz_funnel::Runtime,pub(super) support:super::prefab_active_wz_support::Runtime,held:BTreeMap<(Uid,Uid),u32>,dots:Vec<Dot>}
struct Dot{owner:Uid,target:Uid,end:Fp,next:Fp,amount:Fp}
impl<S:Sink> Battle<S>{
    pub(super) fn active_wz_plan(&self,o:Uid)->Option<Plan>{self.world.op.get(o as usize)?.as_ref()?.skill?;self.active_buff_text_plan(o)?.wz.clone()}
    pub(super) fn active_wz_running(&self,o:Uid)->bool{self.world.alive[o as usize]&&self.skill_state(o).is_some_and(|s|s.active.is_some())}
    pub(super) fn active_wz_cast(&mut self,o:Uid,p:&Plan){self.active_wz_support_cast(o,p);self.active_wz_funnel_cast(o,p);}
    pub(crate) fn active_wz_unavoidable(&self,o:Uid)->bool{self.active_wz_running(o)&&self.active_wz_plan(o).is_some_and(|p|p.kind==Kind::Unavoidable)}
    pub(crate) fn active_wz_evade(&mut self,o:Uid,d:DamageType)->bool{
        if d!=DamageType::Physical||!self.active_wz_running(o){return false;}
        self.active_wz_plan(o).filter(|p|p.kind==Kind::Dodge).is_some_and(|p|self.active_extra_roll(p.v("prob")))
    }
    pub(crate) fn active_wz_after_damage(&mut self,src:Option<Uid>,t:Uid,d:DamageType,amount:Fp,_attack:Option<crate::damage_context::SourceAttackType>){
        self.active_wz_reflect(src,t,d,amount,_attack);
        let Some(o)=src.filter(|&o|self.active_wz_running(o))else{return;};
        let Some(p)=self.active_wz_plan(o)else{return;};
        if p.kind==Kind::Burning&&d==DamageType::Magical&&amount>Fp::ZERO{self.element_add(o,t,3,amount.mul(p.v("attack@ep_damage_ratio")),p.v("attack@ep_damage_ratio"));}
    }
    pub(super) fn active_wz_attack(&mut self,o:Uid,p:&Plan)->bool{
        if self.active_wz_funnel_attack(o,p){return true;}
        if self.active_wz_heal_attack(o,p){return true;}
        let u=o as usize;let base=self.active_buff_text_plan(o).unwrap();
        let mut ts=self.select_operator_targets(o,usize::MAX);if p.kind==Kind::Barrier{ts.retain(|&t|self.world.blocked_by[t as usize]==Some(o));}
        else if !self.support_kind(o,crate::trait_support::Kind::Phalanx){ts.truncate(if p.kind==Kind::Charged{if self.active_wz_charged(o){3}else{2}}else{base.attack.max_target as usize});}
        let Some(&first)=ts.first()else{return true;};
        if matches!(p.kind,Kind::SplashPush|Kind::Spin){
            // Text gives no radius: assume the ordinary one-tile splash.
            let centre=self.world.pos[first as usize];ts=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,2)&&crate::route::distance(centre,self.world.pos[t as usize])<=Fp::ONE).collect();
        }
        self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();
        if p.kind==Kind::CostSlow{self.duration_gain(o,p.v("cost").floor_int());}
        for (i,t) in ts.into_iter().enumerate(){
            if p.kind==Kind::Spin{
                let spec=self.buffs.register(BuffSpec::simple("literal_spinning_slow",SourceKind::Skill,Some(p.v("attack@duration")),vec![(Attr::MoveSpeed,FormulaItem::Multiplier,p.v("attack@move_speed"))]));self.add_buff(spec,t,Some(o));
                self.active_wz_runtime.dots.push(Dot{owner:o,target:t,end:self.play_time+p.v("attack@duration"),next:self.play_time+Fp::ONE,amount:self.world.stats[u].atk.mul(p.v("attack@atk_scale"))});
            }else{
                self.active_attack_deliver(o,t,1,base.attack.scale,base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type),i==0);
            }
            self.active_wz_support_hit(o,t,p);
            if p.kind==Kind::Push{self.literal_cc_shift_forward(o,t,p.v("attack@force"));}
            if p.kind==Kind::SplashPush{self.literal_cc_shift(o,t,p.v("base_force_level"),false);}
            if p.kind==Kind::CostSlow{self.literal_cc_status(o,t,"sluggish",p.v("attack@sluggish"));}
        }
        true
    }
    pub(crate) fn tick_active_wz(&mut self){
        self.tick_active_wz_support();
        self.tick_active_wz_funnel();
        let dots=std::mem::take(&mut self.active_wz_runtime.dots);
        for mut d in dots{while d.next<=self.play_time&&d.next<=d.end&&self.world.alive[d.target as usize]&&self.world.alive[d.owner as usize]{self.deal_damage(d.owner,d.target,d.amount,DamageType::Magical,Fp::ZERO,Fp::ZERO);d.next+=Fp::ONE;}if d.next<=d.end&&self.world.alive[d.target as usize]{self.active_wz_runtime.dots.push(d);}}
        for o in self.live_ops.clone(){let Some(p)=self.active_wz_plan(o).filter(|p|p.kind==Kind::BlockStun)else{continue;};let _=p;
            let ts=if self.active_wz_running(o){self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.blocked_by[t as usize]==Some(o)).collect::<Vec<_>>()}else{vec![]};
            let stale=self.active_wz_runtime.held.keys().copied().filter(|(owner,t)|*owner==o&&!ts.contains(t)).collect::<Vec<_>>();for k in stale{let b=self.active_wz_runtime.held.remove(&k).unwrap();self.remove_buff(b,"literal_block_stun_leave");}
            for t in ts{if self.active_wz_runtime.held.get(&(o,t)).is_some_and(|&b|!self.buffs.insts[b as usize].finished){continue;}let mut spec=BuffSpec::simple("literal_block_stun",SourceKind::Skill,None,vec![]);spec.abnormal=crate::buff::ABN_STUNNED;spec.native_abnormal_flags=Ok(1);spec.independent_source=true;let spec=self.buffs.register(spec);if let Some(b)=self.add_buff(spec,t,Some(o)){self.active_wz_runtime.held.insert((o,t),b);}}
        }
    }
    pub(super) fn finish_active_wz(&mut self,o:Uid,_why:&str){self.finish_active_wz_support(o,_why);self.finish_active_wz_funnel(o,_why);let ks=self.active_wz_runtime.held.keys().copied().filter(|(s,_)|*s==o).collect::<Vec<_>>();for k in ks{let b=self.active_wz_runtime.held.remove(&k).unwrap();self.remove_buff(b,"literal_wz_end");}}
}
