//! [STUB ActiveBuffAbility] Compound callbacks use the shared damage, Heal,
//! status, summon-card, Buff and skill-end paths.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_active_extra::{Kind, Plan},
    world::Uid,
};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    dots: Vec<Dot>,
    devices: Vec<Device>,
}
#[derive(Default)]
struct State {
    shield: u32,
    next: Fp,
    last: Option<Uid>,
    stacks: u32,
    held: Vec<u32>,
    landings: BTreeMap<Uid, (bool, Fp)>,
}
struct Device {
    owner: Uid,
    target: Uid,
    marker: u32,
}
struct Dot {
    source: Uid,
    target: Uid,
    next: Fp,
    end: Fp,
    scale: Fp,
}
impl<S: Sink> Battle<S> {
    pub(super) fn active_extra_plan(&self, owner: Uid) -> Option<Plan> {
        self.active_buff_text_plan(owner)?.extra.clone()
    }
    pub(super) fn active_extra_roll(&mut self, p: Fp) -> bool {
        self.rng_rolls += 1;
        self.rng.next_f64() < p.to_f64()
    }
    pub(super) fn active_extra_scope(&self, owner: Uid, target: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let c = crate::world::World::cell_of(self.world.pos[target as usize]);
        c.col >= 0
            && c.row >= 0
            && c.col < self.level.width
            && c.row < self.level.height
            && op
                .range_bits
                .get((c.row * self.level.width + c.col) as usize / 64)
                .is_some_and(|b| b & (1u64 << ((c.row * self.level.width + c.col) % 64)) != 0)
    }
    pub(super) fn active_extra_cast(&mut self, owner: Uid, p: &Plan) {
        let mut state = State {
            next: self.play_time + Fp::ONE,
            ..Default::default()
        };
        if matches!(p.kind, Kind::MagicShield | Kind::SacrificeShield) {
            state.shield = 1;
        }
        if p.kind == Kind::SacrificeShield {
            self.world.hp[owner as usize] = self.world.hp[owner as usize]
                .mul(Fp::ONE - p.v("hp_ratio"))
                .max(Fp::ONE);
        }
        if p.kind == Kind::SplashBurst {
            for t in self.multi_target_enemies(owner, false) {
                self.deal_damage(
                    owner,
                    t,
                    self.world.stats[owner as usize]
                        .atk
                        .mul(p.v("atk_scale_aoe")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        self.active_buff_text_runtime.states.insert(owner, state);
        self.tick_active_buff_extra();
    }
    pub(super) fn active_extra_targets(&self, owner: Uid, p: &Plan) -> Vec<Uid> {
        let mut list: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[owner as usize]
                    && (t==owner || self.world.abnormal[t as usize]&crate::buff::ABN_HEAL_FREE==0)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE == 0
                    && (p.kind == Kind::ElementVolley || self.active_extra_scope(owner, t))
                    && (self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                        || p.kind == Kind::ElementVolley
                            && self.world.element[t as usize]
                                .bar
                                .iter()
                                .any(|x| *x > Fp::ZERO))
            })
            .collect();
        list.sort_by_key(|&t| {
            (
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                t,
            )
        });
        list
    }
    pub(super) fn active_extra_attack(
        &mut self,
        owner: Uid,
        p: &Plan,
        mut targets: Vec<Uid>,
        base_times: u32,
        base_scale: Fp,
    ) -> bool {
        let u = owner as usize;
        if p.heals() {
            let mut candidates = self.active_extra_targets(owner, p);
            let count = if p.kind == Kind::ElementVolley {
                5
            } else {
                p.v("attack@max_target").floor_int().max(1) as usize
            };
            if candidates.is_empty() {
                return false;
            }
            let selected: Vec<_> = (0..count)
                .map(|i| candidates[i % candidates.len()])
                .collect();
            for target in selected {
                let mut scale = if p.kind == Kind::ElementVolley {
                    p.v("attack@heal_scale")
                } else {
                    Fp::ONE
                };
                if p.kind == Kind::ChainHeal
                    && self.world.hp[target as usize]
                        <= self.world.stats[target as usize]
                            .max_hp
                            .mul(p.v("hp_ratio"))
                {
                    scale = scale.mul(p.v("heal_scale"));
                }
                let amount = self.world.stats[u].atk.mul(scale);
                self.heal(owner, target, amount);
                if p.kind == Kind::ElementVolley {
                    self.healing_element(owner, target, amount);
                }
                if p.kind == Kind::HealDouble && self.active_extra_roll(p.v("attack@prob")) {
                    self.heal(owner, target, amount);
                }
                if p.kind == Kind::ChainHeal {
                    // Text permits the target itself or one adjacent ally. Prefer the most
                    // injured eligible neighbour; use the target when none is injured.
                    let extra = self
                        .active_extra_targets(owner, p)
                        .into_iter()
                        .find(|&t| {
                            t != target
                                && crate::route::distance(
                                    self.world.pos[t as usize],
                                    self.world.pos[target as usize],
                                ) <= Fp::from_data(1.01)
                        })
                        .unwrap_or(target);
                    let extra_scale = if self.world.hp[extra as usize]
                        <= self.world.stats[extra as usize].max_hp.mul(p.v("hp_ratio"))
                    {
                        p.v("heal_scale")
                    } else {
                        Fp::ONE
                    };
                    self.heal(
                        owner,
                        extra,
                        self.world.stats[u]
                            .atk
                            .mul(p.v("attack@addition_heal_scale"))
                            .mul(extra_scale),
                    );
                }
                let sp = p.t(0, "sp");
                if sp > Fp::ZERO {
                    self.node_modify_sp(target, sp, false);
                }
            }
            self.gain_sp(owner, 2);
            return true;
        }
        let times = if p.kind == Kind::ChanceDouble && self.active_extra_roll(p.v("attack@prob1")) {
            2
        } else {
            base_times
        };
        let mut scale = base_scale;
        if p.kind == Kind::TalentVolley && self.active_extra_roll(p.v("talent@prob")) {
            scale = scale.mul(p.t(0, "atk_scale"));
        }
        if p.kind == Kind::StackUndead {
            let target = targets.first().copied();
            let state = self
                .active_buff_text_runtime
                .states
                .get_mut(&owner)
                .unwrap();
            if state.last != target {
                state.last = target;
                state.stacks = 0;
            }
            state.stacks = (state.stacks + 1).min(p.v("max_atk_stack_cnt").floor_int() as u32);
            let bonus = p.v("atk_each_stack").mul(Fp::from_int(state.stacks as i64));
            // The stack bonus is an ordinary additive ATK multiplier, refreshed for
            // this target; it shares the existing skill modifier layer.
            let old = std::mem::take(&mut state.held);
            for b in old {
                self.remove_buff(b, "active_stack_refresh");
            }
            let spec = self.buffs.register(BuffSpec::simple(
                "literal_active_target_stacks",
                SourceKind::Skill,
                None,
                vec![(Attr::Atk, FormulaItem::Multiplier, bonus)],
            ));
            if let Some(b) = self.add_buff(spec, owner, Some(owner)) {
                self.active_buff_text_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .held
                    .push(b);
            }
        }
        let dtype = self.world.attack[u].unwrap().damage_type;
        if matches!(p.kind, Kind::Splash | Kind::SplashBurst) {
            let centers = targets.clone();
            targets.clear();
            for c in centers {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize]
                        && crate::route::distance(
                            self.world.pos[c as usize],
                            self.world.pos[t as usize],
                        ) <= p.v("attack@projectile_range")
                    {
                        targets.push(t);
                    }
                }
            }
            // Distinct selected splash centers each cause their own damage packet.
        }
        for t in targets {
            let high = p.kind == Kind::TalentVolley
                && self.world.hp[t as usize]
                    > self.world.stats[t as usize]
                        .max_hp
                        .mul(p.v("attack@hp_ratio"));
            for _ in 0..times {
                let pen = p.v("def_penetrate_fixed");
                self.deal_damage(
                    owner,
                    t,
                    self.world.stats[u].atk.mul(scale),
                    dtype,
                    self.attacker_pen_ratio(owner, dtype),
                    pen,
                );
                if p.kind == Kind::RootBleed {
                    self.literal_cc_status(owner, t, "root", p.v("attack@frozen_duration"));
                    if self.world.blocked_by[t as usize].is_none() {
                        self.active_buff_text_runtime
                            .dots
                            .retain(|d| d.source != owner || d.target != t);
                        self.active_buff_text_runtime.dots.push(Dot {
                            source: owner,
                            target: t,
                            next: self.play_time + Fp::ONE,
                            end: self.play_time + p.t(0, "duration"),
                            scale: p.t(0, "atk_scale").mul(p.v("talent_scale")),
                        });
                    }
                }
            }
            if high {
                self.deal_damage(
                    owner,
                    t,
                    self.world.stats[u].atk.mul(p.v("attack@atk_scale_extra")),
                    dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if p.kind == Kind::AllyBurst {
            for ally in self.live_ops.clone() {
                if ally == owner
                    || !self.world.alive[ally as usize]
                    || !self.active_extra_scope(owner, ally)
                {
                    continue;
                }
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize]
                        && crate::route::distance(
                            self.world.pos[ally as usize],
                            self.world.pos[t as usize],
                        ) <= p.v("attack@range_radius")
                    {
                        self.deal_damage(
                            owner,
                            t,
                            self.world.stats[u].atk.mul(p.v("attack@aoe_atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        self.gain_sp(owner, 2);
        true
    }
    pub(crate) fn tick_active_buff_extra(&mut self) {
        self.active_buff_text_runtime.devices.retain(|d| {
            self.world.alive[d.target as usize] && !self.buffs.insts[d.marker as usize].finished
        });
        let mut states = std::mem::take(&mut self.active_buff_text_runtime.states);
        for (&owner, state) in &mut states {
            let Some(p) = self.active_extra_plan(owner) else {
                continue;
            };
            if !self.world.alive[owner as usize]
                || self.skill_state(owner).is_none_or(|s| s.active.is_none())
            {
                continue;
            }
            if matches!(
                p.kind,
                Kind::MedicAura | Kind::ElementVolley | Kind::BlockSlow
            ) {
                let mut wanted = vec![];
                if p.kind == Kind::BlockSlow {
                    for t in self.live_hostiles() {
                        if self.world.blocked_by[t as usize] == Some(owner) && !self.small_c_owns_block_speed(owner) {
                            wanted.push((
                                t,
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                p.t(1, "attack_speed").mul(p.v("talent_mult")),
                            ));
                        }
                    }
                } else {
                    for t in self.live_ops.clone() {
                        if !self.world.alive[t as usize]
                            || p.kind != Kind::ElementVolley && !self.active_extra_scope(owner, t)
                        {
                            continue;
                        }
                        if p.kind == Kind::MedicAura {
                            let ti = self.world.op[t as usize].as_ref().unwrap().template as usize;
                            if self.ops[ti].profession == "MEDIC" {
                                wanted.push((
                                    t,
                                    Attr::Atk,
                                    FormulaItem::Multiplier,
                                    p.v("attack@atk"),
                                ));
                            }
                        } else {
                            wanted.push((
                                t,
                                Attr::MaxHp,
                                FormulaItem::Multiplier,
                                p.t(1, "max_hp").mul(p.v("talent_scale")),
                            ));
                        }
                    }
                }
                if matches!(p.kind, Kind::ElementVolley | Kind::BlockSlow) {
                    for (target, attr, formula, value) in &mut wanted {
                        let existing = self.buffs.by_owner[*target as usize]
                            .iter()
                            .filter_map(|&b| {
                                let inst = &self.buffs.insts[b as usize];
                                let spec = self.buffs.spec_of(b);
                                (!inst.finished
                                    && inst.enabled
                                    && inst.source == Some(owner)
                                    && spec.source_kind == SourceKind::Talent)
                                    .then_some(&spec.mods)
                            })
                            .flatten()
                            .filter(|(a, f, _)| a == attr && f == formula)
                            .fold(Fp::ZERO, |sum, (_, _, v)| sum + *v);
                        *value -= existing;
                    }
                }
                let held = std::mem::take(&mut state.held);
                // Only refresh membership changes; attributes and expiry use BuffStore.
                let same = held.len() == wanted.len()
                    && held.iter().zip(wanted.iter()).all(|(&b, (t, a, f, v))| {
                        !self.buffs.insts[b as usize].finished
                            && self.buffs.insts[b as usize].owner == *t
                            && self.buffs.spec_of(b).mods == vec![(*a, *f, *v)]
                    });
                if same {
                    state.held = held;
                } else {
                    for b in held {
                        self.remove_buff(b, "active_aura_refresh");
                    }
                    for (t, a, f, v) in wanted {
                        let spec = self.buffs.register(BuffSpec::simple(
                            "literal_active_aura",
                            SourceKind::Skill,
                            None,
                            vec![(a, f, v)],
                        ));
                        if let Some(b) = self.add_buff(spec, t, Some(owner)) {
                            state.held.push(b);
                        }
                    }
                }
            }
            if p.kind == Kind::BlockBurn && self.play_time >= state.next {
                state.next += Fp::ONE;
                for t in self.live_hostiles() {
                    if self.world.blocked_by[t as usize] == Some(owner) {
                        self.deal_damage(
                            owner,
                            t,
                            self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
            if p.kind == Kind::Landing {
                for t in self.multi_target_enemies(owner, false) {
                    let flying = self.world.abnormal[t as usize] & crate::buff::ABN_LEVITATE != 0;
                    let entry = state
                        .landings
                        .entry(t)
                        .or_insert((flying, self.play_time + p.v("attack@duration")));
                    if entry.0 && !flying && self.play_time <= entry.1 {
                        self.deal_damage(
                            owner,
                            t,
                            self.world.stats[owner as usize]
                                .atk
                                .mul(p.v("attack@atk_scale_when_fly_finish")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                    entry.0 = flying;
                    if flying {
                        entry.1 = self.play_time + p.v("attack@duration");
                    }
                }
            }
        }
        self.active_buff_text_runtime.states = states;
        let mut dots = std::mem::take(&mut self.active_buff_text_runtime.dots);
        for d in &mut dots {
            if self.world.alive[d.target as usize] && self.play_time >= d.next && d.next <= d.end {
                d.next += Fp::ONE;
                self.deal_damage(
                    d.source,
                    d.target,
                    self.world.stats[d.source as usize].atk.mul(d.scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        dots.retain(|d| self.world.alive[d.target as usize] && d.next <= d.end);
        self.active_buff_text_runtime.dots = dots;
    }
    pub(crate) fn active_extra_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
        amount: Fp,
    ) -> Fp {
        if let Some(src) = source {
            let owners: Vec<_> = self
                .active_buff_text_runtime
                .states
                .keys()
                .copied()
                .collect();
            for owner in owners {
                let Some(p) = self
                    .active_extra_plan(owner)
                    .filter(|p| p.kind == Kind::Hitrate)
                else {
                    continue;
                };
                if self.world.enemy[src as usize].is_some_and(|e| !e.flying)
                    && self.active_extra_scope(owner, src)
                    && matches!(dtype, DamageType::Physical | DamageType::Magical)
                {
                    let miss = if dtype == DamageType::Physical {
                        -p.v("attack@damage_hitrate_physical")
                    } else {
                        -p.v("attack@damage_hitrate_magical")
                    };
                    if self.active_extra_roll(miss) {
                        if owner == target {
                            self.heal(
                                owner,
                                owner,
                                self.world.stats[owner as usize]
                                    .max_hp
                                    .mul(p.v("attack@hp_ratio")),
                            );
                        }
                        return Fp::ZERO;
                    }
                }
            }
        }
        let Some(p) = self.active_extra_plan(target) else {
            return amount;
        };
        let Some(state) = self.active_buff_text_runtime.states.get_mut(&target) else {
            return amount;
        };
        if state.shield > 0
            && (p.kind == Kind::SacrificeShield
                || p.kind == Kind::MagicShield && dtype == DamageType::Magical)
        {
            state.shield -= 1;
            return Fp::ZERO;
        }
        if p.kind == Kind::MagicShield && dtype == DamageType::Magical {
            amount.mul(p.v("damage_scale"))
        } else {
            amount
        }
    }
    pub(crate) fn active_extra_missed(&mut self, target: Uid) {
        if let Some(p) = self
            .active_extra_plan(target)
            .filter(|p| p.kind == Kind::Hitrate)
        {
            if self.active_buff_text_runtime.states.contains_key(&target) {
                self.heal(
                    target,
                    target,
                    self.world.stats[target as usize]
                        .max_hp
                        .mul(p.v("attack@hp_ratio")),
                );
            }
        }
    }
    pub(crate) fn active_extra_lethal(&self, target: Uid, hp: Fp) -> Fp {
        if self.active_buff_text_runtime.states.contains_key(&target)
            && self
                .active_extra_plan(target)
                .is_some_and(|p| p.kind == Kind::StackUndead)
        {
            hp.max(Fp::ONE)
        } else {
            hp
        }
    }
    pub(super) fn active_extra_finish(&mut self, owner: Uid, why: &str) {
        let Some(state) = self.active_buff_text_runtime.states.remove(&owner) else {
            return;
        };
        for b in state.held {
            self.remove_buff(b, "active_extra_end");
        }
        if !matches!(why, "owner_dead" | "fake_death" | "retreat") {
            if let Some(p) = self
                .active_extra_plan(owner)
                .filter(|p| p.kind == Kind::Devices)
            {
                self.summon_gain(owner, p.v("cnt").floor_int() as u32);
            }
        }
    }
    pub(crate) fn active_extra_element_scale(&self, target: Uid) -> Fp {
        self.active_buff_text_runtime
            .states
            .keys()
            .filter(|&&o| {
                self.world.alive[o as usize]
                    && self.world.side[o as usize] == self.world.side[target as usize]
            })
            .filter_map(|&o| {
                self.active_extra_plan(o)
                    .filter(|p| p.kind == Kind::ElementVolley)
                    .map(|p| {
                        (Fp::ONE - p.t(1, "ep_damage_resistance").mul(p.v("talent_scale")))
                            .max(Fp::ZERO)
                    })
            })
            .min()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn active_extra_can_deploy_device(&self,owner:Uid,target:Uid,cap:u32)->bool {
        if !self.world.alive[target as usize]
            || self.world.side[target as usize] != self.world.side[owner as usize]
            || self.world.op[target as usize].is_none()
            || self.world.unit_meta[target as usize].token_host.is_some()
        {
            return false;
        }
        let records = &self.active_buff_text_runtime.devices;
        if records
            .iter()
            .any(|d| d.target == target && !self.buffs.insts[d.marker as usize].finished)
            || cap > 0
                && records
                    .iter()
                    .filter(|d| d.owner == owner && !self.buffs.insts[d.marker as usize].finished)
                    .count()
                    >= cap as usize
        {
            return false;
        }

        true
    }
    pub(crate) fn active_extra_deploy_device(&mut self, owner: Uid, target: Uid, cap: u32) -> bool {
        if !self.active_extra_can_deploy_device(owner,target,cap){return false;}

        // Talent text: a support device lasts 30 seconds, with no stacking.
        let spec = self.buffs.register(BuffSpec::simple(
            "literal_support_device",
            SourceKind::Talent,
            Some(self.global_device_life(owner)),
            self.global_device_mods(owner),
        ));
        let Some(marker) = self.add_buff(spec, target, Some(owner)) else {
            return false;
        };
        self.active_buff_text_runtime.devices.push(Device {
            owner,
            target,
            marker,
        });
        true
    }
    pub(crate) fn active_extra_device_penetration(&self, target: Uid) -> Fp {
        self.active_buff_text_runtime
            .devices
            .iter()
            .filter(|d| d.target == target && !self.buffs.insts[d.marker as usize].finished)
            .filter_map(|d| {
                self.active_extra_plan(d.owner).filter(|p|p.kind==Kind::Devices).or_else(||self.global_device_plan(d.owner))
                    .filter(|p| p.kind == Kind::Devices)
                    .map(|p| {
                        p.t(0, "def_penetrate_fixed_bb").mul(
                            if self.active_buff_text_runtime.states.contains_key(&d.owner) {
                                p.v("multi")
                            } else {
                                Fp::ONE
                            },
                        )
                    })
            })
            .max()
            .unwrap_or(Fp::ZERO)
    }
}
