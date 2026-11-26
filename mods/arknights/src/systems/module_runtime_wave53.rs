//! [STUB ON_UNIT_BORN/ON_TAKE_DAMAGE/ON_OUTPUT_DAMAGE] Ordinary module hooks.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_talent_hosts::Kind as H,
    event::Sink,
    fp::Fp,
    module_runtime_wave53_talents::Kind as K,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    reflecting: bool,
    reborn: BTreeSet<Uid>,
    fear: BTreeSet<Uid>,
    air_kills: BTreeSet<Uid>,
    dot_ends: BTreeMap<(Uid, Uid), Fp>,
    first_blocks: BTreeSet<(Uid, Uid)>,
    next: BTreeMap<(Uid, usize, Uid), Fp>,
}
impl<S: Sink> Battle<S> {
    fn wave53_plans(&self) -> Vec<(Uid, usize, K)> {
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, i, o, p)| match (o, &p.kind) {
                (Some(o), H::Wave53(k)) => Some((o, i, k.clone())),
                _ => None,
            })
            .collect()
    }
    pub(super) fn wave53_tick(
        &mut self,
        ti: usize,
        i: usize,
        source: Option<Uid>,
        k: &K,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = source else {
            return;
        };
        let mods = match k {
            K::DotRecovery { ratio, .. }
                if self
                    .equipment_talent_hosts_runtime
                    .wave53
                    .dot_ends
                    .iter()
                    .any(|(&(s, t), &end)| {
                        s == o && self.world.alive[t as usize] && end > self.play_time
                    }) =>
            {
                vec![(Attr::HpRecoveryPerSecByMaxHpRatio, F::Addition, *ratio)]
            }
            K::BlockedSp { value }
                if self.world.blocker[o as usize]
                    .as_ref()
                    .is_some_and(|b| b.used > 0) =>
            {
                vec![(Attr::SpRecoveryPerSec, F::Addition, *value)]
            }
            K::FloatingSlow { attack, .. } => vec![(Attr::Atk, F::Multiplier, *attack)],
            K::PuppetAttack { attack }
                if self.live_ops.iter().any(|&t| {
                    self.world.alive[t as usize]
                        && !self.world.disappeared[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                }) =>
            {
                vec![(Attr::Atk, F::Multiplier, *attack)]
            }
            K::DollResistance { value } if self.small_a_is_doll(o) => {
                vec![(Attr::MagicResistance, F::Addition, *value)]
            }
            K::EvadeFear { defense, .. } => vec![(Attr::Def, F::Multiplier, *defense)],
            K::Rebirth {
                speed,
                defense,
                pre_speed,
                pre_defense,
                ..
            } => {
                if self
                    .equipment_talent_hosts_runtime
                    .wave53
                    .reborn
                    .contains(&o)
                {
                    vec![
                        (Attr::AttackSpeed, F::Addition, *speed),
                        (Attr::Def, F::Multiplier, *defense),
                    ]
                } else {
                    vec![
                        (Attr::AttackSpeed, F::Addition, *pre_speed),
                        (Attr::Def, F::Multiplier, *pre_defense),
                    ]
                }
            }
            K::BurstSlow { attack, speed, .. } => vec![
                (Attr::Atk, F::Multiplier, *attack),
                (Attr::AttackSpeed, F::Addition, *speed),
            ],
            K::StoredSpeed { speed }
                if self
                    .trait_combat_resources(o)
                    .is_some_and(|(_, n, _)| n > 0) =>
            {
                vec![(Attr::AttackSpeed, F::Addition, *speed)]
            }
            K::UnblockedSpeed { speed }
                if self.world.blocker[o as usize]
                    .as_ref()
                    .is_none_or(|b| b.used == 0) =>
            {
                vec![(Attr::AttackSpeed, F::Addition, *speed)]
            }
            _ => vec![],
        };
        let binding = if matches!(k, K::StoredSpeed { .. }) {
            self.equipment_effect_binding(ti, i, "StoredSpeed").map(|mut b| {
                b.condition = Some(crate::evidence::EffectCondition::flag("stored_attack_energy", self.trait_combat_resources(o).is_some_and(|(_, n, _)| n > 0)));
                b.attributes.push(crate::evidence::AttributeBinding::direct(Attr::AttackSpeed, F::Addition, "attack_speed"));
                b
            })
        } else { None };
        self.equipment_host_mod_bound((ti, i, o, 0), Some(o), mods, wanted, binding);
        if let K::NecrosisAura {
            damage, interval, ..
        } = k
        {
            for t in self.live_hostiles() {
                if !self.world.alive[t as usize]
                    || self.world.disappeared[t as usize]
                    || self.world.element[t as usize].until[4] <= self.play_time
                {
                    self.equipment_talent_hosts_runtime
                        .wave53
                        .next
                        .remove(&(o, i, t));
                    continue;
                }
                let next = self
                    .equipment_talent_hosts_runtime
                    .wave53
                    .next
                    .entry((o, i, t))
                    .or_insert(self.play_time + *interval);
                if self.play_time >= *next {
                    *next += *interval;
                    self.deal_buff_damage(o, t, *damage, DamageType::Elemental);
                }
            }
        }
    }
    pub(crate) fn wave53_born(&mut self, o: Uid) {
        for (s, _, k) in self.wave53_plans() {
            if s != o {
                continue;
            }
            if let K::DeployReward {
                cost,
                speed,
                duration,
            } = k
            {
                let cell = World::cell_of(self.world.pos[o as usize]);
                let occupied = self.live_ops.iter().copied().any(|t| {
                    t != o
                        && self.world.alive[t as usize]
                        && !self.world.disappeared[t as usize]
                        && self.world.unit_meta[t as usize].actual_character
                        && {
                            let p = World::cell_of(self.world.pos[t as usize]);
                            (p.row - cell.row).abs() + (p.col - cell.col).abs() == 1
                        }
                });
                if !occupied {
                    self.cost = (self.cost + cost).min(self.max_cost_ceil);
                    let spec = self.buffs.register(BuffSpec::simple(
                        "module_born_speed",
                        SourceKind::Talent,
                        Some(duration),
                        vec![(Attr::AttackSpeed, F::Addition, speed)],
                    ));
                    self.add_buff(spec, o, Some(o));
                }
            }
        }
    }
    pub(crate) fn wave53_damage_done(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        normal: bool,
        amount: Fp,
        ty: DamageType,
    ) {
        if self.equipment_talent_hosts_runtime.wave53.reflecting || amount <= Fp::ZERO {
            return;
        }
        let Some(src) = src else {
            return;
        };
        for (o, _, k) in self.wave53_plans() {
            match k {
                K::DotRecovery { duration, .. } if src == o && normal => {
                    self.equipment_talent_hosts_runtime
                        .wave53
                        .dot_ends
                        .insert((o, dst), self.play_time + duration);
                }
                K::BurnOutput { ratio, boost, .. }
                    if src == o && normal && ty == DamageType::Magical =>
                {
                    let r = ratio.mul(self.wave53_boost(o, boost));
                    self.element_add(o, dst, 3, amount.mul(r), r);
                }
                K::EvadeFear { duration, .. }
                    if src == o
                        && normal
                        && self.equipment_talent_hosts_runtime.wave53.fear.remove(&o) =>
                {
                    self.literal_cc_status(o, dst, "disarmed_combat", duration);
                }
                K::BurstSlow { duration, .. }
                    if src == o
                        && normal
                        && self.world.element[dst as usize].until[4] > self.play_time =>
                {
                    self.literal_cc_status(o, dst, "sluggish", duration);
                }
                K::FirstBlockStun { duration }
                    if src == o
                        && self.world.blocked_by[dst as usize] == Some(o)
                        && self
                            .equipment_talent_hosts_runtime
                            .wave53
                            .first_blocks
                            .insert((o, dst)) =>
                {
                    self.literal_cc_status(o, dst, "stun", duration);
                }
                K::IdleReflect { scale }
                    if normal
                        && self.world.side[src as usize] != self.world.side[o as usize]
                        && !self.skill_state(o).is_some_and(|s| s.active.is_some()) =>
                {
                    let pos = World::cell_of(self.world.pos[o as usize]);
                    let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
                    let (dr, dc) = super::deploy::rotate(0, -1, dir);
                    let target = World::cell_of(self.world.pos[dst as usize]);
                    if dst == o
                        || target.row == pos.row + dr
                            && target.col == pos.col + dc
                            && self.world.side[dst as usize] == self.world.side[o as usize]
                    {
                        self.equipment_talent_hosts_runtime.wave53.reflecting = true;
                        self.deal_buff_damage(
                            o,
                            src,
                            self.world.stats[o as usize].atk.mul(scale),
                            DamageType::Magical,
                        );
                        self.equipment_talent_hosts_runtime.wave53.reflecting = false;
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn wave53_fragile(&self, dst: Uid, ty: DamageType) -> Fp {
        if ty != DamageType::Elemental {
            return Fp::ONE;
        }
        self.wave53_plans()
            .into_iter()
            .filter_map(|(o, _, k)| match k {
                K::ElementFragile { scale } if self.equipment_host_contains(o, dst, false) => {
                    Some(scale)
                }
                _ => None,
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn wave53_element_scale(&self, dst: Uid, element: u8) -> Fp {
        if element != 4 {
            return Fp::ONE;
        }
        self.wave53_plans()
            .into_iter()
            .filter_map(|(_, _, k)| match k {
                K::NecrosisAura { scale, .. } => Some(scale),
                _ => None,
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    fn wave53_boost(&self, o: Uid, boost: Fp) -> Fp {
        if self.live_hostiles().iter().copied().any(|t| {
            self.world.alive[t as usize]
                && !self.world.disappeared[t as usize]
                && self.equipment_host_contains(o, t, false)
                && self.world.enemy[t as usize].is_some_and(|e| {
                    self.level
                        .enemies
                        .get(e.template as usize)
                        .is_some_and(|e| e.level_type > 0)
                })
        }) {
            boost
        } else {
            Fp::ONE
        }
    }
    pub(crate) fn wave53_evade_chance(&self, dst: Uid, ty: DamageType) -> f64 {
        if ty != DamageType::Physical {
            return 0.;
        }
        self.wave53_plans()
            .into_iter()
            .filter_map(|(o, _, k)| match k {
                K::EvadeFear { chance, .. } if o == dst => Some(chance),
                _ => None,
            })
            .fold(0., f64::max)
    }
    pub(crate) fn wave53_evaded(&mut self, dst: Uid) {
        if self
            .wave53_plans()
            .iter()
            .any(|(o, _, k)| *o == dst && matches!(k, K::EvadeFear { .. }))
        {
            self.equipment_talent_hosts_runtime.wave53.fear.insert(dst);
        }
    }
    pub(crate) fn wave53_scale(&self, src: Option<Uid>, dst: Uid, ty: DamageType) -> Fp {
        let mut value = Fp::ONE;
        for (o, _, k) in self.wave53_plans() {
            if let K::BurnOutput {
                reduction,
                output,
                boost,
                ..
            } = k
            {
                let f = self.wave53_boost(o, boost);
                if src == Some(o) && ty == DamageType::Magical {
                    value = value.mul(Fp::ONE + output.mul(f));
                }
                if dst == o && matches!(ty, DamageType::Physical | DamageType::Magical) {
                    value = value.mul(Fp::ONE - reduction.mul(f));
                }
            }
        }
        value
    }
    pub(crate) fn wave53_revive(&mut self, o: Uid) -> bool {
        if !self.world.alive[o as usize]
            || self.world.hp[o as usize] > Fp::ZERO
            || self
                .equipment_talent_hosts_runtime
                .wave53
                .reborn
                .contains(&o)
        {
            return false;
        }
        let effect = self
            .wave53_plans()
            .into_iter()
            .find_map(|(s, _, k)| match k {
                K::Rebirth { max_hp, hp, .. } if s == o => Some((max_hp, hp)),
                _ => None,
            });
        let Some((scale, hp)) = effect else {
            return false;
        };
        self.equipment_talent_hosts_runtime.wave53.reborn.insert(o);
        let spec = self.buffs.register(BuffSpec::simple(
            "module_rebirth_max_hp",
            SourceKind::Talent,
            None,
            vec![(Attr::MaxHp, F::FinalScaler, scale)],
        ));
        self.add_buff(spec, o, Some(o));
        self.tick_equipment_talent_hosts();
        self.world.hp[o as usize] = self.world.stats[o as usize].max_hp.mul(hp);
        true
    }

    pub(crate) fn wave53_skill_start(&mut self, o: Uid) {
        self.equipment_talent_hosts_runtime
            .wave53
            .air_kills
            .remove(&o);
    }
    pub(crate) fn wave53_killed(&mut self, victim: Uid, by: Option<Uid>) {
        let Some(o) = by else {
            return;
        };
        if (self.world.motion[victim as usize].mode == 1
            || self.world.enemy[victim as usize].is_some_and(|e| e.flying)
            || self.world.abnormal[victim as usize] & crate::buff::ABN_LEVITATE != 0)
            && self.skill_state(o).is_some_and(|s| s.active.is_some())
            && self
                .wave53_plans()
                .iter()
                .any(|(s, _, k)| *s == o && matches!(k, K::AirRefund { .. }))
        {
            self.equipment_talent_hosts_runtime
                .wave53
                .air_kills
                .insert(o);
        }
    }
    pub(crate) fn wave53_skill_finish(&mut self, o: Uid) {
        if !self
            .equipment_talent_hosts_runtime
            .wave53
            .air_kills
            .remove(&o)
        {
            return;
        }
        if let Some(sp) = self
            .wave53_plans()
            .into_iter()
            .filter_map(|(s, _, k)| match k {
                K::AirRefund { sp } if s == o => Some(sp),
                _ => None,
            })
            .max()
        {
            self.modify_entity_sp(o, sp, true, "module_air_kill_refund");
        }
    }
    pub(crate) fn wave53_manual_token(
        &mut self,
        o: Uid,
        _token: Uid,
        p: &crate::crowd_summons::Plan,
    ) {
        for (s, _, k) in self.wave53_plans() {
            let K::BonusTrap { chance, count } = k else {
                continue;
            };
            if s != o {
                continue;
            }
            let Some(profile) = self.passive_token_profile(o) else {
                self.refuse(
                    crate::backend::Mech::CharPotentialTrustModule,
                    "bonus trap missing ordinary token producer".into(),
                );
                return;
            };
            let cap = profile.cap;
            let alive = self
                .live_ops
                .iter()
                .filter(|&&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                })
                .count() as u32;
            let count = if cap > 0 {
                count.min(cap.saturating_sub(alive))
            } else {
                count
            };
            if count == 0 {
                continue;
            }
            self.rng_rolls += 1;
            if self.rng.next_f64() >= chance {
                continue;
            }
            let cells = self
                .summon_free_cells(o, (self.level.width * self.level.height) as usize)
                .into_iter()
                .filter(|&c| {
                    !self.live_hostiles().iter().any(|&t| {
                        self.world.alive[t as usize]
                            && World::cell_of(self.world.pos[t as usize]) == c
                    })
                })
                .take(count as usize)
                .collect::<Vec<_>>();
            let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
            for cell in cells {
                self.spawn_crowd_token(o, cell, dir, p, None);
            }
        }
    }

    /// [STUB FunnelNormalAttack] Called by floating-unit emitters only; the
    /// caster's own ordinary packet does not consume the floating proc roll.
    pub(crate) fn wave53_floating_hit(&mut self, o: Uid, t: Uid) {
        for (s, _, k) in self.wave53_plans() {
            if let K::FloatingSlow {
                chance, duration, ..
            } = k
            {
                if s == o && self.world.alive[t as usize] {
                    self.rng_rolls += 1;
                    if self.rng.next_f64() < chance {
                        self.literal_cc_status(o, t, "sluggish", duration);
                    }
                }
            }
        }
    }
}
