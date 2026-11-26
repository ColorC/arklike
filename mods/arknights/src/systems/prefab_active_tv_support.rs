//! [STUB ActiveBuffAbility] Healing and dodge use ordinary settlement;
//! periodic recovery and reveal restore at their natural skill lifetime.
use crate::{battle::Battle, buff::{BuffSpec, SourceKind}, data::DamageType, event::Sink,
    fp::Fp, prefab_active_tv_support::{Kind, Plan}, world::{Uid, World}};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)] pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    reveals: BTreeMap<Uid, (u32, u32)>,
}
struct State { next: Fp, end: Fp, motion: Option<i32> }
impl<S: Sink> Battle<S> {
    fn tv_support_plan(&self, owner: Uid) -> Option<Plan> {
        self.world.op.get(owner as usize)?.as_ref()?.skill.as_ref()?;
        self.active_tv_plan(owner)?.tv_support.clone()
    }
    fn tv_support_running(&self, owner: Uid) -> bool {
        self.world.alive[owner as usize] && self.skill_state(owner).is_some_and(|s| s.active.is_some())
    }
    pub(super) fn tv_support_cast(&mut self, owner: Uid, p: &Plan) {
        let air = matches!(p.kind, Kind::RandomAirHeal | Kind::SplashAirHeal);
        let motion = air.then_some(self.world.motion[owner as usize].mode);
        self.tv_support_runtime.states.insert(owner, State { next: self.play_time + Fp::ONE, end: self.play_time + p.duration, motion });
        if air { self.change_motion_mode(owner, 1, false); }
        self.tick_tv_support();
    }
    fn tv_support_allies(&self, owner: Uid, scoped: bool) -> Vec<Uid> {
        let mut targets: Vec<_> = self.live_ops.iter().copied().filter(|&t|
            self.world.alive[t as usize] && self.world.side[t as usize] == self.world.side[owner as usize]
            && (!scoped || self.active_extra_scope(owner, t))
            && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
            && (t == owner || self.world.abnormal[t as usize] & (crate::buff::ABN_HEAL_FREE | crate::buff::ABN_ALLY_TARGET_FREE) == 0)
        ).collect();
        // Prose leaves deterministic heal priorities unspecified: lowest HP
        // percentage then stable UID, except the expressly random heal.
        targets.sort_by_key(|&t| (self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp), t));
        targets
    }
    pub(super) fn tv_support_attack(&mut self, owner: Uid, p: &Plan) -> bool {
        if p.kind == Kind::ElementRecovery { return false; }
        let mut targets = self.tv_support_allies(owner, true);
        if targets.is_empty() { return true; }
        let u = owner as usize;
        let atk = self.world.stats[u].atk;
        if p.kind == Kind::RandomAirHeal {
            let t = targets[self.roll_index(targets.len())];
            self.heal(owner, t, atk.mul(p.v("attack@heal_scale")));
        } else if p.kind == Kind::SplashAirHeal {
            let mut selected = vec![targets[0]];
            if let Some(t) = targets.iter().copied().find(|&t| !selected.contains(&t)
                && self.world.motion[t as usize].mode == 1 && self.world.unit_meta[t as usize].actual_character
                && self.world.unit_meta[t as usize].token_host.is_none()) { selected.push(t); }
            for t in selected {
                self.heal(owner, t, atk.mul(p.v("attack@heal_scale")));
                let centre = self.world.pos[t as usize];
                // The prose says surrounding units without a radius. Assume
                // the adjacent eight cells plus the centre, excluding recipient.
                let c = World::cell_of(centre);
                let splash: Vec<_> = self.tv_support_allies(owner, false).into_iter().filter(|&a| {
                    let d = World::cell_of(self.world.pos[a as usize]);
                    a != t && (c.row - d.row).abs() <= 1 && (c.col - d.col).abs() <= 1
                }).take(p.v("attack@splash_num").floor_int().max(0) as usize).collect();
                for a in splash { self.heal(owner, a, atk.mul(p.v("attack@heal_scale_2"))); }
            }
        } else if p.kind == Kind::DodgeReveal {
            self.heal(owner, targets[0], atk.mul(self.support_trait(owner).map_or(p.trait_["heal_scale"],|t|t.value)));
        } else if p.kind == Kind::ChainHeal {
            let active = self.tv_support_running(owner);
            let mut remaining = p.trait_["attack@chain.max_target"].floor_int()
                + if active { p.v("attack@chain.extra_value").floor_int() } else { 0 };
            let mut previous = targets.remove(0);
            targets = self.tv_support_allies(owner, false);
            let mut visited = BTreeSet::new();
            let mut scale = Fp::ONE;
            while remaining > 0 {
                visited.insert(previous);
                let special = previous == owner && p.talent.contains_key("attack@chain.atk_scale_2");
                self.heal(owner, previous, atk.mul(scale).mul(if special { p.talent["attack@chain.atk_scale_2"] } else { Fp::ONE }));
                // The first talent grants one extra non-decaying jump when the
                // chain reaches its own caster; distinct recipients prevent loops.
                if !special { remaining -= 1; scale = scale.mul(p.trait_["attack@chain.atk_scale"]); }
                if remaining <= 0 { break; }
                let cell = World::cell_of(self.world.pos[previous as usize]);
                let next = targets.iter().copied().find(|&t| !visited.contains(&t) && {
                    let c = World::cell_of(self.world.pos[t as usize]); p.jump_grids.contains(&(c.row - cell.row, c.col - cell.col))
                });
                let Some(t) = next else { break; }; previous = t;
            }
        }
        self.world.op_cast[u] = None;
        self.world.op_state[u] = super::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        true
    }
    pub(crate) fn tv_support_chain_attack(&mut self, owner: Uid) -> bool {
        let Some(p) = self.tv_support_plan(owner).filter(|p| p.kind == Kind::ChainHeal) else { return false; };
        if !self.normal_attack_ready(owner, false, false) { return true; }
        self.tv_support_attack(owner, &p)
    }
    pub(crate) fn tv_support_evade(&mut self, target: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) { return false; }
        let mut probability = Fp::ZERO;
        for owner in self.live_ops.clone() {
            if !self.tv_support_running(owner) || self.world.side[owner as usize] != self.world.side[target as usize] || !self.active_extra_scope(owner, target) { continue; }
            if let Some(p) = self.tv_support_plan(owner).filter(|p| p.kind == Kind::DodgeReveal) { probability = probability.max(p.v("attack@prob")); }
        }
        probability > Fp::ZERO && self.active_extra_roll(probability)
    }
    fn tv_support_element_tick(&mut self, owner: Uid, p: &Plan) {
        let Some(s) = self.tv_support_runtime.states.get_mut(&owner) else { return; };
        let mut count = 0;
        while s.next <= self.play_time && s.next <= s.end { count += 1; s.next += Fp::ONE; }
        for _ in 0..count { self.healing_element(owner, owner, p.v("ep_heal")); }
    }
    pub(crate) fn tick_tv_support(&mut self) {
        let owners: Vec<_> = self.tv_support_runtime.states.keys().copied().collect();
        let mut desired = BTreeMap::new();
        for owner in owners {
            if !self.tv_support_running(owner) { continue; }
            let Some(p) = self.tv_support_plan(owner) else { continue; };
            if p.kind == Kind::ElementRecovery { self.tv_support_element_tick(owner, &p); }
            if p.kind == Kind::DodgeReveal {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize] && self.target_side_matches(owner, t, 2) && self.active_extra_scope(owner, t) { desired.entry(t).or_insert(owner); }
                }
            }
        }
        let stale: Vec<_> = self.tv_support_runtime.reveals.keys().copied().filter(|t| !desired.contains_key(t)).collect();
        for t in stale {
            let (id, original) = self.tv_support_runtime.reveals.remove(&t).unwrap();
            self.world.state_abn[t as usize] |= original;
            self.remove_buff(id, "literal_reveal_left");
            let pre = self.world.attrs[t as usize]; self.recompute_attrs(t, &pre);
        }
        for (t, owner) in desired {
            if self.tv_support_runtime.reveals.contains_key(&t) { continue; }
            let original = self.world.state_abn[t as usize] & crate::buff::ABN_INVISIBLE;
            self.world.state_abn[t as usize] &= !crate::buff::ABN_INVISIBLE;
            let mut spec = BuffSpec::simple("literal_dodge_aura_reveal", SourceKind::Skill, None, vec![]);
            spec.abnormal_immune = crate::buff::ABN_INVISIBLE;
            spec.native_abnormal_immune = Ok(1i64 << 9); // [STUB Reveal] 范围内隐匿失效。
            let spec = self.buffs.register(spec);
            if let Some(id) = self.add_buff(spec, t, Some(owner)) { self.tv_support_runtime.reveals.insert(t, (id, original)); }
        }
    }
    pub(super) fn tv_support_finish(&mut self, owner: Uid) {
        if let Some(p) = self.tv_support_plan(owner).filter(|p| p.kind == Kind::ElementRecovery) { self.tv_support_element_tick(owner, &p); }
        if let Some(state) = self.tv_support_runtime.states.remove(&owner) {
            if let Some(mode) = state.motion { self.change_motion_mode(owner, mode, false); }
        }
        self.tick_tv_support();
    }
}
