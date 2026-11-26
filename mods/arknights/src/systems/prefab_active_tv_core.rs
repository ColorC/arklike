//! [STUB ActiveBuffAbility] Literal charge, energy and aura lifecycle using ordinary hosts.
use crate::{attributes::{Attr, FormulaItem}, battle::Battle, buff::{BuffSpec, SourceKind}, data::DamageType,
    event::Sink, fp::Fp, prefab_active_tv_core::{Kind, Plan}, world::Uid};
use std::collections::BTreeMap;
#[derive(Default)] pub(crate) struct Runtime { states: BTreeMap<Uid, State>, dots: BTreeMap<(Uid,Uid), Dot> }
#[derive(Default)] struct State { charged: bool, energy: u32, stacks: u32, stack_buff: Option<u32>, trait_buff: Option<u32>, idle_since: Fp, ramp: Fp }
struct Dot { count: u32, next: Fp, end: Fp }
impl<S: Sink> Battle<S> {
    fn tv_core_plan(&self, owner: Uid) -> Option<Plan> {
        self.world.op.get(owner as usize)?.as_ref()?.skill.as_ref()?;
        self.active_tv_plan(owner)?.tv_core.clone()
    }
    fn tv_core_active(&self, owner: Uid) -> bool { self.skill_state(owner).is_some_and(|s| s.active.is_some()) }
    pub(crate) fn prepare_tv_core(&mut self, owner: Uid) {
        let Some(p) = self.tv_core_plan(owner).filter(|p| p.kind == Kind::ChargedTargets) else { return; };
        let s = self.skill_state(owner).unwrap();
        let cost = self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        let charged = s.sp + cost.mul(Fp::from_int(s.charges as i64)) >= cost.mul(Fp::from_int(2));
        let state = self.tv_core_runtime.states.entry(owner).or_insert_with(|| State { idle_since: self.play_time, ..Default::default() }); state.charged = charged;
        if charged { self.crowd_charged.insert(owner); } else { self.crowd_charged.remove(&owner); }
        let _ = p;
    }
    pub(super) fn tv_core_cast(&mut self, owner: Uid, p: &Plan) {
        self.tv_core_runtime.states.entry(owner).or_insert_with(|| State { idle_since: self.play_time, ..Default::default() }).stacks = 0;
        if p.kind == Kind::ChargedTargets {
            let charged = self.tv_core_runtime.states[&owner].charged;
            self.crowd_charged.remove(&owner);
            let duration = if charged { p.v("enhance_duration") } else { p.duration };
            if let Some(id) = self.skill_state(owner).and_then(|s| s.active) { self.buffs.insts[id as usize].remaining = Some(duration); }
            self.tv_core_trait(owner, p);
        }
    }
    fn tv_core_replace(&mut self, owner: Uid, old: Option<u32>, key: &str, mods: Vec<(Attr,FormulaItem,Fp)>) -> Option<u32> {
        self.tv_core_replace_bound(owner, old, key, mods, None)
    }
    fn tv_core_replace_bound(&mut self, owner: Uid, old: Option<u32>, key: &str, mods: Vec<(Attr,FormulaItem,Fp)>, binding: Option<crate::evidence::EffectBinding>) -> Option<u32> {
        if old.is_some_and(|b| !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods) { return old; }
        if let Some(b) = old { self.remove_buff(b, "literal_tv_core_refresh"); }
        let mut spec = BuffSpec::simple(key, SourceKind::Skill, None, mods);
        spec.evidence = binding;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, owner, Some(owner))
    }
    fn tv_core_trait(&mut self, owner: Uid, p: &Plan) {
        if p.kind == Kind::Fragile { return; }
        let active = self.tv_core_active(owner);
        let s = self.tv_core_runtime.states.get_mut(&owner).unwrap();
        let mods = if p.kind == Kind::ChargedTargets {
            if !active {
                // The description gives only the maximum and time; use a linear ramp.
                s.ramp = p.tr("atk").mul((self.play_time-s.idle_since).div(p.tr("max_stack_cnt")).max(Fp::ZERO).min(Fp::ONE));
            }
            vec![(Attr::Atk,FormulaItem::Multiplier,s.ramp), (Attr::BlockCnt,FormulaItem::FinalScaler,if active { Fp::ONE } else { Fp::ZERO })]
        } else {
            let transposed = s.energy >= p.tr("merge_cnt").floor_int() as u32;
            vec![(Attr::Atk,FormulaItem::Multiplier,if transposed { p.ta(0,"atk") } else { Fp::ZERO }),
                (Attr::AttackSpeed,FormulaItem::Addition,if transposed { Fp::ZERO } else { p.ta(0,"attack_speed") })]
        };
        let old = s.trait_buff.take();
        let transposed = p.kind == Kind::StoredStacks && s.energy >= p.tr("merge_cnt").floor_int() as u32;
        let binding = if p.kind == Kind::StoredStacks { self.energy_attribute_binding(owner, transposed) } else { None };
        let b = self.tv_core_replace_bound(owner,old,"literal_tv_core_trait",mods,binding);
        self.tv_core_runtime.states.get_mut(&owner).unwrap().trait_buff = b;
    }
    fn tv_core_stack(&mut self, owner: Uid, p: &Plan, count: u32) {
        if !self.tv_core_active(owner) { return; }
        let s = self.tv_core_runtime.states.get_mut(&owner).unwrap();
        s.stacks = (s.stacks+count).min(p.v("attack@veen_s_2_buff[stack].max_stack_cnt").floor_int() as u32);
        let n = Fp::from_int(s.stacks as i64); let old = s.stack_buff.take();
        let mods = vec![(Attr::Atk,FormulaItem::Multiplier,p.v("attack@veen_s_2_buff[stack].atk").mul(n)),
            (Attr::AttackSpeed,FormulaItem::Addition,p.v("attack@veen_s_2_buff[stack].attack_speed").mul(n))];
        let b = self.tv_core_replace(owner,old,"literal_tv_energy_stacks",mods);
        self.tv_core_runtime.states.get_mut(&owner).unwrap().stack_buff = b;
    }
    fn tv_core_energy_hit(&mut self, owner: Uid, target: Uid, p: &Plan, count: u32, recover: bool) {
        self.active_attack_deliver(owner,target,1,Fp::from_int(count as i64),DamageType::Magical,recover);
        self.tv_core_stack(owner,p,count);
        if p.talents.len()>1 {
            let dot = self.tv_core_runtime.dots.entry((owner,target)).or_insert(Dot { count: 0, next: self.play_time+Fp::ONE, end: self.play_time });
            dot.count = (dot.count+count).min(p.ta(1,"attack@max_stack_cnt").floor_int() as u32);
            dot.end = self.play_time+p.ta(1,"attack@duration");
        }
    }
    pub(super) fn tv_core_attack(&mut self, owner: Uid, p: &Plan) -> bool {
        if p.kind == Kind::Fragile { return false; }
        self.tv_core_runtime.states.entry(owner).or_insert_with(|| State { idle_since: self.play_time, ..Default::default() });
        let mut targets = self.select_operator_targets(owner,usize::MAX);
        if p.kind == Kind::StoredStacks && p.talents.len()>1 {
            targets.retain(|&t| !self.tv_core_runtime.dots.get(&(owner,t)).is_some_and(|d| d.end>self.play_time));
        }
        let Some(&first) = targets.first() else {
            if p.kind == Kind::StoredStacks {
                let s = self.tv_core_runtime.states.get_mut(&owner).unwrap();
                s.energy = (s.energy+1).min(p.tr("times").floor_int() as u32);
                self.world.attack[owner as usize].as_mut().unwrap().timer.next(); self.tv_core_trait(owner,p);
            }
            return true;
        };
        self.world.op_cast[owner as usize] = None;
        self.world.op_state[owner as usize] = super::combat::OP_IDLE;
        self.world.attack[owner as usize].as_mut().unwrap().timer.next();
        if p.kind == Kind::ChargedTargets {
            let charged = self.tv_core_runtime.states[&owner].charged;
            let cap = if charged { p.v("attack@plus_max_target").floor_int() as usize } else { 2 };
            let scale = p.v(if charged { "attack@plus_atk_scale" } else { "attack@atk_scale" });
            for (i,t) in targets.into_iter().take(cap).enumerate() { self.active_attack_deliver(owner,t,1,scale,DamageType::Physical,i==0); }
        } else {
            self.tv_core_energy_hit(owner,first,p,1,true);
            let mut energy = std::mem::take(&mut self.tv_core_runtime.states.get_mut(&owner).unwrap().energy);
            let merge = p.tr("merge_cnt").floor_int() as u32;
            while energy>0 && self.world.alive[first as usize] {
                let n = if energy>=merge { merge } else { 1 }; energy-=n;
                self.tv_core_energy_hit(owner,first,p,n,false);
            }
            self.tv_core_trait(owner,p);
        }
        true
    }
    pub(crate) fn tv_core_idle_attack(&mut self, owner: Uid) -> bool {
        let Some(p) = self.tv_core_plan(owner) else { return false; };
        if self.tv_core_active(owner) { return false; }
        if p.kind == Kind::ChargedTargets { return true; }
        if p.kind != Kind::StoredStacks { return false; }
        if self.normal_attack_ready(owner,false,false) { self.tv_core_attack(owner,&p); }
        true
    }
    pub(crate) fn tick_tv_core(&mut self) {
        for owner in self.live_ops.clone() {
            let Some(p) = self.tv_core_plan(owner) else { continue; };
            self.tv_core_runtime.states.entry(owner).or_insert_with(|| State { idle_since: self.play_time, ..Default::default() });
            self.tv_core_trait(owner,&p);
        }
        let mut dots = std::mem::take(&mut self.tv_core_runtime.dots);
        for (&(o,t),d) in &mut dots {
            if !self.world.alive[t as usize] { continue; }
            let Some(p) = self.tv_core_plan(o) else { continue; };
            while self.play_time>=d.next && d.next<=d.end {
                d.next+=Fp::ONE;
                self.deal_damage(o,t,p.ta(1,"attack@value").mul(Fp::from_int(d.count as i64)),DamageType::Magical,Fp::ZERO,Fp::ZERO);
            }
        }
        dots.retain(|&(_,t),d| self.world.alive[t as usize] && d.end>self.play_time);
        self.tv_core_runtime.dots = dots;
    }
    pub(crate) fn tv_core_taken_scale(&self, target: Uid) -> Fp {
        let mut scale = Fp::ONE;
        for &owner in &self.live_ops {
            let Some(p) = self.tv_core_plan(owner).filter(|p| p.kind==Kind::Fragile) else { continue; };
            if self.world.alive[owner as usize] && self.world.side[target as usize]!=self.world.side[owner as usize]
                && self.active_extra_scope(owner,target) && self.world.hp[target as usize]<self.world.stats[target as usize].max_hp.mul(p.ta(0,"hp_ratio")) {
                scale = scale.max(Fp::ONE+(p.ta(0,"damage_scale")-Fp::ONE).mul(if self.tv_core_active(owner) { p.v("scale_delta_to_one") } else { Fp::ONE }));
            }
        }
        scale
    }
    pub(super) fn tv_core_finish(&mut self, owner: Uid, why: &str) {
        if let Some(s) = self.tv_core_runtime.states.get_mut(&owner) {
            let stack = s.stack_buff.take(); let trait_buff = s.trait_buff.take();
            s.stacks=0; s.idle_since=self.play_time; s.ramp=Fp::ZERO;
            if let Some(b)=stack { self.remove_buff(b,"literal_tv_stack_end"); }
            if let Some(b)=trait_buff { self.remove_buff(b,"literal_tv_trait_reset"); }
        }
        if matches!(why,"owner_dead"|"retreat"|"withdraw"|"fake_death") { self.tv_core_runtime.states.remove(&owner); }
    }
}

impl<S:Sink> Battle<S>{pub(crate) fn tv_core_energy_count(&self,o:Uid)->Option<u32>{let p=self.tv_core_plan(o)?;if p.kind!=Kind::StoredStacks{return None;}Some(self.tv_core_runtime.states.get(&o).map_or(0,|s|s.energy))}}
