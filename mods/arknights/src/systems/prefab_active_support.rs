//! [STUB ActiveBuffAbility] Support clauses use normal cost, Heal, element,
//! abnormal, shield and player device deployment paths.
use crate::{battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,
    prefab_active_support::{Kind,Plan},world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime {states:BTreeMap<Uid,State>,reloads:BTreeMap<Uid,crate::hunter_reload::Magazine>,devices:Vec<Device>}
struct State {start:Fp,given:i64,last:Option<Uid>}
struct Device {host:Uid,target:Uid,next:Fp,last_hit:Fp}
impl<S:Sink> Battle<S> {
    fn active_support_plan(&self,owner:Uid)->Option<Plan> {self.active_buff_text_plan(owner)?.support.clone()}
    fn active_support_running(&self,owner:Uid)->bool {self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    fn active_support_gain(&mut self,owner:Uid,n:i64) {
        if n<=0{return;}let pre=self.cost;self.cost=(pre+n).min(self.level.options.max_cost);
        self.emit_cost_change(Some(owner),"literal_active_support",pre,self.cost);
    }
    pub(super) fn active_support_cast(&mut self,owner:Uid,p:&Plan) {
        self.active_support_runtime.states.insert(owner,State{start:self.play_time,given:0,last:None});
        if p.kind==Kind::Unhealable {
            let mut spec=BuffSpec::simple("literal_no_external_heal",SourceKind::Skill,None,vec![]);
            spec.abnormal=crate::buff::ABN_HEAL_FREE;
            spec.native_abnormal_flags=Ok(1i64<<7); // [STUB HEAL_FREE] 不受其他角色治疗。
            let spec=self.buffs.register(spec);
            if let Some(id)=self.add_buff(spec,owner,Some(owner)) {self.world.op[owner as usize].as_mut().unwrap().skill_buffs.push(id);}
        }
    }
    pub(crate) fn active_support_evade(&mut self,target:Uid,dtype:DamageType)->bool {
        if !self.active_support_running(target){return false;}
        let Some(p)=self.active_support_plan(target) else{return false;};
        let valid=dtype==DamageType::Physical&&matches!(p.kind,Kind::AttackCost|Kind::EvadeCost)
            ||dtype==DamageType::Magical&&p.kind==Kind::EvadeCost;
        valid&&self.active_extra_roll(p.v("prob"))
    }
    fn active_support_heal_targets(&self,owner:Uid,element:bool)->Vec<Uid> {
        let mut targets:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]
            && self.world.side[t as usize]==self.world.side[owner as usize] && self.active_extra_scope(owner,t)
            && (t==owner||self.world.abnormal[t as usize]&(crate::buff::ABN_HEAL_FREE|crate::buff::ABN_ALLY_TARGET_FREE)==0)
            && (self.world.hp[t as usize]<self.world.stats[t as usize].max_hp || element&&self.world.element[t as usize].bar[1..].iter().any(|v|*v>Fp::ZERO))).collect();
        targets.sort_by_key(|&t|(self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));targets
    }
    pub(super) fn active_support_attack(&mut self,owner:Uid,p:&Plan)->bool {
        if p.kind==Kind::Device{return true;}
        if !matches!(p.kind,Kind::AttackCost|Kind::RepeatHeal|Kind::Potion){return false;}
        let u=owner as usize;
        if p.kind==Kind::RepeatHeal {
            let Some(t)=self.active_support_heal_targets(owner,true).first().copied() else{return true;};
            let last=self.active_support_runtime.states.get(&owner).and_then(|s|s.last);
            let scale=if last==Some(t){p.v("attack@heal_continuously_scale")}else{Fp::ONE};
            let amount=self.world.stats[u].atk.mul(scale);
            self.heal(owner,t,amount);
            self.healing_element(owner,t,amount.mul(p.element));
            self.active_support_runtime.states.get_mut(&owner).unwrap().last=Some(t);
        } else if p.kind==Kind::Potion {
            let enemy=self.select_operator_targets(owner,1).first().copied();
            let Some(t)=enemy.or_else(||self.active_support_heal_targets(owner,false).first().copied()) else{return true;};
            let centre=self.world.pos[t as usize];let atk=self.world.stats[u].atk;
            for e in self.live_hostiles() {if self.world.alive[e as usize]&&self.target_side_matches(owner,e,2)
                && self.world.abnormal[e as usize]&crate::buff::ABN_TARGET_FREE_SET==0 && crate::route::distance(centre,self.world.pos[e as usize])<=p.radius {
                self.deal_damage(owner,e,atk.mul(p.v("attack@atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);
            }}
            for ally in self.live_ops.clone() {if self.world.alive[ally as usize]&&self.world.side[ally as usize]==self.world.side[u]
                && (ally==owner||self.world.abnormal[ally as usize]&crate::buff::ABN_HEAL_FREE==0)
                && crate::route::distance(centre,self.world.pos[ally as usize])<=p.radius {
                self.heal(owner,ally,atk.mul(p.v("attack@heal_scale")));
            }}
        } else {
            let Some(t)=self.select_operator_targets(owner,1).first().copied() else{return true;};
            self.active_attack_deliver(owner,t,1,Fp::ONE,self.world.attack[u].unwrap().damage_type,true);
            self.active_support_gain(owner,p.v("cost").floor_int());
        }
        self.world.op_cast[u]=None;self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(super) fn active_support_reload_rounds(&self,owner:Uid)->Option<u32>{self.active_support_plan(owner).filter(|p|p.kind==Kind::Reload).map(|p|self.active_support_runtime.reloads.get(&owner).map_or(p.ammo,|m|m.count))}
    pub(crate) fn active_support_reload_attack(&mut self,owner:Uid)->bool {
        let Some(p)=self.active_support_plan(owner).filter(|p|p.kind==Kind::Reload) else{return false;};
        if !self.entity_after_fsm(owner){return true;}
        let active=self.active_support_running(owner);let interval=p.reload+if active{p.v("reload_interval")}else{Fp::ZERO};
        let target=self.select_operator_targets(owner,1).first().copied();
        let state=self.active_support_runtime.reloads.entry(owner).or_insert_with(||crate::hunter_reload::Magazine::with_empty_bonus(p.ammo,self.play_time,p.reload_extra));
        state.tick(self.play_time,interval,state.count==0||target.is_none());
        if self.normal_attack_ready(owner,false,false){if let Some(t)=target{if self.active_support_runtime.reloads.get_mut(&owner).unwrap().spend(self.play_time){
            let dtype=self.world.attack[owner as usize].unwrap().damage_type;self.active_attack_deliver(owner,t,1,p.trait_scale,dtype,true);
            if active{self.literal_cc_status(owner,t,"sluggish",p.v("attack@sluggish"));}
            self.world.attack[owner as usize].as_mut().unwrap().timer.next();
        }}}
        self.op_cooldown_tick(owner);true
    }
    pub(crate) fn active_support_has_devices(&self,owner:Uid)->bool {self.active_support_plan(owner).is_some_and(|p|p.kind==Kind::Device)}
    pub(crate) fn active_support_can_deploy_device(&self,owner:Uid,target:Uid,cap:u32)->bool {
        let p=self.active_support_plan(owner).unwrap();
        let limit=if cap>0{cap.min(p.device_limit)}else{p.device_limit};
        if !self.world.alive[target as usize]||self.world.side[target as usize]!=self.world.side[owner as usize]
            ||self.world.op[target as usize].is_none()||self.world.unit_meta[target as usize].token_host.is_some()
            ||self.active_support_runtime.devices.iter().any(|d|d.target==target)
            ||self.active_support_runtime.devices.iter().filter(|d|d.host==owner).count()>=limit as usize {return false;}

        true
    }
    pub(crate) fn active_support_deploy_device(&mut self,owner:Uid,target:Uid,cap:u32)->bool {
        if !self.active_support_can_deploy_device(owner,target,cap){return false;}
        let p=self.active_support_plan(owner).unwrap();
        let amount=self.world.stats[owner as usize].max_hp.mul(p.shield_cap);
        self.grant_healing_shield(owner,target,amount,amount,self.dt+self.dt,None);
        self.active_support_runtime.devices.push(Device{host:owner,target,next:self.play_time+Fp::ONE,last_hit:self.play_time-Fp::from_int(5)});true
    }
    pub(crate) fn active_support_on_damage(&mut self,target:Uid) {
        for d in &mut self.active_support_runtime.devices {if d.target==target {d.last_hit=self.play_time;}}
    }
    pub(crate) fn tick_active_support(&mut self) {
        let owners:Vec<_>=self.active_support_runtime.states.keys().copied().collect();
        for owner in owners {
            let Some(p)=self.active_support_plan(owner).filter(|p|p.kind==Kind::EvadeCost) else{continue;};
            if !self.active_support_running(owner){continue;}
            let state=self.active_support_runtime.states.get_mut(&owner).unwrap();
            let given=p.v("value").mul((self.play_time-state.start).min(p.duration).div(p.duration)).floor_int();
            let delta=given-state.given;state.given=given;self.active_support_gain(owner,delta);
        }
        let mut devices=std::mem::take(&mut self.active_support_runtime.devices);
        devices.retain(|d|self.world.alive[d.host as usize]&&self.world.alive[d.target as usize]);
        for d in &mut devices {
            let p=self.active_support_plan(d.host).unwrap();let hp=self.world.stats[d.host as usize].max_hp;let cap=hp.mul(p.shield_cap);
            let mut amount=self.healing_shield_amount(d.target).unwrap_or(Fp::ZERO).min(cap);
            if self.play_time>=d.next {
                d.next+=p.v("interval");
                if self.active_support_running(d.host)||self.play_time-d.last_hit>=Fp::from_int(5) {let ratio=if self.active_support_running(d.host){p.v("overwrite_ratio")}else{p.values.get("module_quiet_shield_ratio").copied().unwrap_or(p.v("overwrite_ratio"))};amount=(amount+hp.mul(ratio)).min(cap);}
            }
            if amount>Fp::ZERO {self.grant_healing_shield(d.host,d.target,amount,cap,self.dt+self.dt,None);}
        }
        self.active_support_runtime.devices=devices;
    }
    pub(super) fn finish_active_support(&mut self,owner:Uid,why:&str) {
        if let Some(state)=self.active_support_runtime.states.remove(&owner) {
            if why=="time_up" {if let Some(p)=self.active_support_plan(owner).filter(|p|p.kind==Kind::EvadeCost){self.active_support_gain(owner,p.v("value").floor_int()-state.given);}}
        }
        if matches!(why,"owner_dead"|"retreat"|"fake_death") {
            let targets:Vec<_>=self.active_support_runtime.devices.iter().filter(|d|d.host==owner).map(|d|d.target).collect();
            for t in targets {self.clear_healing_shield(t);}
            self.active_support_runtime.devices.retain(|d|d.host!=owner);
            self.active_support_runtime.reloads.remove(&owner);
        }
    }
}
