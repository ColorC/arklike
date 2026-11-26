//! [STUB ActiveBuffAbility] Duration clauses use ordinary Buff, attack,
//! damage and end callbacks. Delayed attacks keep their impact position.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,
    event::Sink,fp::Fp,prefab_active_duration::{Kind,Plan},world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime{states:BTreeMap<Uid,State>,impacts:Vec<Impact>}
struct State{start:Fp,next:Fp,given:i64}
struct Impact{owner:Uid,pos:(Fp,Fp),at:Fp,scale:Fp,kind:Kind,stun:Fp,slow:Fp,duration:Fp}
impl<S:Sink> Battle<S>{
    fn duration_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.duration.clone()}
    fn duration_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn duration_gain(&mut self,owner:Uid,n:i64){let pre=self.cost;self.cost=(pre+n).min(self.level.options.max_cost);self.emit_cost_change(Some(owner),"literal_duration",pre,self.cost);}
    pub(super) fn duration_cast(&mut self,owner:Uid,p:&Plan){
        self.active_duration_runtime.states.insert(owner,State{start:self.play_time,next:self.play_time+p.v("interval"),given:0});
        if p.kind==Kind::Cost{self.duration_gain(owner,p.v("cost").floor_int());}
        if p.kind==Kind::RampLoss{self.heal(owner,owner,self.world.stats[owner as usize].max_hp);}
    }
    pub(super) fn duration_attack(&mut self,owner:Uid,p:&Plan)->bool{
        if p.kind==Kind::Plain{return false;}
        let u=owner as usize;let base=self.active_buff_text_plan(owner).unwrap();
        let mut targets=self.select_operator_targets(owner,usize::MAX);
        if p.kind==Kind::AirPriority{targets.sort_by_key(|&t|!self.world.enemy[t as usize].is_some_and(|e|e.flying));}
        if p.kind==Kind::HalfExtra{targets.retain(|&t|self.world.blocked_by[t as usize]==Some(owner));}
        let ti=self.world.op[u].as_ref().unwrap().template as usize;
        if p.kind!=Kind::HalfExtra{targets.truncate(if base.attack.max_target==1&&self.ops[ti].all_blocked{self.world.attrs[u].get(Attr::BlockCnt).floor_int().max(1) as usize}else{base.attack.max_target as usize});}
        let Some(&first)=targets.first()else{return true;};
        if matches!(p.kind,Kind::Aftershocks|Kind::Grenade|Kind::Meteor){
            // Prose does not give delay/radius: assume a one-second fall/fuse,
            // 1.5-tile enlarged splash and half-second spacing for aftershocks.
            let n=if p.kind==Kind::Aftershocks{1+p.v("add_times").floor_int()}else{1};
            for i in 0..n{self.active_duration_runtime.impacts.push(Impact{owner,pos:self.world.pos[first as usize],at:self.play_time+if p.kind==Kind::Aftershocks{Fp::from_data(i as f64*0.5)}else{Fp::ONE},scale:base.attack.scale,kind:p.kind,stun:p.v("attack@stun"),slow:p.v("attack@attack_speed"),duration:p.v("attack@duration")});}
        }else{
            let single=targets.len()==1;
            for (i,t) in targets.into_iter().enumerate(){
                let times=base.attack.times+u32::from(p.kind==Kind::HalfExtra&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp.mul(p.v("attack@hp_ratio")));
                let scale=if p.kind==Kind::OneTarget&&single{p.v("attack@surtr_s_2[critical].atk_scale")}else if p.kind==Kind::ChanceStun&&p.values.contains_key("attack@s2_atk_scale"){p.v("attack@s2_atk_scale")}else{base.attack.scale};
                self.active_attack_deliver(owner,t,times,scale,base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type),i==0);
                if p.kind==Kind::ChanceStun{let(prefix,prob)=if p.values.contains_key("attack@s2_buff_prob"){("attack@s2_stun",p.v("attack@s2_buff_prob"))}else{("attack@stun",p.v("attack@buff_prob"))};if self.active_extra_roll(prob){self.literal_cc_status(owner,t,"stun",p.v(prefix));}}
                if p.kind==Kind::Silence{self.literal_cc_status(owner,t,"silence",p.v("attack@silence"));}
            }
        }
        self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn duration_damage(&self,target:Uid,amount:Fp)->Fp{
        if self.duration_running(target){if let Some(p)=self.duration_plan(target).filter(|p|p.kind==Kind::ChanceStun&&p.values.contains_key("damage_scale")){return amount.mul(p.v("damage_scale"));}}amount
    }
    pub(crate) fn tick_active_duration(&mut self){
        for owner in self.active_duration_runtime.states.keys().copied().collect::<Vec<_>>(){
            if !self.duration_running(owner){continue;}let Some(p)=self.duration_plan(owner)else{continue;};
            if p.kind==Kind::HalfExtra{
                let s=self.active_duration_runtime.states.get_mut(&owner).unwrap();let total=p.v("value").floor_int();
                let n=((self.play_time-s.start).div(p.v("interval")).floor_int()*p.v("cost").floor_int()).min(total);
                let delta=n-s.given;s.given=n;if delta>0{self.duration_gain(owner,delta);}
            }
            if p.kind==Kind::RampLoss{
                let s=self.active_duration_runtime.states.get_mut(&owner).unwrap();
                if self.play_time>=s.next{let elapsed=(self.play_time-s.start).min(p.v("duration"));s.next+=p.v("interval");
                    // Text leaves the ramp curve unspecified: assume linear growth.
                    let loss=self.world.stats[owner as usize].max_hp.mul(p.v("hp_ratio")).mul(elapsed.div(p.v("duration"))).mul(p.v("interval"));self.active_attack_hp_loss(owner,loss);}
            }
        }
        let impacts=std::mem::take(&mut self.active_duration_runtime.impacts);
        for impact in impacts{
            if self.play_time<impact.at{self.active_duration_runtime.impacts.push(impact);continue;}
            if !self.world.alive[impact.owner as usize]{continue;}
            let plan=self.duration_plan(impact.owner).unwrap();
            for t in self.live_hostiles(){if !self.world.alive[t as usize]||!self.target_side_matches(impact.owner,t,2)||crate::route::distance(impact.pos,self.world.pos[t as usize])>Fp::from_data(1.5){continue;}
                self.active_attack_deliver(impact.owner,t,1,impact.scale,if impact.kind==Kind::Meteor{DamageType::Magical}else{DamageType::Physical},false);
                if impact.kind==Kind::Meteor||(impact.kind==Kind::Aftershocks&&self.active_extra_roll(plan.v("attack@prob"))){self.literal_cc_status(impact.owner,t,"stun",impact.stun);}
                if impact.kind==Kind::Grenade{let spec=self.buffs.register(BuffSpec::simple("literal_grenade_slow",SourceKind::Skill,Some(impact.duration),vec![(Attr::AttackSpeed,FormulaItem::Addition,impact.slow)]));self.add_buff(spec,t,Some(impact.owner));}
            }
        }
    }
    pub(super) fn duration_finish(&mut self,owner:Uid){if let Some(s)=self.active_duration_runtime.states.remove(&owner){if let Some(p)=self.duration_plan(owner).filter(|p|p.kind==Kind::HalfExtra&&self.play_time+self.dt>=s.start+p.duration){self.duration_gain(owner,p.v("value").floor_int()-s.given);}}}
}
