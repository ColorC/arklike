//! [STUB AuraAbility/PassiveBuffAbility/DamageToElementDamage]
//! Shared literal module consumers; ordinary source lifetime owns every buff.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    data::DamageType,
    equipment_talent_hosts::Kind as H,
    equipment_wave47::Kind as K,
    event::{Side, Sink},
    fp::Fp,
    world::{Uid, World},
};
use std::collections::BTreeSet;
#[derive(Default)]
pub(super) struct Runtime {
    last_spell: std::collections::BTreeMap<Uid, Fp>,
    appeared: BTreeSet<Uid>,
    flash: std::collections::BTreeMap<(Uid, Uid), (Fp, Fp)>,
}
#[derive(Default)]
pub(super) struct TokenRuntime {
    first: BTreeSet<Uid>,
    dodge_until: std::collections::BTreeMap<Uid, Fp>,
}
impl<S: Sink> Battle<S> {
    pub(super) fn equipment_wave47_token_spawn(
        &mut self,
        t: Uid,
        h: Uid,
        k: &crate::equipment_wave47::Token,
    ) {
        use crate::equipment_wave47::Token as T;
        match k {
            T::SelectedTacticalBoard(board) => {
                if !self
                    .passive_token_profile(h)
                    .is_some_and(|p| board.iter().all(|(k, v)| p.board.get(k) == Some(v)))
                {
                    self.refuse(
                        crate::backend::Mech::CharPotentialTrustModule,
                        "ordinary tactical producer did not consume selected module board".into(),
                    );
                }
            }
            T::FirstHostSp { sp } => {
                if self.equipment_token_host_runtime.wave47.first.insert(h) {
                    self.modify_entity_sp(h, *sp, false, "module_first_tactical_sp");
                }
            }
            _ => {}
        }
        let _ = t;
    }
    pub(super) fn equipment_wave47_token_tick(
        &mut self,
        t: Uid,
        k: &crate::equipment_wave47::Token,
        wanted: &mut BTreeSet<(Uid, Uid, &'static str)>,
    ) {
        if let crate::equipment_wave47::Token::BlockDefense { defense, taunt } = *k {
            let blocked = self.live_hostiles().iter()
                .copied()
                .filter(|&e| {
                    self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(t)
                })
                .collect::<Vec<_>>();
            if !blocked.is_empty() && defense != Fp::ZERO {
                self.module_token_hold(
                    (t, t, "module_tactical_defense"),
                    vec![(Attr::Def, F::Multiplier, defense)],
                    wanted,
                );
            }
            for e in blocked {
                self.module_token_hold(
                    (t, e, "module_tactical_blockee_taunt"),
                    vec![(Attr::TauntLevel, F::Addition, taunt)],
                    wanted,
                );
            }
        }
    }
    pub(super) fn equipment_wave47_token_taken(&self, src: Option<Uid>, dst: Uid) -> Fp {
        if src.is_none_or(|s| self.world.blocked_by[s as usize] != Some(dst)) {
            return Fp::ONE;
        }
        self.module_token_effects(dst)
            .iter()
            .filter_map(|e| match e {
                crate::equipment_token_hosts::Effect::Wave47(
                    crate::equipment_wave47::Token::BlockedTaken { scale },
                ) => Some(*scale),
                _ => None,
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(crate) fn equipment_wave47_wolf_loss(&mut self, t: Uid) {
        use crate::{equipment_token_hosts::Effect as E, equipment_wave47::Token as T};
        let effects = self.module_token_effects(t);
        if !effects.iter().any(|e| matches!(e, E::Wave47(T::WolfLoss))) {
            return;
        }
        for e in effects {
            if let E::Wave47(T::WolfDodge { duration, .. }) = e {
                self.equipment_token_host_runtime
                    .wave47
                    .dodge_until
                    .insert(t, self.play_time + duration);
            }
        }
    }
    pub(super) fn equipment_wave47_token_evade(&mut self, t: Uid) -> bool {
        use crate::{equipment_token_hosts::Effect as E, equipment_wave47::Token as T};
        if !self
            .equipment_token_host_runtime
            .wave47
            .dodge_until
            .get(&t)
            .is_some_and(|&end| end > self.play_time)
        {
            return false;
        }
        let p = self
            .module_token_effects(t)
            .iter()
            .filter_map(|e| {
                if let E::Wave47(T::WolfDodge { probability, .. }) = e {
                    Some(*probability)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(Fp::ZERO);
        if p <= Fp::ZERO {
            return false;
        }
        self.rng_rolls += 1;
        self.rng.next_f64() < p.to_f64()
    }
    pub(crate) fn equipment_wave47_spell(&mut self, o: Uid) {
        if self
            .equipment_host_sources()
            .iter()
            .any(|(_, _, a, p)| *a == Some(o) && matches!(p.kind, H::Wave47(K::QuietRegen { .. })))
        {
            self.equipment_talent_hosts_runtime
                .wave47
                .last_spell
                .insert(o, self.play_time);
        }
    }
    pub(super) fn equipment_wave47_tick(
        &mut self,
        ti: usize,
        i: usize,
        o: Option<Uid>,
        k: &K,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = o else {
            return;
        };
        let u = o as usize;
        let origin = World::cell_of(self.world.pos[u]);
        let near = |world: &World, a: Uid| {
            let p = World::cell_of(world.pos[a as usize]);
            (origin.row - p.row).abs() <= 1 && (origin.col - p.col).abs() <= 1
        };
        match *k {
            K::AppearFlash {
                stun,
                duration,
                scale,
            } => {
                if self
                    .equipment_talent_hosts_runtime
                    .wave47
                    .appeared
                    .insert(o)
                {
                    // [STUB AppearTalent/RangedAttack] Prose does not give a
                    // radius. Assume a 1.5-tile circle around the ordinary
                    // selector's first target; no delayed renderer clock is used.
                    if let Some(t) = self.select_operator_targets(o, 1).first().copied() {
                        let centre = self.world.pos[t as usize];
                        let targets = self.live_hostiles().iter()
                            .copied()
                            .filter(|&e| {
                                self.world.alive[e as usize]
                                    && crate::route::distance(centre, self.world.pos[e as usize])
                                        <= Fp::from_data(1.5)
                            })
                            .collect::<Vec<_>>();
                        for e in targets {
                            self.literal_cc_status(o, e, "stun", stun);
                            self.equipment_talent_hosts_runtime
                                .wave47
                                .flash
                                .insert((o, e), (self.play_time + duration, scale));
                        }
                    }
                }
            }
            K::SleepingPairAttack { value } => {
                let on = self.live_hostiles().iter().any(|&e| {
                    self.world.alive[e as usize]
                        && self.world.abnormal[e as usize] & crate::buff::ABN_SLEEP != 0
                        && self.equipment_host_contains(o, e, false)
                });
                if on {
                    for a in self.live_ops.clone() {
                        if self.world.alive[a as usize]
                            && (a == o || self.world.unit_meta[a as usize].token_host == Some(o))
                        {
                            self.equipment_host_mod(
                                (ti, i, a, 0),
                                Some(o),
                                vec![(Attr::Atk, F::Multiplier, value)],
                                wanted,
                            );
                        }
                    }
                }
            }
            K::TimedAttack {
                interval,
                each,
                cap,
            } => {
                let count = (self.play_time - self.world.op[u].as_ref().unwrap().deployed_at)
                    .div(interval)
                    .floor_int()
                    .clamp(0, cap as i64);
                self.equipment_host_mod(
                    (ti, i, o, 0),
                    Some(o),
                    vec![(Attr::Atk, F::Multiplier, each.mul(Fp::from_int(count)))],
                    wanted,
                );
            }
            K::GroundSidesAttack { normal, high } => {
                let dir = self.world.op[u].as_ref().unwrap().range_dir;
                let ground = [-1, 1].into_iter().all(|d| {
                    let (dr, dc) = super::deploy::rotate(0, d, dir);
                    self.level
                        .tile(crate::data::Cell {
                            row: origin.row + dr,
                            col: origin.col + dc,
                        })
                        .is_some_and(|t| t.height_type == 0 && t.walkable())
                });
                let binding = self.equipment_effect_binding(ti, i, "AdjacentTileToggleChecker").map(|mut b| {
                    b.condition = Some(crate::evidence::EffectCondition::flag("facing_adjacent_ground_tiles", ground));
                    b.attributes.push(crate::evidence::AttributeBinding { attribute: Attr::Atk, formula: F::Multiplier,
                        keys: vec!["atk".into(), "ashlok_t_1.atk".into()], operation: crate::evidence::AttributeOperation::Replace });
                    b
                });
                self.equipment_host_mod_bound(
                    (ti, i, o, 0),
                    Some(o),
                    vec![(Attr::Atk, F::Multiplier, if ground { high } else { normal })],
                    wanted,
                    binding,
                );
            }
            K::ChargedTaunt { value } => {
                if self.skill_state(o).is_some_and(|s| s.active.is_some())
                    && (self.active_wz_charged(o) || self.crowd_charged.contains(&o))
                {
                    self.equipment_host_mod(
                        (ti, i, o, 0),
                        Some(o),
                        vec![(Attr::TauntLevel, F::Addition, value)],
                        wanted,
                    );
                }
            }
            K::QuietRegen { delay, regen } => {
                let last = self
                    .equipment_talent_hosts_runtime
                    .wave47
                    .last_spell
                    .get(&o)
                    .copied()
                    .unwrap_or(self.world.op[u].as_ref().unwrap().deployed_at);
                if self.play_time - last >= delay {
                    self.equipment_host_mod(
                        (ti, i, o, 0),
                        Some(o),
                        vec![(Attr::HpRecoveryPerSecByMaxHpRatio, F::Addition, regen)],
                        wanted,
                    );
                }
            }
            K::RangeStats { count, attr, value } => {
                if self.live_hostiles().iter()
                    .filter(|&&e| {
                        self.world.alive[e as usize]
                            && !self.world.disappeared[e as usize]
                            && self.equipment_host_contains(o, e, false)
                    })
                    .count()
                    >= count
                {
                    self.equipment_host_mod(
                        (ti, i, o, 0),
                        Some(o),
                        vec![(attr, F::Addition, value)],
                        wanted,
                    );
                }
            }
            K::FullStacksSpeed { delay, speed } => {
                if self.play_time - self.world.op[u].as_ref().unwrap().deployed_at >= delay {
                    self.equipment_host_mod(
                        (ti, i, o, 0),
                        Some(o),
                        vec![(Attr::AttackSpeed, F::Addition, speed)],
                        wanted,
                    );
                }
            }
            K::LowHpDefense { ratio, value } => {
                for a in self.live_ops.clone() {
                    if self.world.alive[a as usize]
                        && self.world.side[a as usize] == self.world.side[u]
                        && self.equipment_host_contains(o, a, false)
                        && self.world.hp[a as usize]
                            < self.world.stats[a as usize].max_hp.mul(ratio)
                    {
                        self.equipment_host_mod(
                            (ti, i, a, 0),
                            Some(o),
                            vec![(Attr::Def, F::Multiplier, value)],
                            wanted,
                        );
                    }
                }
            }
            K::BlockedNeighborSpeed { value } => {
                for a in self.live_ops.clone() {
                    if self.world.alive[a as usize]
                        && self.world.unit_meta[a as usize].actual_character
                        && self.world.side[a as usize] == Side::Ally
                        && near(&self.world, a)
                        && self.world.blocker[a as usize].is_some_and(|b| b.used > 0)
                    {
                        self.equipment_host_mod(
                            (ti, i, a, 0),
                            Some(o),
                            vec![(Attr::AttackSpeed, F::Addition, value)],
                            wanted,
                        );
                    }
                }
            }
            // The base talent already owns the owner's +14 and nearby +5.
            // This additional carrier upgrades only neighboring operators.
            K::NearbyResistance { value } => {
                for a in self.live_ops.clone() {
                    if a != o
                        && self.world.alive[a as usize]
                        && self.world.unit_meta[a as usize].actual_character
                        && self.world.side[a as usize] == Side::Ally
                        && near(&self.world, a)
                    {
                        self.equipment_host_mod(
                            (ti, i, a, 0),
                            Some(o),
                            vec![(Attr::MagicResistance, F::Addition, value)],
                            wanted,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn equipment_wave47_damage_scale(&self, src: Option<Uid>, dst: Uid) -> Fp {
        let mut out = Fp::ONE;
        for (_, _, o, p) in self.equipment_host_sources() {
            if o != src {
                continue;
            }
            match p.kind {
                H::Wave47(K::LowHpDamage { ratio, scale }) => {
                    if self.world.hp[dst as usize]
                        < self.world.stats[dst as usize].max_hp.mul(ratio)
                    {
                        out = out.mul(scale);
                    }
                }
                H::Wave47(K::CountDamage { each, cap }) => {
                    if let Some(o) = o {
                        let n = self.live_hostiles().iter()
                            .filter(|&&e| {
                                self.world.alive[e as usize]
                                    && self.equipment_host_contains(o, e, false)
                            })
                            .count()
                            .min(cap);
                        out = out.mul(Fp::ONE + each.mul(Fp::from_int(n as i64)));
                    }
                }
                _ => {}
            }
        }
        out
    }
    pub(super) fn equipment_wave47_flash_scale(
        &self,
        src: Option<Uid>,
        dst: Uid,
        ty: DamageType,
    ) -> Fp {
        if ty != DamageType::Physical {
            return Fp::ONE;
        }
        src.and_then(|o| {
            self.equipment_talent_hosts_runtime
                .wave47
                .flash
                .get(&(o, dst))
        })
        .filter(|(end, _)| self.play_time < *end)
        .map_or(Fp::ONE, |(_, scale)| *scale)
    }
    pub(super) fn equipment_wave47_fragile(&self, dst: Uid, ty: DamageType) -> Fp {
        if ty != DamageType::Magical {
            return Fp::ONE;
        }
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, o, p)| match (o, p.kind.clone()) {
                (Some(o), H::Wave47(K::LowHpArtsFragile { ratio, scale }))
                    if self.world.side[o as usize] != self.world.side[dst as usize]
                        && self.equipment_host_contains(o, dst, false)
                        && self.world.hp[dst as usize]
                            < self.world.stats[dst as usize].max_hp.mul(ratio) =>
                {
                    Some(scale)
                }
                _ => None,
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    pub(super) fn equipment_wave47_damage_done(&mut self, src: Uid, dst: Uid, damage: Fp) {
        for (_, _, o, p) in self.equipment_host_sources() {
            if o == Some(src) {
                if let H::Wave47(K::ArtsInjury { ratio }) = p.kind {
                    self.element_add(src, dst, 4, damage.mul(ratio), ratio);
                }
            }
        }
    }
    pub(crate) fn equipment_wave47_pull_bonus(&self, o: Uid, t: Uid, pull: bool) -> Fp {
        if !pull {
            return Fp::ZERO;
        }
        let d = crate::route::distance(self.world.pos[o as usize], self.world.pos[t as usize]);
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, a, p)| match p.kind {
                H::Wave47(K::PullDistance { radius, force }) if a == Some(o) && d > radius => {
                    Some(force)
                }
                _ => None,
            })
            .fold(Fp::ZERO, |a, b| a + b)
    }
    pub(super) fn equipment_wave47_ability_hit(&mut self, o: Uid, t: Uid) {
        for (_, _, a, p) in self.equipment_host_sources() {
            if a != Some(o) {
                continue;
            }
            if let H::Wave47(K::ControlArts { attack, both }) = p.kind {
                let slow = self.buffs.by_owner[t as usize].iter().any(|&b| {
                    !self.buffs.insts[b as usize].finished
                        && self.buffs.insts[b as usize].enabled
                        && self.buffs.spec_of(b).key.contains("sluggish")
                });
                let bound = self.world.abnormal[t as usize] & crate::buff::ABN_UNMOVABLE_ANY != 0;
                if slow || bound {
                    let scale = if slow && bound {
                        attack.mul(both)
                    } else {
                        attack
                    };
                    self.deal_buff_damage(
                        o,
                        t,
                        self.world.attrs[o as usize].get(Attr::Atk).mul(scale),
                        DamageType::Magical,
                    );
                }
            }
            if let H::Wave47(K::LonelyElement {
                attack,
                radius,
                element,
            }) = p.kind
            {
                if !self.live_hostiles().iter().any(|&e| {
                    e != t
                        && self.world.alive[e as usize]
                        && crate::route::distance(
                            self.world.pos[e as usize],
                            self.world.pos[t as usize],
                        ) <= radius
                }) {
                    self.deal_buff_damage(
                        o,
                        t,
                        self.world.attrs[o as usize].get(Attr::Atk).mul(attack),
                        DamageType::Magical,
                    );
                }
                if self.world.element[t as usize].until[4] > self.play_time {
                    self.deal_buff_damage(
                        o,
                        t,
                        self.world.attrs[o as usize].get(Attr::Atk).mul(element),
                        DamageType::Elemental,
                    );
                }
            }
        }
    }
}
