//! [STUB Talent/ActiveBuffAbility] Shared rolls, attack packets and dynamic
//! aura Buffs. Enhancement subtracts already-running base talent modifiers.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,
    fp::Fp,prefab_active_cooperation::{Kind,Plan},world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime{states:BTreeMap<Uid,State>}
#[derive(Default)]struct State{start:Fp,next:Fp,given:i64,stacks:u32,speed:Option<u32>,held:BTreeMap<Uid,u32>}
impl<S:Sink> Battle<S>{
    fn cooperation_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.cooperation.clone()}
    fn cooperation_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn cooperation_cast(&mut self,owner:Uid,p:&Plan){
        self.active_cooperation_runtime.states.insert(owner,State{start:self.play_time,next:self.play_time+p.v("rfalcn_s_2[cost].interval"),..Default::default()});
        self.tick_active_cooperation();
    }
    pub(super) fn cooperation_attack(&mut self,owner:Uid,p:&Plan)->bool{
        if p.kind==Kind::MeleeAura{return false;}
        let u=owner as usize;let base=self.active_buff_text_plan(owner).unwrap();let mut targets=self.select_operator_targets(owner,usize::MAX);
        targets.truncate(if p.kind==Kind::RootStack{3}else{base.attack.max_target as usize});
        if targets.is_empty(){return true;}
        for (i,t) in targets.into_iter().enumerate(){
            let roll=match p.kind{Kind::ArmorArrow=>p.v("talent@prob"),Kind::Probability=>p.t(0,"prob").mul(p.v("talent@prob_scaler")),_=>Fp::ZERO};
            let proc=roll>Fp::ZERO&&self.active_extra_roll(roll);
            if p.kind==Kind::RootStack&&self.active_extra_roll(p.t(1,"prob")){self.literal_cc_status(owner,t,"root",p.t(1,"duration"));}
            let scale=if proc{base.attack.scale.mul(p.t(0,"atk_scale"))}else{base.attack.scale};
            self.active_attack_deliver(owner,t,base.attack.times,scale,if p.kind==Kind::RootStack{DamageType::Magical}else{base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type)},i==0);
            if p.kind==Kind::ArmorArrow&&proc&&self.world.alive[t as usize]{
                let spec=self.buffs.register(BuffSpec::simple("literal_armor_arrow",SourceKind::Talent,Some(p.t(0,"defdown_duration")),vec![(Attr::Def,FormulaItem::Multiplier,p.t(0,"def"))]));self.add_buff(spec,t,Some(owner));
            }
            if p.kind==Kind::RootStack&&(self.world.abnormal[t as usize]&crate::buff::ABN_UNMOVABLE_ANY!=0||self.world.attrs[t as usize].get(Attr::MoveSpeed)<self.world.attrs[t as usize].raw[Attr::MoveSpeed.idx()]){
                self.active_attack_deliver(owner,t,1,p.t(0,"atk_scale").mul(p.values.get("talent_scale").copied().unwrap_or(Fp::ONE)),DamageType::Magical,false);
            }
            if p.kind==Kind::ExtraMagic{self.active_attack_deliver(owner,t,1,p.v("attack@skill.atk_scale"),DamageType::Magical,false);}
        }
        if p.kind==Kind::RootStack{
            let s=self.active_cooperation_runtime.states.get_mut(&owner).unwrap();s.stacks=(s.stacks+1).min(p.v("max_stack_cnt").floor_int() as u32);let stacks=s.stacks;let old=s.speed.take();
            if let Some(b)=old{self.remove_buff(b,"literal_attack_stack_refresh");}
            let spec=self.buffs.register(BuffSpec::simple("literal_attack_speed_stacks",SourceKind::Skill,None,vec![(Attr::AttackSpeed,FormulaItem::Addition,p.v("attack_speed").mul(Fp::from_int(stacks as i64)))]));
            let buff=self.add_buff(spec,owner,Some(owner));self.active_cooperation_runtime.states.get_mut(&owner).unwrap().speed=buff;
        }
        self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn cooperation_kill(&mut self,owner:Option<Uid>){
        if let Some(owner)=owner.filter(|&o|self.cooperation_running(o)&&self.cooperation_plan(o).is_some_and(|p|p.kind==Kind::ExtraMagic)){self.duration_gain(owner,1);}
    }
    pub(crate) fn tick_active_cooperation(&mut self){
        for owner in self.active_cooperation_runtime.states.keys().copied().collect::<Vec<_>>(){
            if !self.cooperation_running(owner){continue;}let Some(p)=self.cooperation_plan(owner)else{continue;};
            if p.kind==Kind::Probability{
                let s=self.active_cooperation_runtime.states.get_mut(&owner).unwrap();let mut n=0;
                while self.play_time>=s.next&&s.given<p.v("value").floor_int(){s.next+=p.v("rfalcn_s_2[cost].interval");n+=p.v("rfalcn_s_2[cost].cost").floor_int();s.given+=p.v("rfalcn_s_2[cost].cost").floor_int();}
                if n>0{self.duration_gain(owner,n);}
            }
            if p.kind!=Kind::MeleeAura{continue;}
            self.refresh_global_talents();
            let mut held=std::mem::take(&mut self.active_cooperation_runtime.states.get_mut(&owner).unwrap().held);
            let aura_atk=p.t(0,"atk");let wanted:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]&&self.world.op[t as usize].as_ref().is_some_and(|o|self.ops[o.template as usize].melee)
                &&(if aura_atk>Fp::ZERO{let a=self.world.pos[owner as usize];let b=self.world.pos[t as usize];(a.0-b.0).abs()<=Fp::ONE&&(a.1-b.1).abs()<=Fp::ONE}else{self.world.attrs[t as usize].get(Attr::BlockCnt)>=Fp::from_int(3)||p.lesser})).collect();
            for t in held.keys().copied().filter(|t|!wanted.contains(t)).collect::<Vec<_>>(){self.remove_buff(held.remove(&t).unwrap(),"literal_melee_aura_leave");}
            for t in wanted{
                let lesser=aura_atk==Fp::ZERO&&self.world.attrs[t as usize].get(Attr::BlockCnt)<Fp::from_int(3);
                let factor=if lesser{Fp::from_data(0.5)}else{Fp::ONE};
                let desired=if aura_atk>Fp::ZERO{vec![(Attr::Atk,FormulaItem::Multiplier,aura_atk.mul(p.v("talent_scale")))]}else{vec![(Attr::AttackSpeed,FormulaItem::Addition,p.t(0,"attack_speed").mul(p.v("talent_scale")).mul(factor)),(Attr::Def,FormulaItem::Multiplier,p.t(0,"def").mul(p.v("talent_scale")).mul(factor))]};
                let mods:Vec<_>=desired.into_iter().map(|(a,f,v)|{let existing=self.buffs.by_owner[t as usize].iter().filter(|&&b|{let i=&self.buffs.insts[b as usize];!i.finished&&i.enabled&&i.source==Some(owner)&&self.buffs.spec_of(b).source_kind==SourceKind::Talent}).flat_map(|&b|self.buffs.spec_of(b).mods.iter()).filter(|(aa,ff,_)|*aa==a&&*ff==f).fold(Fp::ZERO,|s,(_,_,v)|s+*v);(a,f,v-existing)}).collect();
                if held.get(&t).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==mods){continue;}
                if let Some(b)=held.remove(&t){self.remove_buff(b,"literal_melee_aura_update");}
                let spec=self.buffs.register(BuffSpec::simple("literal_melee_talent_aura",SourceKind::Skill,None,mods));if let Some(b)=self.add_buff(spec,t,Some(owner)){held.insert(t,b);}
            }
            self.active_cooperation_runtime.states.get_mut(&owner).unwrap().held=held;
        }
    }
    pub(super) fn cooperation_finish(&mut self,owner:Uid){if let Some(s)=self.active_cooperation_runtime.states.remove(&owner){if let Some(p)=self.cooperation_plan(owner).filter(|p|p.kind==Kind::Probability&&self.play_time+self.dt>=s.start+p.duration){self.duration_gain(owner,p.v("value").floor_int()-s.given);}if let Some(b)=s.speed{self.remove_buff(b,"literal_attack_stack_end");}for(_,b)in s.held{self.remove_buff(b,"literal_melee_aura_end");}}}
}
