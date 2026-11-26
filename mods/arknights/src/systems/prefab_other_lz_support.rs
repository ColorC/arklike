//! [STUB AuraAbility/ThreePartChannelingAnimation] Healing, element recovery,
//! damage transfer and phased support use the shared Buff and HP hosts.
use super::*;
impl<S: Sink> Battle<S> {
    pub(super) fn other_lz_support_cast(&mut self, o: Uid, p: &Plan) {
        if !matches!(
            p.kind,
            Kind::FoxField
                | Kind::ElementMedic
                | Kind::DedicatedChain
                | Kind::TidalGuard
                | Kind::TidalSong
                | Kind::FlagHeal
                | Kind::Cook
                | Kind::LevitateDots
        ) {
            return;
        }
        let mut ts = self.other_lz_allies(o);
        if p.kind == Kind::DedicatedChain {
            ts.retain(|&t| t != o && self.world.unit_meta[t as usize].actual_character);
            ts.sort_by_key(|&t| std::cmp::Reverse(self.world.stats[t as usize].max_hp));
            ts.truncate(1);
        }
        if p.kind == Kind::FlagHeal {
            ts.retain(|&t| self.world.unit_meta[t as usize].actual_character);
            ts.sort_by_key(|&t| self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp));
            ts.truncate(1);
        }
        if p.kind == Kind::LevitateDots {
            ts = self.other_lz_enemies(o);
            ts.retain(|&t| {
                self.world.enemy[t as usize].is_some()
                    && self.changeable_motion_mode(t) != 1
                    && self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0
            });
            ts.truncate(p.v("max_target").floor_int() as usize);
            for &t in &ts {
                if let Some(b) = self.literal_cc_status(o, t, "levitate", p.v("levitate_duration"))
                {
                    self.other_lz_runtime
                        .states
                        .get_mut(&o)
                        .unwrap()
                        .support_held
                        .insert((t, "lift"), b);
                }
            }
        }
        let state = self.other_lz_runtime.states.get_mut(&o).unwrap();
        state.targets = ts;
        state.next = self.play_time
            + if p.kind == Kind::LevitateDots {
                p.v("interval")
            } else {
                Fp::ONE
            };
        if p.kind == Kind::FlagHeal {
            state.next_cost = self.play_time + p.v("sleach_s_2[cost].interval");
        }
        if p.kind == Kind::TidalGuard {
            self.heal(o, o, self.world.stats[o as usize].max_hp);
        }
        if p.kind == Kind::Cook {
            let b = self.other_lz_buff(
                o,
                o,
                "o09_cooking",
                vec![(Attr::Def, F::Multiplier, p.v("def"))],
                buff::ABN_DISARMED,
            );
            self.other_lz_runtime.states.get_mut(&o).unwrap().phase_buff = b;
        }
    }
    fn other_lz_support_aura(
        &mut self,
        o: Uid,
        s: &mut State,
        wanted: Vec<(Uid, &'static str, Vec<(Attr, F, Fp)>, u32)>,
    ) {
        let stale: Vec<_> = s
            .support_held
            .keys()
            .copied()
            .filter(|&(t, k)| k != "lift" && !wanted.iter().any(|(v, n, _, _)| *v == t && *n == k))
            .collect();
        for k in stale {
            self.remove_buff(s.support_held.remove(&k).unwrap(), "o09_support_left");
        }
        for (t, k, m, a) in wanted {
            if s.support_held
                .get(&(t, k))
                .is_some_and(|&b| !self.buffs.insts[b as usize].finished)
            {
                continue;
            }
            if let Some(b) = self.other_lz_buff(o, t, k, m, a) {
                s.support_held.insert((t, k), b);
            }
        }
    }
    pub(super) fn other_lz_support_tick(&mut self) {
        let owners: Vec<_> = self.other_lz_runtime.states.keys().copied().collect();
        for o in owners {
            let Some(p) = self.other_lz_plan(o).filter(|_| self.other_lz_running(o)) else {
                continue;
            };
            if !matches!(
                p.kind,
                Kind::FoxField
                    | Kind::ElementMedic
                    | Kind::DedicatedChain
                    | Kind::TidalGuard
                    | Kind::TidalSong
                    | Kind::FlagHeal
                    | Kind::Cook
                    | Kind::LevitateDots
            ) {
                continue;
            }
            let Some(mut s) = self.other_lz_runtime.states.remove(&o) else {
                continue;
            };
            let allies = self.other_lz_allies(o);
            let enemies = self.other_lz_enemies(o);
            let mut wanted = vec![];
            if p.kind == Kind::FoxField {
                for t in enemies {
                    wanted.push((
                        t,
                        "o09_fox_slow",
                        vec![(Attr::MoveSpeed, F::FinalScaler, Fp::from_data(0.2))],
                        0,
                    ));
                }
            }
            if p.kind == Kind::TidalSong {
                for t in &allies {
                    if *t == o
                        || self.world.op[*t as usize].as_ref().is_some_and(|op| {
                            self.ops[op.template as usize].sub_profession == "bard"
                        })
                    {
                        continue;
                    }
                    wanted.push((
                        *t,
                        "inspire_atk",
                        vec![(
                            Attr::Atk,
                            F::FinalAddition,
                            self.world.stats[o as usize].atk.mul(p.v("atk")),
                        )],
                        0,
                    ));
                }
            }
            if p.kind == Kind::FlagHeal {
                for &t in &s.targets {
                    if self.world.alive[t as usize] {
                        wanted.push((
                            t,
                            "o09_banner_def",
                            vec![(Attr::Def, F::Multiplier, p.v("def"))],
                            0,
                        ));
                    }
                }
                while s.next_cost <= self.play_time {
                    s.next_cost += p.v("sleach_s_2[cost].interval");
                    let pre = self.cost;
                    self.cost = (pre + p.v("sleach_s_2[cost].cost").floor_int())
                        .min(self.level.options.max_cost.max(pre));
                    self.emit_cost_change(Some(o), "literal_banner", pre, self.cost);
                }
            }
            if p.kind == Kind::Cook && self.play_time - s.start >= p.v("disarm") && s.stacks == 0 {
                s.stacks = 1;
                if let Some(b) = s.phase_buff.take() {
                    self.remove_buff(b, "cooking_complete");
                }
                s.phase_buff = self.other_lz_buff(
                    o,
                    o,
                    "o09_cooked",
                    vec![
                        (Attr::Atk, F::Multiplier, p.v("atk")),
                        (Attr::BaseAttackTime, F::Multiplier, p.v("base_attack_time")),
                    ],
                    0,
                );
            }
            while s.next <= self.play_time {
                s.next += if p.kind == Kind::LevitateDots {
                    p.v("interval")
                } else {
                    Fp::ONE
                };
                match p.kind {
                    Kind::FoxField | Kind::TidalGuard if !self.support_kind(o,crate::trait_support::Kind::Bard) => {
                        for &t in &allies {
                            if self.world.abnormal[t as usize] & buff::ABN_HEAL_FREE == 0 {
                                self.heal(
                                    o,
                                    t,
                                    self.world.stats[o as usize]
                                        .atk
                                        .mul(p.v("attack@atk_to_hp_recovery_ratio")),
                                );
                            }
                        }
                    }
                    Kind::TidalSong => {
                        self.active_attack_hp_loss(
                            o,
                            self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")),
                        );
                        let mut sources = vec![o];
                        sources.extend(self.live_ops.iter().copied().filter(|&t| {
                            self.world.alive[t as usize]
                                && self.world.unit_meta[t as usize].token_host == Some(o)
                        }));
                        for source in sources {
                            for t in self.live_hostiles() {
                                if self.world.alive[t as usize]
                                    && self.target_side_matches(o, t, 2)
                                    && self.multi_target_in_range(source, t)
                                {
                                    self.deal_damage(
                                        o,
                                        t,
                                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                                        DamageType::True,
                                        Fp::ZERO,
                                        Fp::ZERO,
                                    );
                                }
                            }
                        }
                    }
                    Kind::FlagHeal => {
                        for &t in &s.targets {
                            if self.world.alive[t as usize] {
                                self.heal(
                                    o,
                                    t,
                                    self.world.stats[o as usize]
                                        .atk
                                        .mul(p.v("atk_to_hp_recovery_ratio")),
                                );
                            }
                        }
                    }
                    Kind::LevitateDots => {
                        for &t in &s.targets {
                            if self.world.alive[t as usize] {
                                self.deal_damage(
                                    o,
                                    t,
                                    self.world.stats[o as usize]
                                        .atk
                                        .mul(p.v("trigger_atk_scale")),
                                    DamageType::Magical,
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            if p.kind == Kind::LevitateDots {
                let ended: Vec<_> = s
                    .support_held
                    .iter()
                    .filter_map(|(&(t, k), &b)| {
                        (k == "lift" && self.buffs.insts[b as usize].finished).then_some((t, k))
                    })
                    .collect();
                for key in ended {
                    s.support_held.remove(&key);
                    self.other_lz_lift_burst(o, key.0, &p);
                }
            }
            self.other_lz_support_aura(o, &mut s, wanted);
            self.other_lz_runtime.states.insert(o, s);
        }
    }
    fn other_lz_lift_burst(&mut self, o: Uid, t: Uid, p: &Plan) {
        let pos = self.world.pos[t as usize]; // The unspecified small splash uses a one-tile radius.
        for e in self.live_hostiles() {
            if self.world.alive[e as usize]
                && self.target_side_matches(o, e, 2)
                && crate::route::distance(pos, self.world.pos[e as usize]) <= Fp::ONE
            {
                self.deal_damage(
                    o,
                    e,
                    self.world.stats[o as usize]
                        .atk
                        .mul(p.v("critical_damage_scale")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
    }
    pub(super) fn other_lz_support_finish(&mut self, o: Uid, why: &str) {
        let Some(p) = self.other_lz_plan(o) else {
            return;
        };
        let Some(mut s) = self.other_lz_runtime.states.remove(&o) else {
            return;
        };
        if why == "time_up" {
            while s.next <= self.play_time {
                s.next += if p.kind == Kind::LevitateDots {
                    p.v("interval")
                } else {
                    Fp::ONE
                };
                match p.kind {
                    Kind::LevitateDots => {
                        for &t in &s.targets {
                            if self.world.alive[t as usize] {
                                self.deal_damage(
                                    o,
                                    t,
                                    self.world.stats[o as usize]
                                        .atk
                                        .mul(p.v("trigger_atk_scale")),
                                    DamageType::Magical,
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                            }
                        }
                    }
                    Kind::FoxField | Kind::TidalGuard if !self.support_kind(o,crate::trait_support::Kind::Bard) => {
                        for t in self.other_lz_allies(o) {
                            self.heal(
                                o,
                                t,
                                self.world.stats[o as usize]
                                    .atk
                                    .mul(p.v("attack@atk_to_hp_recovery_ratio")),
                            );
                        }
                    }
                    Kind::FlagHeal => {
                        for &t in &s.targets {
                            if self.world.alive[t as usize] {
                                self.heal(
                                    o,
                                    t,
                                    self.world.stats[o as usize]
                                        .atk
                                        .mul(p.v("atk_to_hp_recovery_ratio")),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if p.kind == Kind::FlagHeal && why == "time_up" {
            while s.next_cost <= self.play_time {
                s.next_cost += p.v("sleach_s_2[cost].interval");
                let pre = self.cost;
                self.cost = (pre + p.v("sleach_s_2[cost].cost").floor_int())
                    .min(self.level.options.max_cost.max(pre));
                self.emit_cost_change(Some(o), "literal_banner", pre, self.cost);
            }
        }
        for ((t, k), b) in std::mem::take(&mut s.support_held) {
            self.remove_buff(b, "o09_support_end");
            if p.kind == Kind::LevitateDots && k == "lift" && why == "time_up" {
                self.other_lz_lift_burst(o, t, &p);
            }
        }
        if let Some(b) = s.phase_buff.take() {
            self.remove_buff(b, "o09_phase_end");
        }
        self.other_lz_runtime.states.insert(o, s);
    }
    pub(super) fn other_lz_support_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if !matches!(
            p.kind,
            Kind::ElementMedic | Kind::DedicatedChain | Kind::Cook
        ) {
            return false;
        }
        if p.kind == Kind::Cook && self.other_lz_runtime.states[&o].stacks == 0 {
            return true;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let mut ts = self.other_lz_allies(o);
        ts.retain(|&t| {
            self.world.abnormal[t as usize] & (buff::ABN_HEAL_FREE | buff::ABN_ALLY_TARGET_FREE)
                == 0
        });
        ts.sort_by_key(|&t| {
            (
                if p.kind == Kind::ElementMedic {
                    -self.world.element[t as usize]
                        .bar
                        .iter()
                        .copied()
                        .fold(Fp::ZERO, |a, v| a + v)
                } else {
                    Fp::ZERO
                },
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
            )
        });
        let first = if p.kind == Kind::DedicatedChain {
            self.other_lz_runtime.states[&o]
                .targets
                .first()
                .copied()
                .filter(|t| ts.contains(t))
        } else {
            ts.first().copied()
        };
        let Some(mut t) = first else {
            return true;
        };
        let mut scale = Fp::ONE;
        let count = if p.kind == Kind::DedicatedChain {
            (p.selected["attack@chain.max_target"] + p.v("attack@chain.extra_value")).floor_int()
                as usize
        } else {
            1
        };
        for _ in 0..count {
            self.heal(o, t, self.world.stats[o as usize].atk.mul(scale));
            if p.kind == Kind::ElementMedic {
                self.healing_element(
                    o,
                    t,
                    self.world.stats[o as usize]
                        .atk
                        .mul(p.selected["ep_heal_ratio"]),
                );
            }
            let pos = self.world.pos[t as usize];
            ts.retain(|&v| v != t);
            let Some(next) = ts.iter().copied().find(|&v| {
                crate::route::distance(pos, self.world.pos[v as usize]) <= Fp::from_data(1.7)
            }) else {
                break;
            };
            t = next;
            if p.kind == Kind::DedicatedChain {
                scale = scale.mul(p.selected["attack@chain.atk_scale"]);
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        true
    }
    pub(crate) fn other_lz_support_scale(&self, t: Uid) -> Fp {
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            if let Some(p) = self.other_lz_plan(o).filter(|p| {
                p.kind == Kind::FoxField
                    && self.other_lz_running(o)
                    && self.multi_target_in_range(o, t)
            }) {
                if self.target_side_matches(o, t, 2) {
                    if let Some(v) = p.selected.get("talent1@damage_scale") {
                        scale = scale.max(Fp::ONE + (*v - Fp::ONE).mul(p.v("scale_delta_to_one")));
                    }
                }
            }
        }
        scale
    }
    pub(crate) fn other_lz_support_protect(&mut self, t: Uid, amount: Fp) -> Fp {
        // A transferred packet is already apportioned; do not transfer it again.
        if self.other_lz_runtime.transferring {
            return amount;
        }
        let owner = self
            .live_ops
            .iter()
            .copied()
            .filter_map(|o| {
                let p = self.other_lz_plan(o)?;
                (p.kind == Kind::TidalGuard
                    && o != t
                    && self.other_lz_running(o)
                    && self.target_side_matches(o, t, 1)
                    && (self.multi_target_in_range(o, t) || self.tokens_extended_scope(o, t)))
                .then(|| (p.v("damage_resistance"), o))
            })
            .max();
        if let Some((ratio, o)) = owner {
            let transfer = amount.mul(ratio);
            self.other_lz_runtime.transferring = true;
            self.deal_damage(o, o, transfer, DamageType::True, Fp::ZERO, Fp::ZERO);
            self.other_lz_runtime.transferring = false;
            amount - transfer
        } else {
            amount
        }
    }
    pub(super) fn other_lz_element_resistance(&self, t: Uid) -> Fp {
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            if let Some(p) = self.other_lz_plan(o).filter(|p| {
                p.kind == Kind::ElementMedic
                    && self.other_lz_running(o)
                    && self.target_side_matches(o, t, 1)
                    && self.multi_target_in_range(o, t)
            }) {
                scale = scale.min(Fp::ONE - p.v("ep_damage_resistance"));
            }
        }
        scale
    }
}
