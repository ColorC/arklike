//! [STUB bgsnow_e_trait/trapper_e_trait/return_deploy_cost/output_attr_down]
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    equipment_trait_hosts::Effect,
    equipment_wave46::Trait,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    hp_held: BTreeMap<Uid, u32>,
    refunded: BTreeSet<Uid>,
    traps: BTreeMap<Uid, Fp>,
    exploding: BTreeMap<Uid, Fp>,
    hurt: BTreeMap<Uid, Fp>,
    random: BTreeMap<(Uid, usize), Uid>,
    next: BTreeMap<(Uid, usize, Uid), Fp>,
    kills: BTreeMap<(Uid, usize), u32>,
}
impl<S: Sink> Battle<S> {
    pub(super) fn equipment_wave46_same_skill_tick(
        &mut self,
        t: Uid,
        host: Option<Uid>,
        wanted: &mut BTreeSet<(Uid, Uid, &'static str)>,
    ) {
        use crate::talent_passive_tokens::SameSkill;
        let Some(h) = host else {
            return;
        };
        let Some(p) = self
            .passive_token_profile(h)
            .and_then(|p| p.same_skill.clone())
        else {
            return;
        };
        match p {
            SameSkill::Passive { atk, .. } => self.module_token_hold(
                (t, t, "module_same_skill_passive"),
                vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                wanted,
            ),
            SameSkill::Synced {
                interval, range, ..
            } => {
                let active = self.skill_state(h).is_some_and(|s| s.active.is_some());
                if active {
                    self.module_token_hold(
                        (t, t, "module_same_skill_active"),
                        vec![(Attr::BaseAttackTime, FormulaItem::Addition, interval)],
                        wanted,
                    );
                }
                let grid = if active {
                    range
                } else {
                    self.ops[self.world.op[t as usize]
                        .as_ref()
                        .expect("same-skill token operator")
                        .template as usize]
                        .range
                        .clone()
                };
                self.set_range_grid(t, &grid);
            }
            SameSkill::Burst => { /* The ordinary RangedExtra Typewriter host owns its burst and respawn. */
            }
        }
    }
    pub(crate) fn equipment_wave46_same_skill_scale(&mut self, t: Uid) -> Fp {
        use crate::talent_passive_tokens::SameSkill;
        let Some(h) = self.world.unit_meta[t as usize].token_host else {
            return Fp::ONE;
        };
        let Some(p) = self
            .passive_token_profile(h)
            .and_then(|p| p.same_skill.clone())
        else {
            return Fp::ONE;
        };
        match p {
            SameSkill::Passive { prob, scale, .. } => {
                self.rng_rolls += 1;
                if self.rng.next_f64() < prob {
                    scale
                } else {
                    Fp::ONE
                }
            }
            SameSkill::Synced { scale, .. }
                if self.skill_state(h).is_some_and(|s| s.active.is_some()) =>
            {
                scale
            }
            _ => Fp::ONE,
        }
    }
    pub(super) fn equipment_wave46_token_tick(
        &mut self,
        t: Uid,
        host: Option<Uid>,
        k: &crate::equipment_wave46::Token,
        wanted: &mut BTreeSet<(Uid, Uid, &'static str)>,
    ) {
        use crate::equipment_wave46::Token as K;
        let Some(h) = host.filter(|&h| self.world.alive[h as usize]) else {
            return;
        };
        let a = World::cell_of(self.world.pos[t as usize]);
        let b = World::cell_of(self.world.pos[h as usize]);
        let cross = (a.row - b.row).abs() + (a.col - b.col).abs() <= 1;
        match *k {
            K::CannonAtk { atk } if cross => self.module_token_hold(
                (t, t, "module_cannon_near_atk"),
                vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                wanted,
            ),
            K::CannonLink {
                force,
                interval,
                sp,
                ..
            } => {
                self.module_token_hold(
                    (t, t, "module_cannon_force"),
                    vec![(Attr::BaseForceLevel, FormulaItem::Addition, force)],
                    wanted,
                );
                let at = self
                    .equipment_trait_host_runtime
                    .wave46
                    .next
                    .entry((t, usize::MAX, h))
                    .or_insert(self.play_time + interval);
                if !cross {
                    *at = self.play_time + interval;
                } else if self.play_time >= *at {
                    *at += interval;
                    self.modify_entity_sp(h, sp, false, "module_cannon_sp");
                }
            }
            K::PairAtk { atk } => {
                self.module_token_hold(
                    (t, t, "module_pair_atk"),
                    vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                    wanted,
                );
                self.module_token_hold(
                    (t, h, "module_pair_atk"),
                    vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                    wanted,
                );
            }
            K::HostSp { value } if (a.row - b.row).abs() <= 1 && (a.col - b.col).abs() <= 1 => self
                .module_token_hold(
                    (h, h, "module_device_near_sp"),
                    vec![(Attr::SpRecoveryPerSec, FormulaItem::Addition, value)],
                    wanted,
                ),
            _ => {}
        }
    }
    pub(crate) fn equipment_wave46_penetrate(&self, o: Uid) -> Fp {
        self.module_token_effects(o)
            .iter()
            .filter_map(|e| {
                if let crate::equipment_token_hosts::Effect::Wave46(
                    crate::equipment_wave46::Token::Penetrate { value },
                ) = e
                {
                    Some(*value)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(Fp::ZERO)
    }
    pub(crate) fn equipment_wave46_explosion_begin(&mut self, t: Uid, count: usize) {
        let Some(h) = self.world.unit_meta[t as usize].token_host else {
            return;
        };
        let mut scale = self
            .equipment_trait_host_runtime
            .wave46
            .traps
            .get(&t)
            .copied()
            .unwrap_or(Fp::ONE);
        for e in self.module_token_effects(t) {
            if let crate::equipment_token_hosts::Effect::Wave46(
                crate::equipment_wave46::Token::TrapGroup { scale: s },
            ) = e
            {
                if count >= 2 {
                    scale = scale.mul(s);
                }
            }
        }
        self.equipment_trait_host_runtime
            .wave46
            .exploding
            .insert(h, scale);
    }
    pub(crate) fn equipment_wave46_explosion_end(&mut self, h: Uid) {
        self.equipment_trait_host_runtime
            .wave46
            .exploding
            .remove(&h);
    }
    pub(crate) fn equipment_wave46_environment(&self, dst: Uid, environment:bool) -> Fp {
        if !environment {
            return Fp::ONE;
        }
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, o, p)| {
                if let (
                    Some(o),
                    crate::equipment_talent_hosts::Kind::Wave46(
                        crate::equipment_wave46::Kind::Environment { own, others, .. },
                    ),
                ) = (o, p.kind.clone())
                {
                    if o == dst {
                        Some(own)
                    } else if self.world.side[o as usize] == self.world.side[dst as usize]
                        && self.equipment_host_contains(o, dst, false)
                    {
                        Some(others)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .min()
            .unwrap_or(Fp::ONE)
    }
    pub(super) fn equipment_wave46_talent_tick(
        &mut self,
        ti: usize,
        i: usize,
        o: Option<Uid>,
        p: &crate::equipment_talent_hosts::Plan,
        k: &crate::equipment_wave46::Kind,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        use crate::equipment_wave46::Kind as K;
        let Some(o) = o else {
            return;
        };
        let u = o as usize;
        let active = self.skill_state(o).is_some_and(|s| s.active.is_some());
        let origin = World::cell_of(self.world.pos[u]);
        let mut mods = vec![];
        match *k {
            K::Environment { resist, .. } => mods.push((
                Attr::OneMinusStatusResistance,
                FormulaItem::FinalScaler,
                resist,
            )),
            K::Quiet { delay, atk, speed } => {
                if self.play_time
                    - self
                        .equipment_trait_host_runtime
                        .wave46
                        .hurt
                        .get(&o)
                        .copied()
                        .unwrap_or(self.world.op[u].as_ref().unwrap().deployed_at)
                    >= delay
                {
                    mods = vec![
                        (Attr::Atk, FormulaItem::Multiplier, atk),
                        (Attr::AttackSpeed, FormulaItem::Addition, speed),
                    ];
                }
            }
            K::ChargeSpeed { speed } => {
                if self.trait_combat_resources(o).is_some_and(|r| r.1 > 0) {
                    mods.push((Attr::AttackSpeed, FormulaItem::Addition, speed));
                }
            }
            K::Slow { speed } => {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize]
                        && self.world.side[t as usize] != self.world.side[u]
                        && self.equipment_host_contains(o, t, false)
                    {
                        self.equipment_host_mod(
                            (ti, i, t, 0),
                            Some(o),
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, speed)],
                            wanted,
                        );
                    }
                }
            }
            K::IdleHp { hp, regen } => {
                if !active {
                    mods = vec![
                        (Attr::MaxHp, FormulaItem::Multiplier, hp),
                        (
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            FormulaItem::Addition,
                            regen,
                        ),
                    ];
                }
            }
            K::BehindDef { def } => {
                mods.push((Attr::Def, FormulaItem::Addition, def));
                let (dr, dc) =
                    super::deploy::rotate(0, -1, self.world.op[u].as_ref().unwrap().range_dir);
                for t in self.live_ops.clone() {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    if t != o
                        && self.world.alive[t as usize]
                        && self.world.side[t as usize] == self.world.side[u]
                        && c.row == origin.row + dr
                        && c.col == origin.col + dc
                    {
                        self.equipment_host_mod(
                            (ti, i, t, 0),
                            Some(o),
                            vec![(Attr::Def, FormulaItem::Addition, def)],
                            wanted,
                        );
                    }
                }
            }
            K::RangeSpeed { global, inside } => {
                for t in self.live_ops.clone() {
                    if self.world.alive[t as usize]
                        && self.world.side[t as usize] == self.world.side[u]
                    {
                        let v = global
                            + if self.equipment_host_contains(o, t, false) {
                                inside
                            } else {
                                Fp::ZERO
                            };
                        self.equipment_host_mod(
                            (ti, i, t, 0),
                            Some(o),
                            vec![(Attr::AttackSpeed, FormulaItem::Addition, v)],
                            wanted,
                        );
                    }
                }
            }
            K::RandomGroup { atk, speed } => {
                // Assumption: select uniformly among deployed group members; reselect if that recipient leaves.
                mods = vec![
                    (Attr::Atk, FormulaItem::Multiplier, atk),
                    (Attr::AttackSpeed, FormulaItem::Addition, speed),
                ];
                let selected = self
                    .equipment_trait_host_runtime
                    .wave46
                    .random
                    .get(&(o, i))
                    .copied()
                    .filter(|&t| self.world.alive[t as usize]);
                let selected = selected.or_else(|| {
                    let choices = self
                        .live_ops
                        .iter()
                        .copied()
                        .filter(|&t| {
                            t != o
                                && self.world.alive[t as usize]
                                && self.world.side[t as usize] == self.world.side[u]
                                && p.members.contains(&self.world.unit_meta[t as usize].id)
                        })
                        .collect::<Vec<_>>();
                    if choices.is_empty() {
                        return None;
                    }
                    self.rng_rolls += 1;
                    let t = choices[(self.rng.next_f64() * choices.len() as f64) as usize];
                    self.equipment_trait_host_runtime
                        .wave46
                        .random
                        .insert((o, i), t);
                    Some(t)
                });
                if let Some(t) = selected {
                    self.equipment_host_mod((ti, i, t, 0), Some(o), mods.clone(), wanted);
                }
            }
            K::SniperSp { interval, sp, own } => {
                let other = self.live_ops.iter().copied().any(|t| {
                    t != o
                        && self.world.alive[t as usize]
                        && self.world.op[t as usize]
                            .as_ref()
                            .is_some_and(|x| self.ops[x.template as usize].profession == "SNIPER")
                });
                for t in self.live_ops.clone() {
                    if !self.world.alive[t as usize]
                        || self.world.side[t as usize] != self.world.side[u]
                        || self.world.op[t as usize].as_ref().is_none_or(|x| {
                            self.ops[x.template as usize].profession != "SNIPER"
                                || self.ops[x.template as usize]
                                    .skill
                                    .as_ref()
                                    .is_none_or(|s| s.sp_type != 2)
                        })
                    {
                        continue;
                    }
                    let yes = if own {
                        t == o && other
                    } else {
                        t != o || !other
                    };
                    let at = self
                        .equipment_trait_host_runtime
                        .wave46
                        .next
                        .entry((o, i, t))
                        .or_insert(self.play_time + interval);
                    if !yes {
                        *at = self.play_time + interval;
                    } else if self.play_time >= *at {
                        *at += interval;
                        self.modify_entity_sp(t, sp, false, "module_sniper_period_sp");
                    }
                }
            }
            K::KillStacks { speed, atk, cap } => {
                let n = self
                    .equipment_trait_host_runtime
                    .wave46
                    .kills
                    .get(&(o, i))
                    .copied()
                    .unwrap_or(0);
                mods.push((
                    Attr::AttackSpeed,
                    FormulaItem::Addition,
                    speed.mul(Fp::from_int(n as i64)),
                ));
                if n >= cap {
                    mods.push((Attr::Atk, FormulaItem::Multiplier, atk));
                }
            }
            _ => {}
        }
        let binding = if matches!(k, K::ChargeSpeed { .. }) {
            self.equipment_effect_binding(ti, i, "ChargeSpeed").map(|mut b| {
                b.condition = Some(crate::evidence::EffectCondition::flag("stored_attack_energy", self.trait_combat_resources(o).is_some_and(|(_, n, _)| n > 0)));
                b.attributes.push(crate::evidence::AttributeBinding::direct(Attr::AttackSpeed, FormulaItem::Addition, "attack_speed"));
                b
            })
        } else { None };
        self.equipment_host_mod_bound((ti, i, o, 1), Some(o), mods, wanted, binding);
    }
    pub(crate) fn equipment_wave46_hurt(&mut self, o: Uid, v: Fp) {
        if v > Fp::ZERO {
            self.equipment_trait_host_runtime
                .wave46
                .hurt
                .insert(o, self.play_time);
        }
    }
    pub(crate) fn equipment_wave46_born(&mut self, o: Uid) {
        self.equipment_wave46_deploy_refund(o);
        use crate::{equipment_talent_hosts::Kind as H, equipment_wave46::Kind as K};
        let c = World::cell_of(self.world.pos[o as usize]);
        for (_, _, src, p) in self.equipment_host_sources() {
            let Some(src) = src else {
                continue;
            };
            match p.kind {
                H::Wave46(K::BornCost { cost })
                    if src != o
                        && self.world.side[src as usize] == self.world.side[o as usize]
                        && p.members.contains(&self.world.unit_meta[o as usize].id) =>
                {
                    let pre = self.cost;
                    self.cost += cost;
                    self.emit_cost_change(Some(src), "module_group_born_cost", pre, self.cost);
                }
                H::Wave46(K::SleepBorn { duration }) if src == o => {
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize]
                            && self.world.enemy[t as usize].is_some_and(|e| !e.flying)
                            && self.world.side[t as usize] != self.world.side[o as usize]
                            && World::cell_of(self.world.pos[t as usize]) == c
                        {
                            self.literal_cc_status(o, t, "sleep", duration);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn equipment_wave46_kill(&mut self, victim: Uid, by: Option<Uid>) {
        use crate::{equipment_talent_hosts::Kind as H, equipment_wave46::Kind as K};
        if self.world.enemy[victim as usize].is_none() {
            return;
        }
        for (_, i, src, p) in self.equipment_host_sources() {
            let Some(o) = src.filter(|o| Some(*o) == by) else {
                continue;
            };
            match p.kind {
                H::Wave46(K::KillHeal { ratio }) => {
                    self.heal(o, o, self.world.stats[o as usize].max_hp.mul(ratio))
                }
                H::Wave46(K::KillStacks { cap, .. }) => {
                    let n = self
                        .equipment_trait_host_runtime
                        .wave46
                        .kills
                        .entry((o, i))
                        .or_default();
                    *n = (*n + 1).min(cap);
                }
                _ => {}
            }
        }
    }
    fn wave46_traits(&self, o: Uid) -> Vec<Trait> {
        self.equipment_trait_effects(o)
            .into_iter()
            .filter_map(|e| {
                if let Effect::Wave46(k) = e {
                    Some(k)
                } else {
                    None
                }
            })
            .collect()
    }
    pub(crate) fn equipment_wave46_front(&self, o: Uid, t: Uid) -> (Fp, bool) {
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return (Fp::ONE, false);
        };
        let a = World::cell_of(self.world.pos[o as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        // Assumption: “正前方” is the forward tile ray, excluding the owner's tile.
        let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
        let front = if dr == 0 {
            a.row == b.row && (b.col - a.col) * dc > 0
        } else {
            a.col == b.col && (b.row - a.row) * dr > 0
        };
        if front {
            for k in self.wave46_traits(o) {
                if let Trait::Front { scale } = k {
                    return (scale, true);
                }
            }
            for (_, _, src, p) in self.equipment_host_sources() {
                if src == Some(o) {
                    if let crate::equipment_talent_hosts::Kind::Wave46(
                        crate::equipment_wave46::Kind::Front { scale },
                    ) = p.kind
                    {
                        return (scale, true);
                    }
                }
            }
        }
        (Fp::ONE, false)
    }
    pub(crate) fn equipment_wave46_tick(&mut self) {
        let mut wanted = BTreeSet::new();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || !self.skill_state(o).is_some_and(|s| s.active.is_some())
            {
                continue;
            }
            for k in self.wave46_traits(o) {
                if let Trait::SkillHp { normal, charged } = k {
                    wanted.insert(o);
                    let value = if self.active_wz_charged(o) || self.crowd_charged.contains(&o) {
                        charged
                    } else {
                        normal
                    };
                    let mods = vec![(Attr::MaxHp, FormulaItem::Multiplier, value)];
                    let old = self
                        .equipment_trait_host_runtime
                        .wave46
                        .hp_held
                        .get(&o)
                        .copied();
                    if old.is_some_and(|id| {
                        !self.buffs.insts[id as usize].finished
                            && self.buffs.spec_of(id).mods == mods
                    }) {
                        continue;
                    }
                    if let Some(id) = old {
                        self.remove_buff(id, "module_skill_hp_update");
                    }
                    let spec = self.buffs.register(BuffSpec::simple(
                        "module_skill_hp",
                        SourceKind::Talent,
                        None,
                        mods,
                    ));
                    if let Some(id) = self.add_buff(spec, o, Some(o)) {
                        self.equipment_trait_host_runtime
                            .wave46
                            .hp_held
                            .insert(o, id);
                    }
                }
            }
        }
        let stale = self
            .equipment_trait_host_runtime
            .wave46
            .hp_held
            .keys()
            .copied()
            .filter(|o| !wanted.contains(o))
            .collect::<Vec<_>>();
        for o in stale {
            if let Some(id) = self.equipment_trait_host_runtime.wave46.hp_held.remove(&o) {
                self.remove_buff(id, "module_skill_hp_end");
            }
        }

        for o in self.live_ops.clone() {
            if self.world.alive[o as usize] {
                self.equipment_wave46_deploy_refund(o);
            }
        }
    }
    fn equipment_wave46_deploy_refund(&mut self, o: Uid) {
        for k in self.wave46_traits(o) {
            if let Trait::DeployRefund { ratio } = k {
                if self.equipment_trait_host_runtime.wave46.refunded.insert(o) {
                    let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
                    let paid = self.cards[ti].paid;
                    let pre = self.cost;
                    self.cost += (Fp::from_int(paid).mul(ratio)).floor_int();
                    self.emit_cost_change(Some(o), "module_deploy_half_refund", pre, self.cost);
                }
            }
        }
    }
    pub(crate) fn equipment_wave46_spawn(&mut self, o: Uid) {
        let Some(host) = self.world.unit_meta[o as usize].token_host else {
            return;
        };
        for k in self.wave46_traits(host) {
            if let Trait::Trap { prob, scale } = k {
                self.rng_rolls += 1;
                let value = if self.rng.next_f64() < prob {
                    scale
                } else {
                    Fp::ONE
                };
                self.equipment_trait_host_runtime
                    .wave46
                    .traps
                    .insert(o, value);
            }
        }
    }
    pub(crate) fn equipment_wave46_trap_scale(&self, o: Option<Uid>) -> Fp {
        o.and_then(|o| {
            self.equipment_trait_host_runtime
                .wave46
                .exploding
                .get(&o)
                .copied()
        })
        .unwrap_or(Fp::ONE)
    }
    pub(crate) fn equipment_wave46_hit(&mut self, o: Option<Uid>, t: Uid, normal: bool) {
        let Some(o) = o.filter(|_| normal) else {
            return;
        };
        for k in self.wave46_traits(o) {
            if let Trait::Weak { atk, duration } = k {
                let mut b = BuffSpec::simple(
                    "module_attack_weak",
                    SourceKind::Talent,
                    Some(duration),
                    vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                );
                b.native_ability_events_empty = true;
                b.trigger_actions_known_empty = true;
                let b = self.buffs.register(b);
                self.add_buff(b, t, Some(o));
            }
        }
        for (_, _, src, p) in self.equipment_host_sources() {
            if src != Some(o) {
                continue;
            }
            if let crate::equipment_talent_hosts::Kind::Wave46(
                crate::equipment_wave46::Kind::LonelySplash {
                    single,
                    area,
                    radius,
                },
            ) = p.kind
            {
                let pos = self.world.pos[t as usize];
                let targets = self.live_hostiles().iter()
                    .copied()
                    .filter(|&e| {
                        e != t
                            && self.world.alive[e as usize]
                            && self.world.side[e as usize] != self.world.side[o as usize]
                            && {
                                let q = self.world.pos[e as usize];
                                let dx = pos.0 - q.0;
                                let dy = pos.1 - q.1;
                                dx.mul(dx) + dy.mul(dy) <= radius.mul(radius)
                            }
                    })
                    .collect::<Vec<_>>();
                // Assumption: the area centred on the target includes that target.
                let scale = if targets.is_empty() { single } else { area };
                let mut targets = if targets.is_empty() { vec![] } else { targets };
                targets.push(t);
                for e in targets {
                    if self.world.alive[e as usize] {
                        self.deal_damage_typed(
                            o,
                            e,
                            self.world.stats[o as usize].atk.mul(scale),
                            crate::data::DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                            Some(crate::damage_context::SourceAttackType::ADDITION),
                        );
                    }
                }
            }
        }
    }
}
