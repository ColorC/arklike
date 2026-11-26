//! [STUB ActiveBuffAbility] Status Buffs and damage callbacks share normal expiry.
use crate::{battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,
    prefab_active_lp_core::Plan,world::Uid};
use std::collections::BTreeMap;
#[derive(Default)] pub(crate) struct Runtime { states:BTreeMap<Uid,State> }
#[derive(Default)] struct State { shield:bool, held:Vec<u32>, camouflage:Option<u32>, pending:Option<(Fp,Vec<Uid>)> }
impl<S:Sink> Battle<S> {
    fn active_lp_core_plan(&self,owner:Uid)->Option<Plan> {self.active_buff_text_plan(owner)?.lp_core.clone()}
    /// [STUB AbstractAnimatedAbility] Longer windup delays the normal spell,
    /// while its ordinary attack cooldown starts immediately at cast start.
    pub(super) fn active_lp_core_windup_attack(&mut self,owner:Uid)->bool {
        let Some(p)=self.active_lp_core_plan(owner).filter(|p|p.longer_windup)else{return false;};
        let timing=p.timing.expect("bound authored longer-windup attack timing");
        let pending=self.active_lp_core_runtime.states.get(&owner).and_then(|s|s.pending.clone());
        if let Some((at,mut targets))=pending {
            self.op_cooldown_tick(owner);
            if !self.world.alive[owner as usize]||!self.active_lp_core_runtime.states.contains_key(&owner){return true;}
            if self.play_time<at{return true;}
            self.active_lp_core_runtime.states.get_mut(&owner).unwrap().pending=None;
            if timing.reselect{targets=self.active_lp_core_windup_targets(owner);}
            targets.retain(|&t|self.world.alive[t as usize]);
            let base=self.active_buff_text_plan(owner).unwrap();
            let dtype=base.attack.dtype.unwrap_or(self.world.attack[owner as usize].unwrap().damage_type);
            for(i,t)in targets.into_iter().enumerate(){
                if !self.world.alive[owner as usize]{break;}
                // op_deliver also reaches the shared core on-hit stun hook.
                self.active_attack_deliver(owner,t,base.attack.times,base.attack.scale,dtype,i==0);
            }
            return true;
        }
        if !self.normal_attack_ready(owner,false,false){self.op_cooldown_tick(owner);return true;}
        let targets=self.active_lp_core_windup_targets(owner);
        if targets.is_empty(){self.op_cooldown_tick(owner);return true;}
        let u=owner as usize;self.world.op_cast[u]=None;self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        let period=self.world.attack[u].as_ref().unwrap().timer.period;
        self.world.attack[u].as_mut().unwrap().timer.next();
        let at=self.play_time+timing.times(period).1;
        self.active_lp_core_runtime.states.get_mut(&owner).expect("active core cast state").pending=Some((at,targets));
        true
    }
    fn active_lp_core_windup_targets(&self,owner:Uid)->Vec<Uid>{
        let base=self.active_buff_text_plan(owner).unwrap();let mut targets=self.select_operator_targets(owner,usize::MAX);
        if base.blocked{targets.retain(|&t|self.world.blocked_by[t as usize]==Some(owner));}
        let ti=self.world.op[owner as usize].as_ref().unwrap().template as usize;
        let unlimited=base.attack.max_target==1&&crate::opprefab::default_mode(&self.ops[ti].char_id)
            .is_some_and(|m|m.limit_target_num==0&&m.limited_to_block_cnt!=1);
        if !base.blocked&&!base.all_targets&&!unlimited{
            let cap=if base.attack.max_target==1&&self.ops[ti].all_blocked{self.world.attrs[owner as usize].get(crate::attributes::Attr::BlockCnt).floor_int().max(1)as usize}else{base.attack.max_target as usize};
            targets.truncate(cap);
        }
        targets
    }
    pub(super) fn active_lp_core_cast(&mut self,owner:Uid,p:&Plan) {
        self.active_lp_core_runtime.states.insert(owner,State{shield:p.shield,..Default::default()});
        if p.invisible {
            let mut spec=BuffSpec::simple("literal_active_invisible",SourceKind::Skill,None,vec![]);
            spec.abnormal=crate::buff::ABN_INVISIBLE;
            spec.native_abnormal_flags=Ok(1i64<<9); // [STUB INVISIBLE] 技能期间隐匿。
            let spec=self.buffs.register(spec);
            if let Some(id)=self.add_buff(spec,owner,Some(owner)){self.active_lp_core_runtime.states.get_mut(&owner).unwrap().held.push(id);}
        }
        if p.camouflage_start>Fp::ZERO {self.active_lp_core_camouflage(owner,p.camouflage_start);}
    }
    fn active_lp_core_camouflage(&mut self,owner:Uid,duration:Fp) {
        if let Some(old)=self.active_lp_core_runtime.states.get_mut(&owner).and_then(|s|s.camouflage.take()){self.remove_buff(old,"literal_camouflage_refresh");}
        let mut spec=BuffSpec::simple("literal_kill_camouflage",SourceKind::Skill,Some(duration),vec![]);
        spec.abnormal=crate::buff::ABN_CAMOUFLAGE;
        spec.native_abnormal_flags=Ok(1i64<<17); // [STUB CAMOUFLAGE] 击杀后获得迷彩。
        let spec=self.buffs.register(spec);
        let id=self.add_buff(spec,owner,Some(owner));
        if let Some(s)=self.active_lp_core_runtime.states.get_mut(&owner){s.camouflage=id;}
    }
    pub(crate) fn active_lp_core_evade(&mut self,target:Uid,dtype:DamageType)->bool {
        if !self.active_lp_core_runtime.states.contains_key(&target) || dtype!=DamageType::Magical{return false;}
        let Some(p)=self.active_lp_core_plan(target).filter(|p|p.magical_dodge>Fp::ZERO) else{return false;};
        self.active_extra_roll(p.magical_dodge)
    }
    pub(crate) fn active_lp_core_damage(&mut self,target:Uid,amount:Fp)->Fp {
        if amount>Fp::ZERO {
            if let Some(s)=self.active_lp_core_runtime.states.get_mut(&target) {if s.shield{s.shield=false;return Fp::ZERO;}}
        }
        amount
    }
    pub(crate) fn active_lp_core_hit(&mut self,owner:Uid,target:Uid) {
        if !self.active_lp_core_runtime.states.contains_key(&owner){return;}
        let Some(p)=self.active_lp_core_plan(owner).filter(|p|p.stun>Fp::ZERO) else{return;};
        if p.stun_probability>=Fp::ONE || self.active_extra_roll(p.stun_probability){self.literal_cc_status(owner,target,"stun",p.stun);}
    }
    pub(crate) fn active_lp_core_on_kill(&mut self,source:Option<Uid>) {
        let Some(owner)=source else{return;};
        if !self.active_lp_core_runtime.states.contains_key(&owner){return;}
        if let Some(p)=self.active_lp_core_plan(owner).filter(|p|p.camouflage_kill>Fp::ZERO){self.active_lp_core_camouflage(owner,p.camouflage_kill);}
    }
    pub(super) fn finish_active_lp_core(&mut self,owner:Uid) {
        if let Some(s)=self.active_lp_core_runtime.states.remove(&owner){for id in s.held.into_iter().chain(s.camouflage){self.remove_buff(id,"literal_core_end");}}
    }
}
