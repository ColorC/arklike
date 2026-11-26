//! [STUB ActiveBuffAbility/Heal] Literal modes use ordinary skill Buffs,
//! attack timers and settlements, with operands from skill text/blackboards.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    healing_modes::Plan,
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) struct State {
    plan: Arc<Plan>,
    start: Fp,
    next: Fp,
    remaining: u32,
    cost_given: i64,
    held: BTreeMap<(Uid, &'static str), u32>,
    origin: Option<((Fp, Fp), Cell)>,
}
pub(crate) struct Bubble {
    pub(super) source: Uid,
    pub(super) ratio: Fp,
    pub(super) heal: Fp,
    pub(super) break_at: Option<Fp>,
    pub(super) delay: Fp,
}
impl<S: Sink> Battle<S> {
    fn healing_mode_pulse(&mut self, owner: Uid, p: &Plan) -> bool {
        let atk = self.world.stats[owner as usize].atk;
        if p.drain > Fp::ZERO {
            let u = owner as usize;
            if self.world.hp[u] <= p.drain {
                self.world.hp[u] = Fp::ONE;
                return true;
            }
            self.world.hp[u] -= p.drain;
        }
        if p.element > Fp::ZERO {
            for target in self.mode_targets(owner, usize::MAX, true) {
                self.healing_element(owner, target, atk.mul(p.element));
            }
        }
        if p.heal > Fp::ZERO && p.ordinary_extra_targets == 0 && (!self.support_kind(owner,crate::trait_support::Kind::Bard)||p.random_ally) {
            let mut targets = self.mode_targets(owner, usize::MAX, false);
            if p.random_ally && !targets.is_empty() {
                let i = (self.rng.next_f64() * targets.len() as f64) as usize;
                self.rng_rolls += 1;
                targets = vec![targets[i]];
            }
            targets.truncate(p.heal_targets);
            for target in targets {
                self.heal(owner, target, atk.mul(p.heal));
            }
        }
        let enemies = self.mode_enemy_targets(owner);
        if p.damage > Fp::ZERO && !enemies.is_empty() {
            let i = if p.random_enemy {
                self.rng_rolls += 1;
                (self.rng.next_f64() * enemies.len() as f64) as usize
            } else {
                0
            };
            self.deal_damage(
                owner,
                enemies[i],
                atk.mul(p.damage),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
        false
    }
    pub(crate) fn healing_transform_lethal(&mut self, owner: Uid, next_hp: Fp) -> Option<Fp> {
        if next_hp > Fp::ZERO
            || !self
                .healing_runtime
                .modes
                .get(&owner)
                .is_some_and(|s| s.plan.transform)
        {
            return None;
        }
        // Assumption for the prose's lethal return: end the transformed mode
        // immediately and preserve one HP in the original location.
        if let Some(active) = self.skill_state(owner).and_then(|s| s.active) {
            self.remove_buff(active, "lethal_return");
            self.flush_finished_buff_native(active);
        }
        Some(Fp::ONE)
    }
    fn healing_mode_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.healing_plan(owner)?.mode.clone()
    }
    pub(crate) fn healing_mode_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.healing_mode_plan(owner) else {
            return true;
        };
        !p.transform
            || self.live_ops.iter().any(|&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(owner)
            })
    }
    pub(crate) fn start_healing_mode(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(plan) = self.healing_mode_plan(owner) else {
            return false;
        };
        let u = owner as usize;
        let Some(s) = self.skill_state(owner) else {
            return false;
        };
        let count = self
            .healing_runtime
            .mode_uses
            .entry(s.def as usize)
            .or_default();
        *count += 1;
        let second = *count > 1;
        let active = self.add_buff(spec, owner, Some(owner));
        if let Some(s) = self.world.op[u].as_mut().and_then(|o| o.skill.as_mut()) {
            s.active = active;
        }
        if plan.second_infinite && second {
            if let Some(b) = active {
                self.buffs.insts[b as usize].remaining = None;
            }
        }
        let mut mods = plan.mods.clone();
        if plan.second_infinite && !second {
            mods.clear();
        }
        if !mods.is_empty() {
            let id = self.buffs.register(BuffSpec::simple(
                "healing_mode_attributes",
                SourceKind::Skill,
                None,
                mods,
            ));
            if let Some(b) = self.add_buff(id, owner, Some(owner)) {
                self.world.op[u].as_mut().unwrap().skill_buffs.push(b);
            }
        }
        let mut origin = None;
        if plan.transform {
            let token = self
                .live_ops
                .iter()
                .copied()
                .find(|&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(owner)
                })
                .expect("checked transform token");
            origin = Some((self.world.pos[u], self.world.op[u].as_ref().unwrap().tile));
            for enemy in self.live_hostiles() {
                if self.world.blocked_by[enemy as usize] == Some(owner) {
                    self.release_block(enemy);
                }
            }
            self.world.pos[u] = self.world.pos[token as usize];
            self.world.op[u].as_mut().unwrap().tile = World::cell_of(self.world.pos[u]);
        }
        self.world.op_cast[u] = None;
        self.rebuild_range(owner);
        self.healing_runtime.modes.insert(
            owner,
            State {
                plan: plan.clone(),
                start: self.play_time,
                next: if plan.emergency.is_some() {
                    self.play_time
                } else {
                    self.play_time + plan.pulse
                },
                remaining: plan.emergency.map_or(0, |(_, _, n)| n),
                cost_given: 0,
                held: BTreeMap::new(),
                origin,
            },
        );
        true
    }
    fn mode_targets(&self, owner: Uid, count: usize, include_full: bool) -> Vec<Uid> {
        let Some(mut p) = self.healing_plan(owner).map(|p| (*p).clone()) else {
            return vec![];
        };
        p.targets = count;
        p.below_half = false;
        p.include_full = include_full;
        p.allow_heal_free = include_full;
        self.healing_targets(owner, &p)
    }
    fn mode_contains(&self, source: Uid, target: Uid) -> bool {
        self.mode_targets(source, usize::MAX, true)
            .contains(&target)
    }
    fn mode_enemy_targets(&self, owner: Uid) -> Vec<Uid> {
        let op = self.world.op[owner as usize].as_ref().unwrap();
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                let c = World::cell_of(self.world.pos[t as usize]);
                if !self.world.alive[t as usize]
                    || c.row < 0
                    || c.col < 0
                    || c.row >= self.level.height
                    || c.col >= self.level.width
                {
                    return false;
                }
                let bit = (c.row * self.level.width + c.col) as usize;
                op.range_bits
                    .get(bit / 64)
                    .is_some_and(|b| b & (1u64 << (bit % 64)) != 0)
            })
            .collect()
    }
    pub(crate) fn tick_healing_modes(&mut self) {
        let owners: Vec<_> = self.healing_runtime.modes.keys().copied().collect();
        for owner in owners {
            let Some(mut state) = self.healing_runtime.modes.remove(&owner) else {
                continue;
            };
            if !self.world.alive[owner as usize] {
                continue;
            }
            let p = state.plan.clone();
            let atk = self.world.stats[owner as usize].atk;
            let friends = self.mode_targets(owner, usize::MAX, true);
            let mut desired = vec![];
            if p.inspire_atk > Fp::ZERO || p.inspire_def > Fp::ZERO {
                let recipients: Vec<_> = friends.iter().copied().filter(|&t| {
                    t != owner
                        && self.world.op[t as usize]
                            .as_ref()
                            .is_none_or(|o| self.ops[o.template as usize].sub_profession != "bard")
                }).collect();
                for t in recipients {
                    for (key, attr, scale) in [
                        ("inspire_atk", Attr::Atk, p.inspire_atk),
                        ("inspire_def", Attr::Def, p.inspire_def),
                    ] {
                        if scale <= Fp::ZERO {
                            continue;
                        }
                        desired.push((t, key));
                        if !state.held.contains_key(&(t, key)) {
                            let base = if attr == Attr::Def {
                                self.world.stats[owner as usize].def
                            } else {
                                atk
                            };
                            let value = base.mul(scale);
                            let mut b = BuffSpec::simple(
                                key,
                                SourceKind::Skill,
                                None,
                                vec![(attr, FormulaItem::FinalAddition, value)],
                            );
                            b.priority = value.mul(Fp::from_int(1000)).floor_int();
                            let spec = self.buffs.register(b);
                            if let Some(id) = self.add_buff(spec, t, Some(owner)) {
                                state.held.insert((t, key), id);
                            }
                        }
                    }
                }
            }
            if p.enemy_speed != Fp::ZERO {
                // AuraAbility.OnTriggerEnter2D/OnTriggerExit2D observe the
                // AutoLoadBoxRange after unit movement. Its range is the
                // active mode's grid boxes, and enemy bodies can straddle a
                // tile edge while the debuff is still applied.
                let filter = crate::component::TargetFilter {
                    same_side: false, side_any: false, motion: 3, category: 1,
                    tf: true, atf: true, selective: None,
                };
                for t in self.live_hostiles() {
                    if !self.world.alive[t as usize] || self.reborning(t)
                        || !self.passes(owner, t, filter)
                        || !self.op_ordinary_range_contains(owner, t)
                    {
                        continue;
                    }
                    desired.push((t, "healing_mode_slow"));
                    if !state.held.contains_key(&(t, "healing_mode_slow")) {
                        let id = self.buffs.register(BuffSpec::simple(
                            "healing_mode_slow",
                            SourceKind::Skill,
                            None,
                            vec![(Attr::MoveSpeed, FormulaItem::FinalScaler, Fp::ONE + p.enemy_speed)],
                        ));
                        if let Some(id) = self.add_buff(id, t, Some(owner)) {
                            state.held.insert((t, "healing_mode_slow"), id);
                        }
                    }
                }
            }
            let gone: Vec<_> = state
                .held
                .keys()
                .copied()
                .filter(|key| !desired.contains(key))
                .collect();
            for key in gone {
                if let Some(id) = state.held.remove(&key) {
                    if !self.buffs.insts[id as usize].finished {
                        self.remove_buff(id, "mode_range_exit");
                    }
                }
            }
            if p.cost > Fp::ZERO {
                let now = p
                    .cost
                    .mul(
                        (self.play_time - state.start)
                            .min(p.duration)
                            .div(p.duration),
                    )
                    .floor_int();
                if now > state.cost_given {
                    let pre = self.cost;
                    self.cost = (pre + now - state.cost_given).min(self.level.options.max_cost);
                    state.cost_given = now;
                    self.emit_cost_change(Some(owner), "healing_mode", pre, self.cost);
                }
            }
            let mut lethal = false;
            if let Some((threshold, scale, _)) = p.emergency {
                if self.play_time >= state.next {
                    let targets = self.mode_targets(owner, usize::MAX, false);
                    if let Some(target) = targets.into_iter().find(|&t| {
                        self.world.hp[t as usize]
                            < self.world.stats[t as usize].max_hp.mul(threshold)
                    }) {
                        self.heal(owner, target, atk.mul(scale));
                        state.remaining -= 1;
                        state.next = self.play_time + p.pulse;
                    }
                }
            } else if p.pulse > Fp::ZERO {
                while crate::nodes::Cmp::Ge.test_source(self.play_time, state.next, true) {
                    lethal |= self.healing_mode_pulse(owner, &p);
                    if lethal {
                        break;
                    }
                    state.next += p.pulse;
                }
            }
            let finish = lethal || (p.emergency.is_some() && state.remaining == 0);
            self.healing_runtime.modes.insert(owner, state);
            if finish {
                if let Some(active) = self.skill_state(owner).and_then(|s| s.active) {
                    self.remove_buff(
                        active,
                        if lethal {
                            "lethal_return"
                        } else {
                            "heal_triggers_exhausted"
                        },
                    );
                    self.flush_finished_buff_native(active);
                }
            }
        }
        let bubbles = std::mem::take(&mut self.healing_runtime.bubbles);
        let mut popped=Vec::new();
        for (target, b) in bubbles {
            if !self.world.alive[target as usize] {
                continue;
            }
            if b.break_at.is_some_and(|end| self.play_time >= end) {
                popped.push((b.source,target,b.ratio,b.heal,b.delay));
                self.heal(
                    b.source,
                    target,
                    self.world.stats[b.source as usize].atk.mul(b.heal),
                );
            } else {
                self.healing_runtime.bubbles.insert(target, b);
            }
        }
        for(owner,target,ratio,heal,delay)in popped{self.target_tokens_bubble_broken(owner,target,ratio,heal,delay);self.equipment_wave48_b_bubble_break(owner,target);}
    }
    pub(crate) fn finish_healing_mode(&mut self, owner: Uid, reason: &str) {
        let Some(mut state) = self.healing_runtime.modes.remove(&owner) else {
            return;
        };
        if reason == "time_up" && state.plan.pulse > Fp::ZERO && state.plan.emergency.is_none() {
            while crate::nodes::Cmp::Le.test_source(
                state.next,
                state.start + state.plan.duration,
                true,
            ) {
                self.healing_mode_pulse(owner, &state.plan);
                state.next += state.plan.pulse;
            }
        }
        for (_, id) in state.held {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "healing_mode_end");
            }
        }
        if let Some((pos, tile)) = state.origin {
            self.world.pos[owner as usize] = pos;
            self.world.op[owner as usize].as_mut().unwrap().tile = tile;
            self.rebuild_range(owner);
        }
        self.healing_runtime
            .bubbles
            .retain(|_, b| b.source != owner);
        if state.plan.cost > Fp::ZERO && reason == "time_up" {
            let pre = self.cost;
            self.cost = (pre + state.plan.cost.floor_int() - state.cost_given)
                .min(self.level.options.max_cost);
            if pre != self.cost {
                self.emit_cost_change(Some(owner), "healing_mode", pre, self.cost);
            }
        }
    }
    pub(crate) fn healing_operator_mode(&mut self, owner: Uid) -> bool {
        let Some(p) = self
            .healing_runtime
            .modes
            .get(&owner)
            .map(|s| s.plan.clone())
        else {
            return false;
        };
        if p.block_attacks {
            self.op_cooldown_tick(owner);
            return true;
        }
        if !p.transform
            && p.ordinary_extra_targets == 0
            && !p.only_below_half
            && p.magic_on_attack == Fp::ZERO
            && p.heal_burst.is_none()
        {
            return false;
        }
        let u = owner as usize;
        if !self.normal_attack_ready(owner, false, false) {
            self.op_cooldown_tick(owner);
            return true;
        }
        let mut targets = if p.magic_on_attack > Fp::ZERO {
            self.select_operator_target(owner)
                .map(|t| vec![t.0])
                .unwrap_or_default()
        } else if p.transform {
            self.live_hostiles().iter()
                .copied()
                .filter(|&e| {
                    self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(owner)
                })
                .collect()
        } else {
            self.mode_targets(owner, self.support_trait(owner).filter(|trait_plan|trait_plan.kind==crate::trait_support::Kind::Blessing).map_or(1,|trait_plan|trait_plan.targets) + p.ordinary_extra_targets, false)
        };
        if p.only_below_half {
            targets.retain(|&t| {
                self.world.hp[t as usize].mul(Fp::from_int(2)) < self.world.stats[t as usize].max_hp
            });
        }
        if targets.is_empty() {
            self.op_cooldown_tick(owner);
            return true;
        }
        let atk = self.world.stats[u].atk;
        self.world.attack[u].as_mut().unwrap().timer.next();
        for &target in &targets {
            if p.magic_on_attack > Fp::ZERO {
                self.deal_damage(owner, target, atk, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                self.healing_mode_after_attack(owner, target);
            } else if p.transform {
                self.deal_damage(owner, target, atk, DamageType::True, Fp::ZERO, Fp::ZERO);
            } else {
                self.heal(
                    owner,
                    target,
                    atk.mul(if p.heal > Fp::ZERO { p.heal } else { Fp::ONE }),
                );
                if p.element > Fp::ZERO {
                    self.healing_element(owner, target, atk.mul(Fp::from_data(0.5)));
                }
            }
        }
        if p.self_heal > Fp::ZERO {
            self.heal(owner, owner, atk.mul(p.self_heal));
        }
        if p.bubbles > 0 {
            for target in self.mode_targets(owner, p.bubbles, true) {
                self.healing_runtime
                    .bubbles
                    .entry(target)
                    .or_insert(Bubble {
                        source: owner,
                        ratio: p.bubble_resistance,
                        heal: p.bubble_heal,
                        break_at: None,
                        delay: p.bubble_delay,
                    });
            }
        }
        self.gain_sp(owner, 2);
        true
    }
    pub(crate) fn healing_mode_after_attack(&mut self, owner: Uid, target: Uid) {
        let Some(p) = self
            .healing_runtime
            .modes
            .get(&owner)
            .map(|s| s.plan.clone())
        else {
            return;
        };
        let atk = self.world.stats[owner as usize].atk;
        if p.magic_on_attack > Fp::ZERO && self.world.alive[target as usize] {
            self.deal_damage(
                owner,
                target,
                atk.mul(p.magic_on_attack),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
        if p.other_heal_on_attack > Fp::ZERO {
            if let Some(target) = self
                .mode_targets(owner, usize::MAX, false)
                .into_iter()
                .find(|&t| t != owner)
            {
                self.heal(owner, target, atk.mul(p.other_heal_on_attack));
            }
        }
    }
    pub(crate) fn healing_mode_damage_scale(
        &self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
    ) -> Fp {
        let mut scale = Fp::ONE;
        for (&owner, state) in &self.healing_runtime.modes {
            if !self.world.alive[owner as usize] {
                continue;
            }
            if state.plan.vulnerability > Fp::ZERO
                && dtype == DamageType::Magical
                && state.held.get(&(target, "healing_mode_slow")).is_some_and(|&buff| {
                    let instance = &self.buffs.insts[buff as usize];
                    instance.enabled && !instance.finished
                })
            {
                scale = scale.mul(state.plan.vulnerability);
            }
            if dtype != DamageType::True
                && state.plan.air_protect > Fp::ZERO
                && source.is_some_and(|s| self.world.enemy[s as usize].is_some_and(|e| e.flying))
                && self.mode_contains(owner, target)
            {
                scale = scale.mul(Fp::ONE - state.plan.air_protect);
            }
        }
        if dtype != DamageType::True {
            if let Some(b) = self.healing_runtime.bubbles.get(&target) {
                scale = scale.mul(Fp::ONE - b.ratio);
            }
        }
        scale
    }
    pub(crate) fn healing_mode_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        damage: Fp,
    ) {
        if damage <= Fp::ZERO || !self.world.alive[target as usize] || self.world.hp[target as usize] <= Fp::ZERO {
            return;
        }
        if source.is_some_and(|s| self.world.side[s as usize] != self.world.side[target as usize]) {
            if let Some(b) = self.healing_runtime.bubbles.get_mut(&target) {
                if b.break_at.is_none() {
                    b.break_at = Some(self.play_time + b.delay);
                }
            }
        }
        let healers: Vec<_> = self
            .healing_runtime
            .modes
            .iter()
            .filter_map(|(&owner, state)| {
                (state.plan.fixed_on_damage > Fp::ZERO && self.mode_contains(owner, target))
                    .then_some((owner, state.plan.fixed_on_damage))
            })
            .collect();
        for (owner, amount) in healers {
            self.heal(owner, target, amount);
        }
    }
    pub(crate) fn healing_mode_after_heal(&mut self, owner: Uid, target: Uid, amount: Fp) {
        let Some((scale, count, radius)) = self
            .healing_runtime
            .modes
            .get(&owner)
            .and_then(|s| s.plan.heal_burst)
        else {
            return;
        };
        let mut enemies: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize]
                    && crate::route::distance(
                        self.world.pos[e as usize],
                        self.world.pos[target as usize],
                    ) <= radius
            })
            .collect();
        // "对其周围N名敌人": the nearest enemies around the healed unit, not
        // the lowest uids (uid only breaks distance ties).
        let centre = self.world.pos[target as usize];
        enemies.sort_by_key(|&e| (crate::route::distance(self.world.pos[e as usize], centre), e));
        enemies.truncate(count);
        for enemy in enemies {
            self.deal_damage(
                owner,
                enemy,
                amount.mul(scale),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
}
