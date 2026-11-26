//! [STUB Talent/ActiveBuffAbility] Literal talent clauses share normal Buff,
//! packet, probability, cooldown, faction, HP and end-of-skill paths.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},
    data::DamageType,event::Sink,fp::Fp,prefab_active_talent::{Kind,Plan},world::Uid};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime {
    states:BTreeMap<Uid,State>,charges:BTreeMap<Uid,(u32,u32)>,
    armor:BTreeMap<(Uid,Uid),Armor>,
}
#[derive(Default)]struct State{guard:bool,empowered:bool,held:BTreeMap<Uid,u32>}
struct Armor{count:u32,end:Fp,buff:u32}
impl<S:Sink> Battle<S>{
    fn active_talent_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.talent.clone()}
    fn active_talent_running(&self,owner:Uid)->bool{self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn active_talent_cast(&mut self,owner:Uid,p:&Plan){
        self.active_talent_runtime.states.insert(owner,State{guard:p.kind==Kind::CounterGuard,..Default::default()});
        self.tick_active_talent();
    }
    pub(crate) fn active_talent_damage(&mut self,target:Uid,dtype:DamageType,amount:Fp)->Fp{
        if dtype!=DamageType::Physical||!self.active_talent_running(target)
            ||self.active_talent_plan(target).is_none_or(|p|p.kind!=Kind::CounterGuard){return amount;}
        let p=self.active_talent_plan(target).unwrap();
        let Some(state)=self.active_talent_runtime.states.get_mut(&target).filter(|s|s.guard)else{return amount;};
        state.guard=false;state.empowered=true;amount.mul(Fp::ONE-p.v("damage_resistance"))
    }
    fn active_talent_elite(&self,t:Uid)->bool{
        self.world.enemy[t as usize].is_some_and(|e|self.level.enemies.get(e.template as usize).is_some_and(|e|e.level_type>=1))
    }
    /// [STUB ChargeableMagicAttack] A skill host can own the ordinary storage
    /// even while its skill is inactive. Its counter is not the trait shadow.
    pub(crate) fn active_talent_stored_attack_energy(&self, owner: Uid) -> Option<u32> {
        let p = self.active_talent_plan(owner)?;
        if p.kind != Kind::EliteCharge { return None; }
        Some(self.active_talent_runtime.charges.get(&owner).map_or(0, |&(normal, special)| normal + special))
    }
    pub(crate) fn active_talent_charge_attack(&mut self,owner:Uid)->bool{
        let Some(p)=self.active_talent_plan(owner).filter(|p|p.kind==Kind::EliteCharge)else{return false;};
        if !self.normal_attack_ready(owner,false,false){return true;}
        let active=self.active_talent_running(owner);
        let target=self.select_operator_targets(owner,usize::MAX).into_iter().find(|&t|!active||self.active_talent_elite(t));
        let extra=p.t("times_2").floor_int().max(0) as u32;
        let charges=self.active_talent_runtime.charges.entry(owner).or_default();
        let Some(t)=target else{
            if charges.0<p.charge_cap{charges.0+=1;}else{charges.1=(charges.1+1).min(extra);}
            self.world.attack[owner as usize].as_mut().unwrap().timer.next();return true;
        };
        let elite=self.active_talent_elite(t);
        let charges=self.active_talent_runtime.charges.get_mut(&owner).unwrap();
        let count=charges.0+if elite{charges.1}else{0};charges.0=0;if elite{charges.1=0;}
        self.active_attack_deliver(owner,t,1,Fp::ONE,DamageType::Magical,true);
        let scale=p.t("atk_scale").mul(if active{p.v("talent_scale_multiplier")}else{Fp::ONE});
        if count>0{self.active_attack_deliver(owner,t,count,scale,DamageType::Magical,false);}
        self.world.attack[owner as usize].as_mut().unwrap().timer.next();true
    }
    pub(super) fn active_talent_attack(&mut self,owner:Uid,p:&Plan)->bool{
        let u=owner as usize;let base=self.active_buff_text_plan(owner).unwrap();
        let mut targets=self.select_operator_targets(owner,usize::MAX);
        let ti=self.world.op[u].as_ref().unwrap().template as usize;
        let unlimited=crate::opprefab::default_mode(&self.ops[ti].char_id).is_some_and(|a|a.limit_target_num==0&&a.limited_to_block_cnt!=1);
        if !unlimited{targets.truncate(base.attack.max_target as usize);}
        let Some(&first)=targets.first()else{return true;};
        let empowered=self.active_talent_runtime.states.get(&owner).is_some_and(|s|s.empowered);
        let mut scale=base.attack.scale;
        // [STUB GlobalAuraAbility] Both hits share the ordinary talent's roll and kill stacks.
        if p.kind==Kind::DoubleProc{scale=scale.mul(self.global_talent_proc_scale(owner,p.v("talent@prob")));}
        if p.kind==Kind::CounterGuard&&empowered{scale=p.v("attack@defensive_atk_scale");}
        let pen=if p.kind==Kind::Penetration&&self.active_extra_roll(p.t("prob").mul(p.v("talent_scale"))){
            let spec=self.buffs.register(BuffSpec::simple("literal_talent_penetration",SourceKind::Skill,None,vec![(Attr::DefPenetrate,FormulaItem::Addition,Fp::ONE)]));
            self.add_buff(spec,owner,Some(owner))
        }else{None};
        let dtype=base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type);
        for (i,t) in targets.into_iter().enumerate(){
            self.active_attack_deliver(owner,t,base.attack.times,scale,dtype,i==0);
            if p.kind==Kind::Root&&self.active_extra_roll(p.t("prob").mul(p.v("talent_scale"))){self.literal_cc_status(owner,t,"root",p.t("frozen_duration"));}
            if p.kind==Kind::ArmorStacks&&self.world.alive[t as usize]{
                // Assumption: another application refreshes the common stack lifetime.
                let old=self.active_talent_runtime.armor.remove(&(owner,t));
                let count=old.as_ref().filter(|a|a.end>self.play_time).map_or(1,|a|a.count+1).min(p.t("attack@s2_limited_stack_cnt").floor_int() as u32);
                if let Some(old)=old{self.remove_buff(old.buff,"literal_armor_refresh");}
                let life=p.t("attack@def_dec_duration");
                let spec=self.buffs.register(BuffSpec::simple("literal_talent_armor_stacks",SourceKind::Talent,Some(life),vec![(Attr::Def,FormulaItem::Multiplier,p.t("attack@def").mul(Fp::from_int(count as i64)))]));
                if let Some(buff)=self.add_buff(spec,t,Some(owner)){self.active_talent_runtime.armor.insert((owner,t),Armor{count,end:self.play_time+life,buff});}
                if count>=p.t("attack@s2_limited_stack_cnt").floor_int() as u32 {self.literal_cc_status(owner,t,"sluggish",self.dt+self.dt);}
            }
        }
        if let Some(pen)=pen{self.remove_buff(pen,"literal_talent_attack_end");}
        self.world.op_cast[u]=None;self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        if p.kind==Kind::CounterGuard&&empowered{
            if let Some(active)=self.skill_state(owner).and_then(|s|s.active){self.remove_buff(active,"literal_counter_consumed");self.flush_finished_buff_native(active);}
        }
        let _=first;true
    }
    pub(crate) fn active_talent_damage_scale(&self,source:Option<Uid>,target:Uid)->Fp{
        let Some(owner)=source.filter(|&s|self.active_talent_running(s))else{return Fp::ONE;};
        let Some(p)=self.active_talent_plan(owner).filter(|p|p.kind==Kind::ArmorStacks)else{return Fp::ONE;};
        let hp=self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp);
        let fraction=(p.t("min_hp_ratio")-hp).div(p.t("min_hp_ratio")-p.t("max_hp_ratio")).max(Fp::ZERO).min(Fp::ONE);
        Fp::ONE+p.t("min_add_on_scale")+(p.t("max_add_on_scale")-p.t("min_add_on_scale")).mul(fraction)
    }
    pub(crate) fn active_talent_double_proc_running(&self,o:Uid)->bool{self.active_talent_running(o)&&self.active_talent_plan(o).is_some_and(|p|p.kind==Kind::DoubleProc)}
    pub(crate) fn tick_active_talent(&mut self){
        let owners:Vec<_>=self.active_talent_runtime.states.keys().copied().collect();
        for owner in owners{
            if !self.active_talent_running(owner){continue;}
            let Some(p)=self.active_talent_plan(owner)else{continue;};
            if p.kind!=Kind::Aura{continue;}
            let mut held=std::mem::take(&mut self.active_talent_runtime.states.get_mut(&owner).unwrap().held);
            let wanted:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]
                &&self.world.unit_meta[t as usize].actual_character&&self.world.unit_meta[t as usize].token_host.is_none()&&self.passes_masks(t,(0,1<<2))).collect();
            let stale:Vec<_>=held.keys().copied().filter(|t|!wanted.contains(t)).collect();
            for t in stale{self.remove_buff(held.remove(&t).unwrap(),"literal_talent_aura_leave");}
            for t in wanted{
                let existing=self.buffs.by_owner[t as usize].iter().filter(|&&b|{let i=&self.buffs.insts[b as usize];!i.finished&&i.enabled&&i.source==Some(owner)&&self.buffs.spec_of(b).source_kind==SourceKind::Talent})
                    .flat_map(|&b|self.buffs.spec_of(b).mods.iter()).filter(|(a,f,_)|*a==Attr::Atk&&*f==FormulaItem::Multiplier).fold(Fp::ZERO,|s,(_,_,v)|s+*v);
                let delta=p.t("atk").mul(p.v("talent_scale"))-existing;
                if held.get(&t).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==vec![(Attr::Atk,FormulaItem::Multiplier,delta)]){continue;}
                if let Some(b)=held.remove(&t){self.remove_buff(b,"literal_talent_aura_refresh");}
                let spec=self.buffs.register(BuffSpec::simple("literal_first_talent_aura",SourceKind::Skill,None,vec![(Attr::Atk,FormulaItem::Multiplier,delta)]));
                if let Some(b)=self.add_buff(spec,t,Some(owner)){held.insert(t,b);}
            }
            self.active_talent_runtime.states.get_mut(&owner).unwrap().held=held;
        }
        let mut armor=std::mem::take(&mut self.active_talent_runtime.armor);
        armor.retain(|&(o,t),a|self.active_talent_running(o)&&self.world.alive[t as usize]&&a.end>self.play_time);
        for (&(owner,target),a) in &armor{
            let p=self.active_talent_plan(owner).unwrap();
            if a.count>=p.t("attack@s2_limited_stack_cnt").floor_int() as u32{self.literal_cc_status(owner,target,"sluggish",self.dt+self.dt);}
        }
        self.active_talent_runtime.armor=armor;
    }
    pub(super) fn finish_active_talent(&mut self,owner:Uid,why:&str){
        if let Some(state)=self.active_talent_runtime.states.remove(&owner){for(_,b)in state.held{self.remove_buff(b,"literal_talent_skill_end");}}
        let keys:Vec<_>=self.active_talent_runtime.armor.keys().copied().filter(|(o,_)|*o==owner).collect();
        for key in keys{let a=self.active_talent_runtime.armor.remove(&key).unwrap();self.remove_buff(a.buff,"literal_armor_skill_end");}
        if matches!(why,"owner_dead"|"retreat"|"fake_death"){self.active_talent_runtime.charges.remove(&owner);}
    }
}
