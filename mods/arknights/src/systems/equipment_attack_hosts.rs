//! [STUB EquipmentAttackHosts] Ordinary damage, skill, SP and ammo consumers.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_attack_hosts::{Kind, Plan},
    event::Sink,
    evidence::{AttributeBinding, AttributeOperation, EffectBinding, EffectCondition, EffectWindow, WindowPhase},
    fp::Fp,
    world::{OpHit, Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Runtime {
    states: BTreeMap<Uid, State>,
    held: BTreeMap<(Uid, &'static str), u32>,
    deployed: BTreeSet<usize>,
    respawn_used: BTreeSet<usize>,
    delayed: Vec<Extra>,
    marks: BTreeMap<Uid, Vec<u32>>,
}
#[derive(Default)]
struct State {
    tail_window: Option<(EffectBinding, EffectWindow, u32)>,
    skill: bool,
    tail: Option<Fp>,
    ammo: u32,
    arcane: u32,
    hits: BTreeMap<Uid, u32>,
    guard: bool,
    extra_pen: Fp,
}
struct Extra {
    owner: Uid,
    targets: Vec<Uid>,
    due: Fp,
    penetration: Fp,
}
impl<S: Sink> Battle<S> {
    fn module_attack_plans(&self, o: Uid) -> Vec<Plan> {
        self.world.op[o as usize]
            .as_ref()
            .map(|op| {
                self.ops[op.template as usize]
                    .equipment_attack_hosts
                    .clone()
            })
            .unwrap_or_default()
    }
    fn module_attack_mode(&self, o: Uid, modes: &[u8]) -> bool {
        if modes.is_empty() {
            return true;
        }
        let mode = match self.world.comp[o as usize].as_ref() {
            Some(c) if c.mode_known => Some(c.mode),
            Some(_) => None,
            None => self.world.op[o as usize]
                .as_ref()
                .and_then(|op| self.ops[op.template as usize].default_mode_index),
        };
        mode.is_some_and(|m| modes.contains(&m))
    }
    pub(crate) fn equipment_attack_heal_scale(&self, o: Uid) -> Fp {
        self.module_attack_plans(o)
            .into_iter()
            .fold(Fp::ONE, |out, p| match p.kind {
                Kind::ReceivedDeployHeal {
                    received, modes, ..
                } if self.module_attack_mode(o, &modes) => out.mul(received),
                _ => out,
            })
    }
    fn module_attack_running(&self, o: Uid) -> bool {
        self.equipment_attack_host_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.skill)
            || self.skill_state(o).is_some_and(|s| s.active.is_some())
    }
    fn module_attack_roll(&mut self, p: f64) -> bool {
        self.rng_rolls += 1;
        self.rng.next_f64() < p.clamp(0.0, 1.0)
    }
    fn module_attack_hold(
        &mut self,
        o: Uid,
        key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) {
        self.module_attack_hold_bound(o, key, mods, None);
    }
    fn module_attack_hold_bound(
        &mut self, o: Uid, key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>, binding: Option<EffectBinding>,
    ) {
        if let Some(&b) = self.equipment_attack_host_runtime.held.get(&(o, key)) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "module_attack_stats_refresh");
        }
        if mods.is_empty() {
            self.equipment_attack_host_runtime.held.remove(&(o, key));
            return;
        }
        let mut spec = BuffSpec::simple(key, SourceKind::Talent, None, mods);
        spec.evidence = binding;
        let spec = self.buffs.register(spec);
        if let Some(b) = self.add_buff(spec, o, Some(o)) {
            self.equipment_attack_host_runtime.held.insert((o, key), b);
        }
    }
    pub(crate) fn equipment_attack_deploy(&mut self, o: Uid) {
        if let Some(op) = self.world.op[o as usize].as_ref() {
            self.equipment_attack_host_runtime
                .deployed
                .insert(op.template as usize);
        }
        self.equipment_attack_host_runtime
            .states
            .entry(o)
            .or_default();
        // [STUB PassiveBuffAbility/TriggerAbility] ON_BUFF_START fires the
        // selected resource's authored extra Heal once at actual deployment.
        for p in self.module_attack_plans(o) {
            if let Kind::ReceivedDeployHeal { scale, modes, .. } = p.kind {
                if !self.module_attack_mode(o, &modes) {
                    continue;
                }
                let cell = World::cell_of(self.world.pos[o as usize]);
                let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
                let (dr, dc) = super::deploy::rotate(0, 1, dir);
                let front = (cell.row + dr, cell.col + dc);
                let mut targets: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        t != o
                            && self.world.alive[t as usize]
                            && self.world.side[t as usize] == self.world.side[o as usize]
                            && self.world.unit_meta[t as usize].actual_character
                            && self.world.unit_meta[t as usize].token_host.is_none()
                            && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE == 0
                            && self.multi_target_in_range(o, t)
                    })
                    .collect();
                targets.sort_by_key(|&t| {
                    let p = World::cell_of(self.world.pos[t as usize]);
                    (u8::from((p.row, p.col) != front), t)
                });
                if let Some(&t) = targets.first() {
                    self.heal(o, t, self.world.stats[o as usize].atk.mul(scale));
                }
            }
        }
    }
    pub(crate) fn equipment_attack_first_cost_delta(&self,ti:usize)->i64{
        if self.equipment_attack_host_runtime.deployed.contains(&ti){return 0;}
        self.ops[ti].equipment_attack_hosts.iter().filter_map(|p|if let Kind::FirstDeployCost{delta}=p.kind{Some(delta)}else{None}).sum()
    }
    /// Called exactly once by the actual card recycle path. The native card
    /// Buff is authored at first deployment, so any first departure consumes it.
    pub(crate) fn equipment_attack_respawn(&mut self, o: Uid, normal: Fp) -> Fp {
        let normal=self.equipment_wave48_b_respawn(o,normal);
        let Some(t) = self.world.op[o as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return normal;
        };
        if self.equipment_attack_host_runtime.respawn_used.contains(&t) {
            return normal;
        }
        let plans = self.module_attack_plans(o);
        let scale = plans.iter().find_map(|p| match p.kind {
            Kind::ArtsGrowth { respawn, .. } | Kind::ArtsGrowthAux { respawn, .. } => Some(respawn),
            _ => None,
        });
        if let Some(scale) = scale {
            self.equipment_attack_host_runtime.respawn_used.insert(t);
            normal.mul(scale)
        } else {
            normal
        }
    }
    fn equipment_attack_clear_mark(&mut self, o: Uid) {
        for id in self
            .equipment_attack_host_runtime
            .marks
            .remove(&o)
            .unwrap_or_default()
        {
            self.remove_buff(id, "controlled_mark_source_stopped");
        }
    }
    pub(crate) fn equipment_attack_skill_start(&mut self, o: Uid) {
        self.module_tail_endpoint(o, true);
        self.runtime_module_skill_started(o);
        self.equipment_attack_clear_mark(o);
        let st = self
            .equipment_attack_host_runtime
            .states
            .entry(o)
            .or_default();
        st.skill = true;
        st.tail = None;
        st.ammo = 0;
        st.hits.clear();
        self.equipment_attack_refresh(o);
    }
    pub(crate) fn equipment_attack_skill_finish(&mut self, o: Uid) {
        self.module_tail_endpoint(o, true);
        self.runtime_module_skill_finished(o);
        self.equipment_attack_clear_mark(o);
        let departing = self.finishing_units.contains(&o) || !self.world.alive[o as usize];
        let tail = self
            .module_attack_plans(o)
            .iter()
            .filter_map(|p| {
                if let Kind::SkillTailAttack { tail, .. } = p.kind {
                    Some(tail)
                } else {
                    None
                }
            })
            .max();
        let st = self
            .equipment_attack_host_runtime
            .states
            .entry(o)
            .or_default();
        st.skill = false;
        // [STUB PassiveBuffAbility] Owner departure ends the effect; it is
        // not an ordinary skill completion that creates a new tail.
        st.tail = if departing { None } else { tail.map(|t| self.play_time + t) };
        st.ammo = 0;
        st.hits.clear();
        self.equipment_attack_refresh(o);
        if self.evidence.is_some() {
            if let Some(&id) = self.equipment_attack_host_runtime.held.get(&(o, "module_skill_tail_attack")) {
                if let (Some(mut binding), Some(deadline)) = (self.buffs.spec_of(id).evidence.clone(),
                    self.equipment_attack_host_runtime.states.get(&o).and_then(|s| s.tail)) {
                    binding.condition = Some(EffectCondition::flag("skill_completed_for_tail", true));
                    // [STUB PassiveBuffAbility] This no-life holder is kept
                    // by the real tail state; observe its deadline, never
                    // substitute the birth Buff's unrelated timer.
                    let window = EffectWindow { instance: id as u64, clause: "duration".into(),
                        start: self.play_time, deadline, phase: WindowPhase::Start };
                    self.evidence_window(o, o, &binding, window.clone());
                    self.equipment_attack_host_runtime.states.get_mut(&o).unwrap().tail_window =
                        Some((binding, window, id));
                }
            }
        }
    }
    fn module_tail_endpoint(&mut self, o: Uid, cancel: bool) {
        let receipt = self.equipment_attack_host_runtime.states.get_mut(&o)
            .and_then(|s| s.tail_window.take());
        if let Some((binding, mut window, _)) = receipt {
            window.phase = if !cancel && self.play_time >= window.deadline {
                WindowPhase::End
            } else { WindowPhase::Cancel };
            self.evidence_window(o, o, &binding, window);
        }
    }
    pub(crate) fn equipment_attack_ammo_consumed(&mut self, o: Uid, count: u32) {
        self.equipment_attack_host_runtime
            .states
            .entry(o)
            .or_default()
            .ammo += count;
        self.equipment_projectile_ammo_consumed(o, count);
    }
    fn module_attack_arcane(&self, o: Uid) -> Option<(Fp, u32)> {
        let plans = self.module_attack_plans(o);
        plans
            .iter()
            .find_map(|p| {
                if let Kind::ArtsGrowth { step, max, .. } = p.kind {
                    Some((step, max))
                } else {
                    None
                }
            })
            .or_else(|| {
                plans.iter().find_map(|p| {
                    if let Kind::ArtsGrowthAux { step, max, .. } = p.kind {
                        Some((step, max))
                    } else {
                        None
                    }
                })
            })
    }
    pub(crate) fn equipment_attack_formula(
        &mut self,
        o: Uid,
        t: Uid,
        dtype: DamageType,
        normal: bool,
    ) -> (Fp, Fp, Fp) {
        if self
            .equipment_attack_host_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.guard)
        {
            let pen = self
                .equipment_attack_host_runtime
                .states
                .get(&o)
                .map_or(Fp::ZERO, |s| s.extra_pen);
            return (Fp::ONE, Fp::ZERO, if normal { pen } else { Fp::ZERO });
        }
        let mut scale = self.equipment_wave48_c_attack_scale(o,t).mul(self.equipment_native_attack_scale(o,t,normal)).mul(if normal{self.equipment_wave46_front(o,t).0}else{Fp::ONE});
        scale=scale.mul(if normal{self.equipment_wave46_same_skill_scale(o)}else{Fp::ONE});
        scale=scale.mul(if normal{self.equipment_wave48_b_attack_scale(o,t)}else{Fp::ONE});
        if matches!(dtype,DamageType::Physical|DamageType::Magical){scale=scale.mul(self.goal54_attack_scale(o,t));}
        let mut ratio = self.equipment_wave48_c_pen(o,t,dtype).max(self.wave54_pen(o,t,dtype));
        let mass = self.effective_enemy_mass(t);
        let running = self.module_attack_running(o);
        for p in self.module_attack_plans(o) {
            match p.kind {
                // [STUB FilterByTargetHpRatio/AtkScaleUp] This selected full
                // description says strict “低于”; consume its native carrier
                // once and compare pre-packet HP, leaving generic LE intact.
                Kind::TargetHpAttack { below_percent, scale:s } if normal
                    // Cross-multiply the displayed percent in i128: no ratio
                    // quantization, division, tolerance or large-HP overflow.
                    &&(self.world.hp[t as usize].raw() as i128)*100*(Fp::ONE.raw() as i128)
                        <(self.world.stats[t as usize].max_hp.raw() as i128)*(below_percent.raw() as i128)=>scale=scale.mul(s),
                Kind::RangedOrUnarmed { scale: s }
                    if normal
                        && self.world.enemy[t as usize]
                            .is_some_and(|e| matches!(e.apply_way, 0 | 2)) =>
                {
                    scale = scale.mul(s)
                }
                Kind::FrontCritical {
                    prob,
                    front_prob,
                    scale: s,
                } if normal => {
                    let from = World::cell_of(self.world.pos[o as usize]);
                    let to = World::cell_of(self.world.pos[t as usize]);
                    let dir = self.world.op[o as usize]
                        .as_ref()
                        .map(|o| o.range_dir)
                        .unwrap_or(crate::snapshot::Direction::Right);
                    let front = [1, 2].into_iter().any(|n| {
                        let (r, c) = super::deploy::rotate(0, n, dir);
                        to.row == from.row + r && to.col == from.col + c
                    });
                    if self.module_attack_roll(if front { front_prob } else { prob }) {
                        scale = scale.mul(s);
                    }
                }
                Kind::HeavyScale {
                    mass: gate,
                    scale: s,
                } if normal && mass >= gate => scale = scale.mul(s),
                Kind::HeavyExtra {
                    mass: gate,
                    penetration,
                    ..
                } if normal && dtype == DamageType::Physical && mass >= gate => {
                    ratio += penetration
                }
                Kind::SkillTargetHits { hits, scale: s, .. }
                    if running
                        && self
                            .equipment_attack_host_runtime
                            .states
                            .get(&o)
                            .and_then(|s| s.hits.get(&t))
                            .copied()
                            .unwrap_or(0)
                            < hits =>
                {
                    scale = scale.mul(s)
                }
                _ => {}
            }
        }
        (scale, ratio, self.equipment_wave46_penetrate(o)+self.goal54_fixed_pen(o,dtype))
    }
    pub(crate) fn equipment_attack_magical_scale(&self, o: Option<Uid>, dtype: DamageType) -> Fp {
        let Some(o) = o.filter(|_| dtype == DamageType::Magical) else {
            return Fp::ONE;
        };
        self.module_attack_arcane(o).map_or(Fp::ONE, |(step, max)| {
            Fp::ONE
                + step.mul(Fp::from_int(
                    self.equipment_attack_host_runtime
                        .states
                        .get(&o)
                        .map_or(0, |s| s.arcane)
                        .min(max) as i64,
                ))
        })
    }
    /// Skill origin is supplied by the ordinary skill emitter, not guessed
    /// from the owner's active window (a normal attack is not skill damage).
    pub(crate) fn equipment_attack_skill_scale(&self, o: Uid, skill_damage: bool) -> Fp {
        if !skill_damage {
            return Fp::ONE;
        }
        self.module_attack_plans(o).iter().fold(Fp::ONE, |out, p| {
            if let Kind::SkillDamage { scale } = p.kind {
                out.mul(scale)
            } else {
                out
            }
        }).mul(self.equipment_skill_damage_scale(o))
    }
    /// [STUB AuraAbility/ON_OWNER_KILLED] The actual committed enemy death,
    /// independent of killer; one upgraded full clause owns its hidden helper.
    pub(crate) fn equipment_attack_enemy_death(&mut self, t: Uid) {
        if self.world.enemy[t as usize].is_none() {
            return;
        }
        let target = World::cell_of(self.world.pos[t as usize]);
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || self.world.side[o as usize] == self.world.side[t as usize]
            {
                continue;
            }
            let plans = self.module_attack_plans(o);
            let plan = plans
                .iter()
                .find(|p| matches!(p.kind, Kind::NearbyDeathSp { .. }))
                .or_else(|| {
                    plans
                        .iter()
                        .find(|p| matches!(p.kind, Kind::NearbyDeathSpAux { .. }))
                });
            let Some(p) = plan else {
                continue;
            };
            let Some(op) = self.world.op[o as usize].as_ref() else {
                continue;
            };
            let dir = op.range_dir;
            let origin = World::cell_of(self.world.pos[o as usize]);
            if !p.grids.as_ref().is_some_and(|g| {
                g.iter().any(|&(r, c)| {
                    let (r, c) = super::deploy::rotate(r, c, dir);
                    target.row == origin.row + r && target.col == origin.col + c
                })
            }) {
                continue;
            }
            let (own, other) = match p.kind {
                Kind::NearbyDeathSp { own, other } => (own, other),
                Kind::NearbyDeathSpAux { other } => (Fp::ZERO, other),
                _ => continue,
            };
            if own != Fp::ZERO {
                self.modify_entity_sp(o, own, false, "module_nearby_enemy_death_sp");
            }
            if other != Fp::ZERO {
                let allies: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&a| {
                        a != o
                            && self.world.alive[a as usize]
                            && self.world.side[a as usize] == self.world.side[o as usize]
                            && self.world.unit_meta[a as usize].actual_character
                            && self.world.unit_meta[a as usize].token_host.is_none()
                            && self.world.op[a as usize].as_ref().is_some_and(|op| {
                                self.ops[op.template as usize].profession == "PIONEER"
                                    && op.skill.is_some()
                            })
                    })
                    .collect();
                if !allies.is_empty() {
                    let a = allies[self.roll_index(allies.len())];
                    self.modify_entity_sp(a, other, false, "module_other_vanguard_death_sp");
                }
            }
        }
    }
    pub(crate) fn equipment_attack_taken(&mut self, _source: Option<Uid>, o: Uid, attack: bool) {
        // The prose says attacks, not enemy attacks: allied attacks (for
        // example an ally's HP-costing attack packets) use the same trigger.
        if !attack {
            return;
        }
        let plans = self.module_attack_plans(o);
        let full = plans.iter().find_map(|p| {
            if let Kind::TakenSp { sp, extra, prob } = p.kind {
                Some((sp, extra, prob))
            } else {
                None
            }
        });
        if let Some((sp, extra, prob)) = full {
            self.modify_entity_sp(o, sp, false, "module_taken_sp");
            let cell = World::cell_of(self.world.pos[o as usize]);
            // The prose leaves equal-choice ordering unspecified: choose
            // uniformly among live adjacent friendly SP controllers.
            let mut friends: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&a| {
                    let p = World::cell_of(self.world.pos[a as usize]);
                    a != o
                        && self.world.alive[a as usize]
                        && self.world.side[a as usize] == self.world.side[o as usize]
                        && (p.row - cell.row).abs() <= 1
                        && (p.col - cell.col).abs() <= 1
                        && self.world.op[a as usize]
                            .as_ref()
                            .is_some_and(|o| o.skill.is_some())
                })
                .collect();
            friends.sort_unstable();
            friends.dedup();
            if !friends.is_empty() {
                let n = if friends.len() == 1 {
                    0
                } else {
                    self.rng_rolls += 1;
                    (self.rng.next_f64() * friends.len() as f64) as usize
                };
                self.modify_entity_sp(friends[n], sp, false, "module_taken_adjacent_sp");
            }
            if self.module_attack_roll(prob) {
                self.modify_entity_sp(o, extra, false, "module_taken_extra_sp");
            }
        } else {
            for p in plans {
                if let Kind::TakenExtra { sp, prob } = p.kind {
                    if self.module_attack_roll(prob) {
                        self.modify_entity_sp(o, sp, false, "module_taken_extra_sp");
                    }
                }
            }
        }
    }
    /// One call at the real normal-attack spell, before per-target packets.
    /// The native MultiMeleeAttack supplies the extra spell delay; the queue
    /// follows the same selected target set and real battle play clock.
    pub(crate) fn equipment_attack_normal_spell(&mut self, o: Uid, targets: &[Uid]) {
        self.wave54_spell(o,targets);
        self.mode54_spell(o,targets);
        if targets.is_empty()
            || self
                .equipment_attack_host_runtime
                .states
                .get(&o)
                .is_some_and(|s| s.guard)
        {
            return;
        }
        let plans = self.module_attack_plans(o);
        if let Some((prob, add, penetration, delay)) = plans.iter().find_map(|p| {
            if let Kind::ExtraAttack {
                prob,
                prob_add,
                penetration,
                delay,
            } = p.kind
            {
                Some((prob, prob_add, penetration, delay))
            } else {
                None
            }
        }) {
            let spent = if self.module_attack_running(o) {
                self.equipment_attack_host_runtime
                    .states
                    .get(&o)
                    .map_or(0, |s| s.ammo)
            } else {
                0
            };
            if self.module_attack_roll(prob + add * spent as f64) {
                self.equipment_attack_host_runtime.delayed.push(Extra {
                    owner: o,
                    targets: targets.to_vec(),
                    due: self.play_time + delay,
                    penetration,
                });
            }
        }
    }
    pub(crate) fn equipment_attack_damage_done(
        &mut self,
        source: Option<Uid>,
        t: Uid,
        dtype: DamageType,
        damage: Fp,
    ) {
        self.equipment_native_attack_damage(source,t,damage);
        let Some(o) = source.filter(|&o| {
            damage > Fp::ZERO && self.world.side[o as usize] != self.world.side[t as usize]
        }) else {
            return;
        };
        if dtype == DamageType::Magical {
            if let Some((_, max)) = self.module_attack_arcane(o) {
                let st = self
                    .equipment_attack_host_runtime
                    .states
                    .entry(o)
                    .or_default();
                st.arcane = (st.arcane + 1).min(max);
            }
        }
        if self.module_attack_running(o) {
            for p in self.module_attack_plans(o) {
                if let Kind::SkillTargetHits { hits, slow, .. } = p.kind {
                    let st = self
                        .equipment_attack_host_runtime
                        .states
                        .entry(o)
                        .or_default();
                    let n = st.hits.entry(t).or_default();
                    let slow_on = *n < hits;
                    *n += 1;
                    if slow_on {
                        self.literal_cc_status(o, t, "sluggish", slow);
                    }
                    break;
                }
            }
        }
    }
    pub(crate) fn equipment_attack_normal_hit(
        &mut self,
        o: Option<Uid>,
        t: Uid,
        normal: bool,
        damage: Fp,
    ) {
        self.equipment_native_attack_hit(o,t,normal);
        let Some(o) = o.filter(|&o| {
            normal
                && damage > Fp::ZERO
                && self.world.alive[o as usize]
                && self.world.side[o as usize] != self.world.side[t as usize]
        }) else {
            return;
        };
        if self
            .equipment_attack_host_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.guard)
        {
            return;
        }
        for p in self.module_attack_plans(o) {
            let extra = match p.kind {
                Kind::HeavyExtra {
                    mass,
                    penetration,
                    extra,
                } if self.effective_enemy_mass(t) >= mass => {
                    Some((extra, DamageType::Physical, penetration))
                }
                Kind::ArtsGrowth { append, .. } => Some((append, DamageType::Magical, Fp::ZERO)),
                _ => None,
            };
            if let Some((scale, dtype, pen)) = extra {
                self.equipment_attack_host_runtime
                    .states
                    .entry(o)
                    .or_default()
                    .guard = true;
                // Attached damage does not create another attack spell. Its
                // specified penetration remains on this ordinary damage packet.
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(scale),
                    dtype,
                    pen,
                    Fp::ZERO,
                );
                if let Some(st) = self.equipment_attack_host_runtime.states.get_mut(&o) {
                    st.guard = false;
                }
            }
        }
    }
    pub(crate) fn equipment_attack_controlled_mark(
        &mut self,
        o: Uid,
    ) -> Option<Result<Option<Uid>, String>> {
        let ti = self.world.op[o as usize].as_ref()?.template as usize;
        let ability = self.ops[ti].equipment_controlled_marks.first().cloned()?;
        self.equipment_attack_clear_mark(o);
        Some((|| {
            let target = match &ability.selector {
                crate::equipment_attack_hosts::ControlledSelector::Native(selector) => self
                    .find_selector_targets_rng(o, o, selector, &[])?
                    .first()
                    .copied(),
                crate::equipment_attack_hosts::ControlledSelector::AttackRangeChoice {
                    source_post: 27,
                } => self.select_operator_target(o).map(|s| s.0),
                _ => return Err("controlled marker selector profile unsupported".into()),
            };
            if let Some(t) = target {
                for b in ability.buffs {
                    let spec =
                        super::components::spec_of(&b, SourceKind::Skill, &mut self.programs);
                    let spec = self.buffs.register(spec);
                    if let Some(id) = self.add_buff(spec, t, Some(o)) {
                        self.equipment_attack_host_runtime
                            .marks
                            .entry(o)
                            .or_default()
                            .push(id);
                    }
                }
            }
            Ok(target)
        })())
    }
    pub(crate) fn equipment_attack_ammo_bonus(&self, o: Uid) -> u32 {
        self.module_attack_plans(o)
            .iter()
            .map(|p| match p.kind {
                Kind::AmmoStats { per, cap, .. } => {
                    let count = self
                        .live_ops
                        .iter()
                        .copied()
                        .filter(|&a| {
                            self.world.alive[a as usize]
                                && self.world.side[a as usize] == self.world.side[o as usize]
                                && self.world.unit_meta[a as usize].actual_character
                                && self.world.unit_meta[a as usize].token_host.is_none()
                                && p.members.contains(&self.world.unit_meta[a as usize].id)
                        })
                        .count() as u32;
                    per.saturating_mul(count.min(cap))
                }
                _ => 0,
            })
            .sum()
    }
    pub(crate) fn equipment_attack_evade(&mut self, o: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) || !self.ammo_active(o) {
            return false;
        }
        let mut probability = 0.0f64;
        if let (Some(left), Some(capacity)) = (self.ammo_remaining(o), self.ammo_capacity(o)) {
            for p in self.module_attack_plans(o) {
                if let Kind::AmmoStats { evade, ratio, .. } = p.kind {
                    if Fp::from_int(left as i64) >= Fp::from_int(capacity as i64).mul(ratio) {
                        probability = probability.max(evade);
                    }
                }
            }
        }
        probability > 0.0 && self.module_attack_roll(probability)
    }
    fn equipment_attack_refresh(&mut self, o: Uid) {
        if !self.world.alive[o as usize] {
            return;
        }
        let running = self.module_attack_running(o);
        let tail = self
            .equipment_attack_host_runtime
            .states
            .get(&o)
            .and_then(|s| s.tail)
            .is_some_and(|end| self.play_time < end);
        for p in self.module_attack_plans(o) {
            match p.kind {
                Kind::SkillTailAttack { attack, extra, ref extra_key, .. } => {
                    let binding = if self.evidence.is_some() && (running || tail) {
                        p.source_talent.and_then(|index| {
                            let op = self.world.op[o as usize].as_ref()?;
                            let mut binding = EffectBinding::talent(&self.ops[op.template as usize].char_id,
                                index, "PassiveBuffAbility.SkillAttackTail");
                            binding.condition = Some(EffectCondition::flag(
                                if running { "skill_active" } else { "skill_tail_active" }, true));
                            binding.attributes.push(if running {
                                AttributeBinding { attribute: Attr::Atk, formula: FormulaItem::Multiplier,
                                    keys: vec!["atk".into(), extra_key.to_string()], operation: AttributeOperation::Add }
                            } else { AttributeBinding::direct(Attr::Atk, FormulaItem::Multiplier, "atk") });
                            Some(binding)
                        })
                    } else { None };
                    self.module_attack_hold_bound(o, "module_skill_tail_attack",
                        if running || tail { vec![(Attr::Atk, FormulaItem::Multiplier,
                            attack + if running { extra } else { Fp::ZERO })] } else { vec![] }, binding);
                },
                Kind::AmmoStats { attack, .. } => self.module_attack_hold(
                    o,
                    "module_ammo_skill_attack",
                    if self.ammo_active(o) {
                        vec![(Attr::Atk, FormulaItem::Multiplier, attack)]
                    } else {
                        vec![]
                    },
                ),
                Kind::RangeEnemySpeed { count, speed } => {
                    let found = self.live_hostiles().iter()
                        .copied()
                        .filter(|&t| {
                            self.world.alive[t as usize] && self.multi_target_in_range(o, t)
                        })
                        .count() as u32;
                    self.module_attack_hold(
                        o,
                        "module_range_enemy_speed",
                        if found >= count {
                            vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)]
                        } else {
                            vec![]
                        },
                    );
                }
                _ => {}
            }
        }
        if self.equipment_attack_host_runtime.states.get(&o).and_then(|s| s.tail_window.as_ref())
            .is_some_and(|(_, _, id)| self.buffs.insts[*id as usize].finished) {
            self.module_tail_endpoint(o, false);
        }
    }
    pub(crate) fn equipment_attack_tick(&mut self) {
        for o in self.live_ops.clone() {
            self.equipment_attack_refresh(o);
        }
        let queue = std::mem::take(&mut self.equipment_attack_host_runtime.delayed);
        for extra in queue {
            if extra.due > self.play_time {
                self.equipment_attack_host_runtime.delayed.push(extra);
                continue;
            }
            let o = extra.owner;
            if !self.world.alive[o as usize] {
                continue;
            }
            let mut targets: Vec<_> = extra
                .targets
                .into_iter()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.side[t as usize] != self.world.side[o as usize]
                })
                .collect();
            // MultiMeleeAttack._selectTargetTiming=1: a later spell may
            // reselect after the former target died, before emitting events.
            if targets.is_empty() {
                if let Some((target, _, _, _)) = self.select_operator_target(o) {
                    targets.push(target);
                }
            }
            let Some(&first) = targets.first() else {
                continue;
            };
            let state = self
                .equipment_attack_host_runtime
                .states
                .entry(o)
                .or_default();
            state.guard = true;
            state.extra_pen = extra.penetration;
            // The authored extra attack enters the same ordinary spell path:
            // ammo, trait damage, talent callbacks, SP and AfterAttack each
            // run once. The guard blocks another roll of this extra attack.
            self.op_deliver(
                o,
                OpHit {
                    recover_sp: true,
                    selector: None,
                    replacement_targets: None,
                    input_target: first,
                    targets,
                    times: 1,
                    scale: Fp::ONE,
                    dtype: DamageType::Physical,
                    healer: false,
                    cc: vec![],
                    proj: None,
                    reselect: None,
                    area: None,
                },
            );
            if let Some(st) = self.equipment_attack_host_runtime.states.get_mut(&o) {
                st.guard = false;
                st.extra_pen = Fp::ZERO;
            }
        }
    }
    pub(crate) fn equipment_attack_finish(&mut self, o: Uid) {
        self.module_tail_endpoint(o, true);
        self.equipment_native_attack_finish(o);
        self.equipment_attack_clear_mark(o);
        self.equipment_attack_host_runtime.states.remove(&o);
        self.equipment_attack_host_runtime
            .delayed
            .retain(|e| e.owner != o);
        let keys: Vec<_> = self
            .equipment_attack_host_runtime
            .held
            .keys()
            .filter(|(u, _)| *u == o)
            .copied()
            .collect();
        for key in keys {
            if let Some(b) = self.equipment_attack_host_runtime.held.remove(&key) {
                self.remove_buff(b, "module_attack_owner_finished");
            }
        }
    }
}
