//! [STUB BuffDuringSkill/PassiveBuffAbility/ThreePartChannelingAnimation]
//! Event-driven reactions, barriers and ordinary damage/healing settlement.
use super::*;
use crate::damage_context::SourceAttackType;

impl<S: Sink> Battle<S> {
    pub(super) fn other_lz_reactive_cast(&mut self, o: Uid, p: &Plan) {
        self.other_lz_runtime.decay.remove(&o);
        match p.kind {
            Kind::ElementBarrier => {
                self.world.element[o as usize].bar.fill(Fp::ZERO);
                self.other_lz_runtime
                    .element_shields
                    .insert(o, p.v("shield_value"));
            }
            Kind::Teleport => {
                let pos = self.world.pos[o as usize];
                for t in self.other_lz_enemies(o) {
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    if self.world.enemy[t as usize].is_some()
                        && self.changeable_motion_mode(t) != 1
                        && self.other_lz_ground_reachable(t, o)
                    {
                        self.release_block(t);
                        self.world.pos[t as usize] = pos;
                        if let Some(st) = self.world.steer[t as usize].as_mut() {
                            st.pos = crate::steering::V2 {
                                x: pos.0.as_f32(),
                                y: pos.1.as_f32(),
                            };
                            st.velocity = crate::steering::V2::ZERO;
                            st.avoid = crate::steering::V2::ZERO;
                        }
                        self.update_enemy_current_tile(t, true);
                    }
                }
            }
            Kind::Flight => {
                self.change_motion_mode(o, 1, false);
                let b = self.other_lz_buff(o, o, "o09_flight", vec![], buff::ABN_BLOCK_FREE);
                if let Some(b) = b {
                    self.world.op[o as usize]
                        .as_mut()
                        .unwrap()
                        .skill_buffs
                        .push(b);
                }
            }
            Kind::Beam => {
                self.other_lz_runtime.states.get_mut(&o).unwrap().next =
                    self.play_time + p.v("attack@cooldown");
            }
            Kind::Overload => {
                let active = self.skill_state(o).unwrap().active.unwrap();
                let d = self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
                    .skill
                    .as_ref()
                    .unwrap()
                    .duration;
                // The text separates normal and overdrive phases without a
                // phase ratio. Use one selected-table duration for each phase.
                self.buffs.insts[active as usize].remaining = Some(d + d);
            }
            _ => {}
        }
    }
    fn other_lz_ground_reachable(&self, t: Uid, o: Uid) -> bool {
        // A blocked enemy's collision centre can sit across a tile edge.
        // Reachability follows its actual root tile, as the ordinary motion host does.
        let Some(start) = self.world.motion[t as usize].current_tile else {
            return false;
        };
        let Some(goal) = self.world.op[o as usize].as_ref().map(|op| op.tile) else {
            return false;
        };
        let mut seen = std::collections::BTreeSet::new();
        let mut todo = vec![start];
        while let Some(c) = todo.pop() {
            if c.row == goal.row && c.col == goal.col {
                return true;
            }
            if !seen.insert((c.row, c.col)) {
                continue;
            }
            for (r, k) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let n = crate::data::Cell {
                    row: c.row + r,
                    col: c.col + k,
                };
                if !seen.contains(&(n.row, n.col))
                    && self
                        .level
                        .tile(n)
                        .is_some_and(|v| v.walkable() && v.height_type == 0)
                {
                    todo.push(n);
                }
            }
        }
        false
    }
    pub(super) fn other_lz_reactive_tick(&mut self) {
        for (o, rate) in std::mem::take(&mut self.other_lz_runtime.decay) {
            if !self.world.alive[o as usize] {
                self.clear_healing_shield(o);
                continue;
            }
            let left = self.healing_shield_amount(o).unwrap_or(Fp::ZERO) - rate.mul(self.dt);
            if left > Fp::ZERO {
                self.grant_healing_shield(o, o, left, left, self.dt + self.dt, None);
                self.other_lz_runtime.decay.insert(o, rate);
            } else {
                self.clear_healing_shield(o);
            }
        }
        let owners: Vec<_> = self.other_lz_runtime.states.keys().copied().collect();
        for o in owners {
            let Some(p) = self
                .other_lz_plan(o)
                .filter(|p| p.kind == Kind::Beam && self.other_lz_running(o))
            else {
                continue;
            };
            let Some(mut s) = self.other_lz_runtime.states.remove(&o) else {
                continue;
            };
            if self.world.abnormal[o as usize]
                & (buff::ABN_STUNNED | buff::ABN_FROZEN | buff::ABN_SLEEP)
                != 0
            {
                s.lock = None;
                s.next = self.play_time + p.v("attack@cooldown");
                if let Some(b) = s.lock_buff.take() {
                    self.remove_buff(b, "beam_interrupted");
                }
            } else if self.play_time >= s.next {
                s.next += p.v("attack@cooldown");
                let ts = self.select_operator_targets(o, usize::MAX);
                if s.lock.is_none_or(|t| !ts.contains(&t)) {
                    if let Some(b) = s.lock_buff.take() {
                        self.remove_buff(b, "beam_retarget");
                    }
                    s.lock = ts.first().copied();
                    s.lock_since = self.play_time;
                }
                if let Some(t) = s.lock {
                    let stacks = ((self.play_time - s.lock_since)
                        .div(p.v("attack@cooldown"))
                        .floor_int())
                    .clamp(0, p.v("attack@max_stack_cnt").floor_int());
                    let scale = p.v("attack@atk_scale_base")
                        + p.v("attack@atk_scale_delta").mul(Fp::from_int(stacks));
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    if let Some(b) = s.lock_buff.take() {
                        self.remove_buff(b, "beam_ramp");
                    }
                    if self.world.alive[t as usize] {
                        s.lock_buff = self.other_lz_buff(
                            o,
                            t,
                            "o09_beam_slow",
                            vec![(
                                Attr::MoveSpeed,
                                F::FinalScaler,
                                Fp::ONE + p.v("attack@move_speed").mul(Fp::from_int(stacks)),
                            )],
                            0,
                        );
                    }
                }
            }
            self.other_lz_runtime.states.insert(o, s);
        }
    }
    pub(super) fn other_lz_reactive_finish(&mut self, o: Uid, why: &str) {
        let Some(p) = self.other_lz_plan(o) else {
            return;
        };
        if p.kind == Kind::HitStackEnd && matches!(why, "time_up" | "text_end") {
            for t in self.other_lz_surrounding(o) {
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if p.kind == Kind::Flight {
            self.change_motion_mode(o, 0, true);
        }
        if p.kind == Kind::Overheal {
            self.other_lz_runtime
                .decay
                .insert(o, p.v("dynamic_dec_per_sec"));
        }
        if p.kind == Kind::ProjectileField {
            let ids: Vec<_> = self
                .projectiles
                .iter()
                .filter(|q| {
                    q.source.is_some_and(|v| self.target_side_matches(o, v, 2))
                        && self.other_lz_pos_in_range(o, q.pos)
                })
                .map(|q| q.id)
                .collect();
            self.projectiles.retain(|q| !ids.contains(&q.id));
            let ids: Vec<_> = self
                .line_projectiles
                .iter()
                .filter(|q| {
                    self.target_side_matches(o, q.source, 2) && self.other_lz_pos_in_range(o, q.pos)
                })
                .map(|q| q.id)
                .collect();
            self.line_projectiles.retain(|q| !ids.contains(&q.id));
        }
        self.other_lz_runtime.element_shields.remove(&o);
        if let Some(s) = self.other_lz_runtime.states.get_mut(&o) {
            let bs = [s.stack_buff.take(), s.lock_buff.take()];
            for b in bs.into_iter().flatten() {
                self.remove_buff(b, "o09_reactive_end");
            }
        }
    }
    pub(crate) fn other_lz_element(&mut self, t: Uid, amount: Fp) -> Fp {
        let amount = amount.mul(self.other_lz_element_resistance(t));
        if amount <= Fp::ZERO {
            return amount;
        }
        if let Some(p) = self
            .other_lz_plan(t)
            .filter(|p| p.kind == Kind::ElementCounter && self.other_lz_running(t))
        {
            let need = self
                .other_lz_runtime
                .states
                .get(&t)
                .is_some_and(|s| s.stack_buff.is_none());
            if need {
                let b = self.other_lz_buff(
                    t,
                    t,
                    "o09_element_atk",
                    vec![(Attr::Atk, F::Multiplier, p.v("atk"))],
                    0,
                );
                self.other_lz_runtime.states.get_mut(&t).unwrap().stack_buff = b;
            }
        }
        let Some(shield) = self.other_lz_runtime.element_shields.get_mut(&t) else {
            return amount;
        };
        let used = (*shield).min(amount);
        *shield -= used;
        amount - used
    }
    pub(crate) fn other_lz_evade(&mut self, src: Uid, t: Uid, d: DamageType) -> bool {
        if !matches!(d, DamageType::Physical | DamageType::Magical)
            || !self.target_side_matches(t, src, 2)
        {
            return false;
        }
        let Some(p) = self.other_lz_plan(t).filter(|p| p.kind == Kind::Flight) else {
            return false;
        };
        let _ = p;
        if self.other_lz_running(t) || !self.skill_ready(t) {
            return false;
        }
        self.other_lz_runtime.receiving.insert(t);
        let result = self.cast_skill(t, "auto");
        self.other_lz_runtime.receiving.remove(&t);
        result
    }
    pub(crate) fn other_lz_reactive_damage(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        _d: DamageType,
        attack: Option<SourceAttackType>,
    ) {
        if !attack.is_some_and(|a| a.bits() & 3 != 0)
            || src.is_none_or(|o| !self.target_side_matches(t, o, 2))
        {
            return;
        }
        let Some(p) = self.other_lz_plan(t).filter(|_| self.other_lz_running(t)) else {
            return;
        };
        if p.kind == Kind::HitStackEnd {
            let (n, old) = {
                let s = self.other_lz_runtime.states.get_mut(&t).unwrap();
                s.stacks = (s.stacks + 1).min(p.v("max_stack_cnt").floor_int());
                (s.stacks, s.stack_buff.take())
            };
            if let Some(b) = old {
                self.remove_buff(b, "o09_hit_stack");
            }
            let b = self.other_lz_buff(
                t,
                t,
                "o09_hit_atk",
                vec![(Attr::Atk, F::Multiplier, p.v("atk").mul(Fp::from_int(n)))],
                0,
            );
            self.other_lz_runtime.states.get_mut(&t).unwrap().stack_buff = b;
        }
        if matches!(p.kind, Kind::Counter | Kind::ElementCounter) {
            let ready = self.other_lz_runtime.states[&t].ready;
            if self.play_time < ready {
                return;
            }
            self.other_lz_runtime.states.get_mut(&t).unwrap().ready = self.play_time
                + p.v(if p.kind == Kind::Counter {
                    "cooldown"
                } else {
                    "aoe_cd"
                });
            let mut targets = if p.kind == Kind::ElementCounter {
                self.other_lz_surrounding(t)
            } else {
                self.other_lz_enemies(t)
            };
            if p.kind == Kind::Counter {
                targets.truncate(p.v("max_target").floor_int() as usize);
            } else {
                targets.retain(|&v| {
                    self.world.enemy[v as usize].is_some() && self.changeable_motion_mode(v) != 1
                });
            }
            for v in targets {
                if p.kind == Kind::Counter {
                    self.active_attack_deliver(
                        t,
                        v,
                        1,
                        Fp::ONE,
                        self.world.attack[t as usize].unwrap().damage_type,
                        false,
                    );
                } else {
                    self.deal_damage(
                        t,
                        v,
                        self.world.stats[t as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.element_damage(t, v, 4, p.v("ep_damage_ratio"));
                }
            }
        }
    }
    pub(super) fn other_lz_reactive_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if !matches!(
            p.kind,
            Kind::Overheal
                | Kind::Teleport
                | Kind::Flight
                | Kind::BurstConversion
                | Kind::RandomTriple
                | Kind::ProjectileField
                | Kind::Overload
        ) {
            return false;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let mut ts = self.select_operator_targets(o, usize::MAX);
        if ts.is_empty() {
            return true;
        }
        let elapsed = self.play_time - self.other_lz_runtime.states[&o].start;
        let duration = self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
            .skill
            .as_ref()
            .unwrap()
            .duration;
        let random =
            p.kind == Kind::RandomTriple || p.kind == Kind::Overload && elapsed >= duration;
        let times = if p.kind == Kind::RandomTriple || p.kind == Kind::Flight {
            3
        } else if random {
            4
        } else {
            1
        };
        ts.truncate(if random { ts.len() } else { p.targets });
        self.world.op_cast[o as usize] = None;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        for _ in 0..times {
            let selected = if random {
                vec![ts[self.roll_index(ts.len())]]
            } else {
                ts.clone()
            };
            for t in selected {
                let dtype = match p.kind {
                    Kind::Teleport | Kind::RandomTriple => DamageType::Magical,
                    Kind::BurstConversion
                        if self.world.element[t as usize].until[4] > self.play_time =>
                    {
                        DamageType::Elemental
                    }
                    _ => self.world.attack[o as usize].unwrap().damage_type,
                };
                let scale = match p.kind {
                    Kind::Overheal => p.v("attack@s2_atk_scale"),
                    Kind::RandomTriple => p.v("attack@atk_scale"),
                    Kind::Overload if random => p.v("attack@atk_scale_ol"),
                    _ => Fp::ONE,
                };
                self.active_attack_deliver(o, t, 1, scale, dtype, true);
                if p.kind == Kind::RandomTriple {
                    self.deal_damage(o, o, p.v("value"), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                }
            }
        }
        if p.kind == Kind::Overheal {
            let amount = self.world.stats[o as usize]
                .max_hp
                .mul(p.v("attack@hp_ratio"));
            let missing = self.world.stats[o as usize].max_hp - self.world.hp[o as usize];
            self.heal(o, o, amount);
            let excess = (amount - missing).max(Fp::ZERO);
            self.stack_healing_shield(
                o,
                excess,
                self.world.stats[o as usize].max_hp.mul(p.v("max_hp_ratio")),
                Fp::from_int(1000000),
            );
        }
        true
    }
    fn other_lz_surrounding(&self, o: Uid) -> Vec<Uid> {
        // "周围" has no stated radius; use the adjacent 3x3 square.
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize] && self.target_side_matches(o, t, 2) && {
                    let a = self.world.pos[o as usize];
                    let b = self.world.pos[t as usize];
                    (a.0 - b.0).abs() <= Fp::from_data(1.5)
                        && (a.1 - b.1).abs() <= Fp::from_data(1.5)
                }
            })
            .collect()
    }
    fn other_lz_pos_in_range(&self, o: Uid, pos: (Fp, Fp)) -> bool {
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return false;
        };
        let c = crate::world::World::cell_of(pos);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let n = (c.row * self.level.width + c.col) as usize;
        op.range_bits
            .get(n / 64)
            .is_some_and(|b| b & (1 << (n % 64)) != 0)
    }
    pub(crate) fn other_lz_projectile_scale(&self, src: Option<Uid>, pos: (Fp, Fp)) -> Fp {
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            if let Some(p) = self
                .other_lz_plan(o)
                .filter(|p| p.kind == Kind::ProjectileField && self.other_lz_running(o))
            {
                if src.is_some_and(|s| self.target_side_matches(o, s, 2))
                    && self.other_lz_pos_in_range(o, pos)
                {
                    scale = scale.min(p.v("projectile_move_scale"));
                }
            }
        }
        scale
    }
}
