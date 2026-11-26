//! [STUB PassiveBuffAbility] Ordinary skill-end, packet and timed-buff consumers.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::Sink,
    evidence::{AttributeBinding, EffectBinding, EffectCondition, EffectWindow, WindowPhase},
    fp::Fp,
    talent_passive_buff::{Kind, Plan},
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    held: BTreeMap<(Uid, &'static str), u32>,
    dots: BTreeMap<(Uid, Uid), Dot>,
    marked: BTreeSet<(Uid, Uid)>,
    stolen: BTreeMap<(Uid, Uid), (Fp, Fp, Option<u32>)>,
}
#[derive(Default)]
struct State {
    tail_window: Option<(EffectBinding, EffectWindow, u32)>,
    casts: u32,
    kills: u32,
    seen: BTreeSet<Uid>,
    attack: Option<u32>,
    once: BTreeSet<Uid>,
    hurt_by: BTreeSet<Uid>,
    stacks: u32,
    next: Fp,
    last_attack: Option<Fp>,
    combo_clear_at: Option<Fp>,
    combo_in_skill: bool,
    hits: u32,
    stolen_atk: Fp,
    stolen_def: Fp,
}
struct Dot {
    plan: Plan,
    ends: Vec<Fp>,
    next: Fp,
}
impl<S: Sink> Battle<S> {
    fn passive_talent_plans(&self, o: Uid) -> crate::plan_table::View<Plan> {
        self.world
            .op
            .get(o as usize)
            .and_then(|c| c.as_ref())
            .map_or_else(crate::plan_table::View::empty, |c| self.ops[c.template as usize].passive_talents.view())
    }
    /// Borrowed view for read-only callers (perf only, same plans and order).
    fn passive_talent_plans_ref(&self, o: Uid) -> &[Plan] {
        self.world
            .op
            .get(o as usize)
            .and_then(|c| c.as_ref())
            .map_or(&[][..], |c| &self.ops[c.template as usize].passive_talents[..])
    }
    fn passive_talent_active(&self, o: Uid) -> bool {
        self.skill_state(o).is_some_and(|s| s.active.is_some()) || self.literal_passive_window(o)
    }
    fn passive_tail_binding(&self, o: Uid, p: &Plan, in_skill: bool) -> Option<EffectBinding> {
        self.evidence.as_ref()?;
        let op = self.world.op[o as usize].as_ref()?;
        let mut binding = EffectBinding::talent(&self.ops[op.template as usize].char_id,
            p.source_talent?, "PassiveBuffAbility.SkillAttackTail");
        binding.condition = Some(EffectCondition::flag(
            if in_skill { "skill_active" } else { "skill_tail_active" }, true));
        binding.attributes.push(AttributeBinding::direct(Attr::Atk, FormulaItem::Multiplier, "atk"));
        Some(binding)
    }
    fn passive_tail_endpoint(&mut self, o: Uid, cancel: bool) {
        let receipt = self.passive_talent_runtime.states.get_mut(&o)
            .and_then(|s| s.tail_window.take());
        if let Some((binding, mut window, id)) = receipt {
            window.phase = if !cancel && self.buffs.insts[id as usize].remaining == Some(Fp::ZERO) {
                WindowPhase::End
            } else { WindowPhase::Cancel };
            self.evidence_window(o, o, &binding, window);
        }
    }
    pub(crate) fn passive_talent_start(&mut self, o: Uid) {
        if self.passive_talent_plans(o).is_empty() {
            return;
        }
        self.passive_tail_endpoint(o, true);
        let s = self.passive_talent_runtime.states.entry(o).or_default();
        s.casts += 1;
        s.kills = 0;
        s.seen.clear();
        s.combo_in_skill=true;
        for p in self.passive_talent_plans(o) {
            if p.kind == Kind::SkillAttackTail {
                if let Some(b) = self
                    .passive_talent_runtime
                    .states
                    .get_mut(&o)
                    .unwrap()
                    .attack
                    .take()
                {
                    self.remove_buff(b, "passive_talent_recast");
                }
                let mut spec = BuffSpec::simple(
                    "passive_talent_skill_atk",
                    SourceKind::Talent,
                    None,
                    vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                );
                spec.evidence = self.passive_tail_binding(o, &p, true);
                let spec = self.buffs.register(spec);
                let b = self.add_buff(spec, o, Some(o));
                self.passive_talent_runtime
                    .states
                    .get_mut(&o)
                    .unwrap()
                    .attack = b;
            }
        }
    }
    pub(crate) fn passive_talent_finish(&mut self, o: Uid, why: &str) {
        self.passive_tail_endpoint(o, true);
        if let Some(s)=self.passive_talent_runtime.states.get_mut(&o){s.combo_in_skill=false;}
        let death = matches!(why, "owner_dead" | "retreat" | "fake_death")
            || self.finishing_units.contains(&o) || !self.world.alive[o as usize];
        for p in self.passive_talent_plans(o) {
            if p.kind == Kind::SkillAttackTail {
                if let Some(b) = self
                    .passive_talent_runtime
                    .states
                    .get_mut(&o)
                    .and_then(|s| s.attack.take())
                {
                    self.remove_buff(b, "passive_talent_skill_end");
                }
                if !death {
                    let binding = self.passive_tail_binding(o, &p, false);
                    let mut spec = BuffSpec::simple(
                        "passive_talent_attack_tail",
                        SourceKind::Talent,
                        Some(p.v("duration")),
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    );
                    spec.evidence = binding.clone();
                    let spec = self.buffs.register(spec);
                    let b = self.add_buff(spec, o, Some(o));
                    if let (Some(binding), Some(id)) = (binding, b) {
                        // [STUB PassiveBuffAbility] Observe the finite Buff
                        // actually installed by the normal skill-end path.
                        if let Some(remaining) = self.buffs.insts[id as usize].remaining {
                            let window = EffectWindow { instance: id as u64, clause: "duration".into(),
                                start: self.play_time, deadline: self.play_time + remaining,
                                phase: WindowPhase::Start };
                            self.evidence_window(o, o, &binding, window.clone());
                            self.passive_talent_runtime.states.entry(o).or_default().tail_window =
                                Some((binding, window, id));
                        }
                    }
                    self.passive_talent_runtime
                        .states
                        .entry(o)
                        .or_default()
                        .attack = b;
                }
            }
            if death {
                continue;
            }
            match p.kind {
                Kind::FinishSp => {
                    if self.roll(p.v("prob")) {
                        if let Some(s) = self.skill_state(o) {
                            let n = self.ops[s.def as usize]
                                .skill
                                .as_ref()
                                .unwrap()
                                .sp_cost
                                .mul(p.v("sp"));
                            self.node_modify_sp(o, n, false);
                        }
                    }
                }
                Kind::KillFinishSp => {
                    let kills = self
                        .passive_talent_runtime
                        .states
                        .get(&o)
                        .map_or(0, |s| s.kills);
                    self.node_modify_sp(
                        o,
                        p.v("sp").mul(Fp::from_int(kills as i64)).min(p.v("max_sp")),
                        false,
                    );
                }
                Kind::FinishHeal => self.heal(
                    o,
                    o,
                    self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")),
                ),
                _ => {}
            }
        }
        if death {
            self.passive_talent_runtime.states.remove(&o);
        }
    }
    pub(crate) fn passive_talent_atk(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        atk: Fp,
        normal: bool,
    ) -> Fp {
        let Some(o) = source else {
            return atk;
        };
        let mut value = atk;
        for p in self.passive_talent_plans_ref(o) {
            if p.kind == Kind::ChargedAttack
                && normal
                && self.passive_talent_mode(o, &p)
                && self.play_time
                    - self
                        .passive_talent_runtime
                        .states
                        .get(&o)
                        .and_then(|s| s.last_attack)
                        .unwrap_or_else(|| self.world.op[o as usize].as_ref().unwrap().deployed_at)
                    >= p.v("attack@delay")
            {
                value = value.mul(p.v("atk_scale"));
            }
            if p.kind == Kind::DroneBonus
                && self.world.unit_meta[target as usize]
                    .filter_tags
                    .contains(&p.tag)
            {
                value = value.mul(p.v("atk_scale"));
            }
            if p.kind == Kind::FirstSkillTarget
                && self.passive_talent_active(o)
                && !self
                    .passive_talent_runtime
                    .states
                    .get(&o)
                    .is_some_and(|s| s.seen.contains(&target))
            {
                value = value.mul(p.v("atk_scale"));
            }
        }
        value
    }
    pub(crate) fn passive_talent_damage_done(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: crate::data::DamageType,
        normal: bool,
        ignore_sp: bool,
    ) {
        if let Some(o) = source {
            if self.world.enemy[target as usize].is_some() {
                for p in self.passive_talent_plans(o) {
                    match p.kind {
                        Kind::FirstSkillTarget
                            if self.passive_talent_active(o)
                                && self
                                    .passive_talent_runtime
                                    .states
                                    .entry(o)
                                    .or_default()
                                    .seen
                                    .insert(target) =>
                        {
                            self.literal_cc_status(o, target, "sluggish", p.v("sluggish"));
                        }
                        Kind::FirstSilence
                            if self
                                .passive_talent_runtime
                                .states
                                .entry(o)
                                .or_default()
                                .once
                                .insert(target) =>
                        {
                            self.literal_cc_status(o, target, "silence", p.v("silence"));
                        }
                        Kind::StealStats if normal && self.passive_talent_mode(o, &p) => {
                            self.passive_talent_steal(o, target, &p);
                        }
                        Kind::HitKillSp if normal => {
                            self.node_modify_sp(o, p.v("hit_sp"), false);
                        }
                        Kind::HitSp => {
                            if self.roll(p.v("prob")) {
                                self.node_modify_sp(o, p.v("sp"), false);
                            }
                        }
                        Kind::AttackStackDot if normal => {
                            let dot = self
                                .passive_talent_runtime
                                .dots
                                .entry((o, target))
                                .or_insert_with(|| Dot {
                                    plan: p.clone(),
                                    ends: vec![],
                                    next: self.play_time + p.v("interval"),
                                });
                            dot.ends.retain(|t| *t > self.play_time);
                            if dot.ends.len() >= p.v("max_stack_cnt").floor_int() as usize {
                                dot.ends.remove(0);
                            }
                            dot.ends.push(self.play_time + p.v("debuff_duration"));
                            let n = dot.ends.len();
                            self.passive_talent_hold(
                                target,
                                "passive_talent_dot_slow",
                                vec![(
                                    Attr::MoveSpeed,
                                    FormulaItem::Multiplier,
                                    p.v("move_speed").mul(Fp::from_int(n as i64)),
                                )],
                                0,
                            );
                        }
                        Kind::BurstElementDot
                            if normal
                                && self.world.element[target as usize].until[4]
                                    > self.play_time =>
                        {
                            self.passive_talent_runtime
                                .dots
                                .entry((o, target))
                                .or_insert_with(|| Dot {
                                    plan: p.clone(),
                                    ends: vec![self.world.element[target as usize].until[4]],
                                    next: self.play_time + Fp::ONE,
                                });
                        }
                        Kind::MarkedErosion => {
                            self.passive_talent_runtime.marked.insert((o, target));
                        }
                        _ => {}
                    }
                }
            }
            self.passive_talent_runtime
                .states
                .entry(target)
                .or_default()
                .hurt_by
                .insert(o);
            if self.world.enemy[o as usize].is_some() && !ignore_sp {
                for p in self.passive_talent_plans(target) {
                    if p.kind == Kind::TakeHitSp && self.roll(p.v("prob")) {
                        self.node_modify_sp(target, p.v("sp"), false);
                    }
                }
            }
        }
        let _ = dtype;
    }
    pub(crate) fn passive_talent_scale(&self, source: Option<Uid>) -> Fp {
        let Some(o) = source.filter(|&o| self.passive_talent_active(o)) else {
            return Fp::ONE;
        };
        self.passive_talent_plans_ref(o)
            .iter()
            .filter(|p| {
                p.kind == Kind::LaterSkillDamage
                    && self
                        .passive_talent_runtime
                        .states
                        .get(&o)
                        .is_some_and(|s| s.casts > 1)
            })
            .fold(Fp::ONE, |a, p| a.mul(p.v("damage_scale")))
    }
    pub(crate) fn passive_talent_kill(&mut self, victim: Uid, by: Option<Uid>) {
        if self.world.enemy[victim as usize].is_none() {
            return;
        }
        self.mode_aura_dot_death(self.passive_talent_runtime.dots.iter().filter(|((_,t),d)|*t==victim&&d.ends.iter().any(|e|*e>self.play_time)).filter_map(|(&(o,_),d)|crate::operator_mode_aura::dot_death_recovery(&d.plan).map(|v|(o,v))).collect());
        if let Some(o) = by {
            for p in self.passive_talent_plans(o) {
                match p.kind {
                    Kind::KillFinishSp if self.passive_talent_active(o) => {
                        self.passive_talent_runtime
                            .states
                            .entry(o)
                            .or_default()
                            .kills += 1
                    }
                    Kind::HitKillSp => {
                        self.node_modify_sp(o, p.v("kill_sp"), false);
                    }
                    Kind::BornKillBarrier => self.passive_talent_barrier(
                        o,
                        self.world.stats[o as usize]
                            .max_hp
                            .mul(p.v("kill_hp_ratio")),
                        self.world.stats[o as usize].max_hp.mul(p.v("max_hp_ratio")),
                    ),
                    _ => {}
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    fn passive_talent_barrier(&mut self, o: Uid, amount: Fp, cap: Fp) {
        // No duration is written for these barriers; their endpoint is unbounded.
        self.stack_healing_shield(o, amount, cap, Fp::from_raw(i64::MAX) - self.play_time);
    }
    fn passive_talent_hold(
        &mut self,
        o: Uid,
        key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        abnormal: u32,
    ) {
        if let Some(&b) = self.passive_talent_runtime.held.get(&(o, key)) {
            if !self.buffs.insts[b as usize].finished
                && self.buffs.spec_of(b).mods == mods
                && self.buffs.spec_of(b).abnormal == abnormal
            {
                return;
            }
            self.remove_buff(b, "passive_talent_condition_change");
            self.passive_talent_runtime.held.remove(&(o, key));
        }
        if mods.is_empty() && abnormal == 0 {
            return;
        }
        let mut spec = BuffSpec::simple(key, SourceKind::Talent, None, mods);
        spec.abnormal = abnormal;
        // [STUB IdleCamouflage] The only status-bearing caller grants idle camouflage.
        spec.native_abnormal_flags = match abnormal {
            0 => Ok(0), crate::buff::ABN_CAMOUFLAGE => Ok(1i64 << 17),
            _ => Err(format!("passive talent {key}: unauthored native abnormal input {abnormal:#x}")),
        };
        let spec = self.buffs.register(spec);
        if let Some(b) = self.add_buff(spec, o, Some(o)) {
            self.passive_talent_runtime.held.insert((o, key), b);
        }
    }
    pub(crate) fn passive_talent_deploy(&mut self, o: Uid) {
        if self.passive_talent_plans(o).is_empty() {
            return;
        }
        self.passive_talent_runtime
            .states
            .entry(o)
            .or_default()
            .next = self.play_time
            + self
                .passive_talent_plans_ref(o)
                .iter()
                .find(|p| p.kind == Kind::IdleHeal)
                .map_or(Fp::ONE, |p| p.v("attack@heal_cd"));
        for p in self.passive_talent_plans(o) {
            if p.kind == Kind::BornKillBarrier {
                self.passive_talent_barrier(
                    o,
                    self.world.stats[o as usize]
                        .max_hp
                        .mul(p.v("born_hp_ratio")),
                    self.world.stats[o as usize].max_hp.mul(p.v("max_hp_ratio")),
                );
            }
        }
        self.passive_talent_refresh(o);
    }
    fn passive_talent_refresh(&mut self, o: Uid) {
        let active = self.passive_talent_active(o);
        for p in self.passive_talent_plans(o) {
            match p.kind {
                Kind::HighestDefense => self.passive_talent_hold(
                    o,
                    "passive_talent_defense_selector_atk",
                    vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    0,
                ),
                Kind::OutsideSkillSpeed => self.passive_talent_hold(
                    o,
                    "passive_talent_idle_speed",
                    if active {
                        vec![]
                    } else {
                        vec![(
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.v("attack_speed"),
                        )]
                    },
                    0,
                ),
                Kind::IdleCamouflage => self.passive_talent_hold(
                    o,
                    "passive_talent_camouflage",
                    if active {
                        vec![(
                            Attr::BaseAttackTime,
                            FormulaItem::Addition,
                            p.v("base_attack_time"),
                        )]
                    } else {
                        vec![]
                    },
                    if active {
                        0
                    } else {
                        crate::buff::ABN_CAMOUFLAGE
                    },
                ),
                Kind::EnvironmentProtect => self.passive_talent_hold(
                    o,
                    "passive_talent_resistance",
                    vec![(
                        Attr::OneMinusStatusResistance,
                        FormulaItem::Addition,
                        p.v("one_minus_status_resistance"),
                    )],
                    0,
                ),
                Kind::SpUntilCasts => {
                    let casts = self
                        .passive_talent_runtime
                        .states
                        .get(&o)
                        .map_or(0, |s| s.casts);
                    self.passive_talent_hold(
                        o,
                        "passive_talent_initial_recovery",
                        if casts < p.v("cnt").floor_int() as u32 {
                            vec![(
                                Attr::SpRecoveryPerSec,
                                FormulaItem::Addition,
                                p.v("sp_recovery_per_sec"),
                            )]
                        } else {
                            vec![]
                        },
                        0,
                    );
                }
                _ => {}
            }
        }
    }
    pub(crate) fn passive_talent_was_hurt_by(&self, owner: Uid, source: Uid) -> bool {
        self.passive_talent_runtime.states.get(&owner).is_some_and(|s| s.hurt_by.contains(&source))
    }
    pub(crate) fn passive_talent_packet_scale(
        &self,
        src: Option<Uid>,
        dst: Uid,
        dtype: crate::data::DamageType,
    ) -> Fp {
        let mut scale = Fp::ONE;
        if let Some(o) = src {
            for p in self.passive_talent_plans_ref(o) {
                if p.kind == Kind::UnharmedGround
                    && dtype == crate::data::DamageType::Physical
                    && self.world.enemy[dst as usize].is_some_and(|e| !e.flying)
                    && !self
                        .passive_talent_runtime
                        .states
                        .get(&o)
                        .is_some_and(|s| s.hurt_by.contains(&dst))
                {
                    scale = scale.mul(p.v("damage_scale"));
                }
            }
        }
        for p in self.passive_talent_plans_ref(dst) {
            match p.kind {
                Kind::TagProtect
                    if src.is_some_and(|s| {
                        self.world.unit_meta[s as usize]
                            .filter_tags
                            .contains(&p.tag)
                    }) =>
                {
                    scale = scale.mul(Fp::ONE - p.v("damage_resistance"))
                }
                Kind::EnvironmentProtect if src.is_none() => scale = scale.mul(p.v("damage_scale")),
                _ => {}
            }
        }
        scale
    }
    pub(crate) fn passive_talent_preference(&self, o: Uid, t: Uid) -> (bool, Fp) {
        let plans = self.passive_talent_plans_ref(o);
        let drone = plans.iter().find(|p| p.kind == Kind::DroneBonus);
        (
            self.passive_token_target_preference(o, t)
                || drone.is_some_and(|p| {
                    !self.world.unit_meta[t as usize]
                        .filter_tags
                        .contains(&p.tag)
                }),
            if plans.iter().any(|p| p.kind == Kind::HighestDefense) {
                -self.world.stats[t as usize].def
            } else {
                Fp::ZERO
            },
        )
    }
    pub(crate) fn passive_talent_heal_preference(&self, o: Uid, t: Uid) -> bool {
        !self.passive_talent_active(o)
            || !self.passive_talent_plans_ref(o).iter().any(|p| {
                p.kind == Kind::IdleHeal
                    && self.world.op[t as usize]
                        .as_ref()
                        .is_some_and(|c| self.ops[c.template as usize].name == p.priority_name)
            })
    }
    pub(crate) fn passive_talent_trap(&mut self, o: Uid) {
        for p in self.passive_talent_plans(o) {
            if p.kind == Kind::TrapStacks {
                let s = self.passive_talent_runtime.states.entry(o).or_default();
                s.stacks = (s.stacks + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                let n = s.stacks;
                self.passive_talent_hold(
                    o,
                    "passive_talent_trap_stacks",
                    vec![(
                        Attr::Atk,
                        FormulaItem::Multiplier,
                        p.v("atk").mul(Fp::from_int(n as i64)),
                    )],
                    0,
                );
            }
        }
    }
    pub(crate) fn passive_talent_element_burst(&mut self, target: Uid, element: usize) {
        if element != 2 {
            return;
        }
        let owners: Vec<_> = self
            .passive_talent_runtime
            .marked
            .iter()
            .filter(|(_, t)| *t == target)
            .map(|(o, _)| *o)
            .collect();
        for o in owners {
            if !self.world.alive[o as usize] {
                continue;
            }
            for p in self.passive_talent_plans(o) {
                if p.kind == Kind::MarkedErosion {
                    let s = self.passive_talent_runtime.states.entry(o).or_default();
                    s.stacks = (s.stacks + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                    let n = s.stacks;
                    self.passive_talent_hold(
                        o,
                        "passive_talent_erosion_stacks",
                        vec![(
                            Attr::Def,
                            FormulaItem::Addition,
                            p.v("def").mul(Fp::from_int(n as i64)),
                        )],
                        0,
                    );
                    self.passive_talent_barrier(
                        o,
                        p.v("shield_value"),
                        self.world.stats[o as usize].max_hp.mul(p.v("scale")),
                    );
                }
            }
        }
    }
    pub(crate) fn tick_passive_talents(&mut self) {
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] || self.passive_talent_plans(o).is_empty() {
                continue;
            }
            if self.passive_talent_runtime.states.get(&o).and_then(|s| s.tail_window.as_ref())
                .is_some_and(|(_, _, id)| self.buffs.insts[*id as usize].finished) {
                self.passive_tail_endpoint(o, false);
            }
            self.passive_talent_refresh(o);
            self.passive_talent_combo_tick(o);
            for p in self.passive_talent_plans(o) {
                if p.kind == Kind::IdleHeal {
                    self.passive_talent_idle_heal(o, &p);
                }
                if p.kind == Kind::ElementAura {
                    let s = self.passive_talent_runtime.states.entry(o).or_default();
                    if self.play_time < s.next {
                        continue;
                    }
                    s.next = self.play_time + Fp::ONE;
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize] && self.multi_target_in_range(o, t) {
                            self.element_damage(o, t, 4, p.v("ep_damage_ratio"));
                            self.literal_cc_status(o, t, "sluggish", p.v("sluggish"));
                        }
                    }
                }
            }
        }
        let dots = std::mem::take(&mut self.passive_talent_runtime.dots);
        for ((o, t), mut d) in dots {
            if !self.world.alive[t as usize] {
                continue;
            }
            d.ends.retain(|end| *end > self.play_time);
            if d.plan.kind == Kind::BurstElementDot
                && self.world.element[t as usize].until[4] <= self.play_time
            {
                d.ends.clear();
            }
            if d.plan.kind == Kind::AttackStackDot {
                self.passive_talent_hold(
                    t,
                    "passive_talent_dot_slow",
                    if d.ends.is_empty() {
                        vec![]
                    } else {
                        vec![(
                            Attr::MoveSpeed,
                            FormulaItem::Multiplier,
                            d.plan
                                .v("move_speed")
                                .mul(Fp::from_int(d.ends.len() as i64)),
                        )]
                    },
                    0,
                );
            }
            if d.ends.is_empty() {
                continue;
            }
            if self.play_time >= d.next {
                let element = d.plan.kind == Kind::BurstElementDot;
                let interval = if element {
                    Fp::ONE
                } else {
                    d.plan.v("interval")
                };
                d.next = d.next + interval;
                let scale = if element {
                    d.plan.v("element_atk_scale")
                } else {
                    d.plan.v("atk_ratio").mul(Fp::from_int(d.ends.len() as i64))
                };
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(scale),
                    if element {
                        crate::data::DamageType::Elemental
                    } else {
                        crate::data::DamageType::Magical
                    },
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            self.passive_talent_runtime.dots.insert((o, t), d);
        }
    }
}

impl<S: Sink> Battle<S> {
    fn passive_talent_mode(&self, o: Uid, p: &Plan) -> bool {
        let mode = self.world.comp[o as usize]
            .as_ref()
            .map(|c| i64::from(c.mode))
            .or_else(|| {
                self.world.op[o as usize].as_ref().and_then(|c| {
                    self.ops[c.template as usize]
                        .default_mode_index
                        .map(i64::from)
                })
            })
            .unwrap_or(0);
        p.attack_modes.iter().any(|m| *m < 0 || *m == mode)
    }
    /// [STUB noirc2_t_2[bladeLevel]] Actual ON_OUTPUT_DAMAGE is after
    /// the formula and before target evasion/cancellation; no attack-family
    /// filter is present in the original body.
    pub(crate) fn passive_talent_output(&mut self,o:Uid){
        if self.passive_talent_combo_disabled(o){return;}
        for p in self.passive_talent_plans(o){
            if p.kind!=Kind::AttackCombo || !self.passive_talent_mode(o,&p){continue;}
            let st=self.passive_talent_runtime.states.entry(o).or_default();
            st.hits+=1;
            if st.hits>=p.v("hit_num").floor_int() as u32{st.hits=0;st.stacks=(st.stacks+1).min(3);}
            let stacks=st.stacks;
            let cleared=st.hits==0;
            if cleared {self.passive_talent_combo_clear_buff(o);} else {
                // Keep the native attackCount available to ordinary
                // AdvancedSelectorWithBuffStackcount child triggers.
                let mut spec=BuffSpec::simple("noirc2_t_2[attackCount]",SourceKind::Talent,None,vec![]);
                spec.override_type=crate::buff::OverrideType::Stack;spec.max_stack=p.v("hit_num").floor_int() as i32;
                let spec=self.buffs.register(spec);self.add_buff(spec,o,Some(o));
            }
            self.passive_talent_hold(o,"passive_talent_combo",vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk").mul(Fp::from_int(stacks as i64)))],0);
        }
    }
    fn passive_talent_combo_disabled(&self, o: Uid) -> bool {
        // The selected text says non-skill; the raw bladeLevel template also
        // checks this explicit marker while a skill controls its own window.
        self.passive_talent_active(o) || self.passive_talent_runtime.states.get(&o).is_some_and(|s|s.combo_in_skill) || self.buffs.by_owner.get(o as usize).into_iter().flatten().any(|&id| {
            let b=self.buffs.insts[id as usize];
            !b.finished && b.enabled && self.buffs.spec_of(id).key=="noirc2_t_[disableTalent2]"
        })
    }
    /// Instant ordinary skills have the same disableTalent2 output window,
    /// even when their producer completes without installing a duration buff.
    pub(crate) fn passive_talent_instant_finished(&mut self,o:Uid){
        // [STUB PassiveBuffAbility skill tail] A zero-duration skill ends its
        // active attack bonus here and starts the selected blackboard tail.
        self.passive_talent_finish(o,"instant_complete");
    }
    /// [STUB BuffDuringCastingFixed/checkValidAttack] Starting a real
    /// ordinary cast cancels the prior cast-end clear timer without clearing
    /// its count; damage packets do not manufacture this event.
    pub(crate) fn passive_talent_cast_start(&mut self, o: Uid) {
        if self.passive_talent_plans_ref(o).iter().any(|p|p.kind==Kind::AttackCombo && self.passive_talent_mode(o,p)) {
            self.passive_talent_runtime.states.entry(o).or_default().combo_clear_at=None;
        }
    }
    /// [STUB BuffToOwner ON_CAST_END/clearAttackCount] The source event is
    /// every actual cast end, including interruptions. Read its 1.5s from BB.
    pub(crate) fn passive_talent_cast_end(&mut self, o: Uid) {
        if let Some(p)=self.passive_talent_plans_ref(o).iter().find(|p|p.kind==Kind::AttackCombo && self.passive_talent_mode(o,p)).cloned() {
            self.passive_talent_runtime.states.entry(o).or_default().combo_clear_at=Some(self.play_time+p.v("attack@clear_attackcount_time"));
        }
    }
    fn passive_talent_combo_tick(&mut self, o: Uid) {
        if !self.passive_talent_plans_ref(o).iter().any(|p|p.kind==Kind::AttackCombo) {return;}
        let st=self.passive_talent_runtime.states.entry(o).or_default();
        if st.combo_clear_at.is_some_and(|at|self.play_time>=at) {
            st.combo_clear_at=None;
            // clearAttackCount ON_FINISH only clears without a live native
            // checkValidAttack; a slow, still-casting attack remains valid.
            if self.world.op_cast[o as usize].is_none() {st.hits=0;self.passive_talent_combo_clear_buff(o);}
        }
    }
    fn passive_talent_combo_clear_buff(&mut self,o:Uid){
        let ids:Vec<_>=self.buffs.by_owner[o as usize].iter().copied().filter(|&id|!self.buffs.insts[id as usize].finished&&self.buffs.spec_of(id).key=="noirc2_t_2[attackCount]").collect();
        for id in ids{self.remove_buff(id,"passive_talent_combo_count_clear");}
    }
    /// [STUB bladeLevel ON_ABNORMAL_FLAG_DIRTY] Status entry clears the
    /// partial count and idle timer once; it does not erase earned layers.
    pub(crate) fn passive_talent_flags_changed(&mut self,o:Uid,before:u32,after:u32){
        if (after & !before) & (crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_DISARMED)!=0
            && self.passive_talent_plans_ref(o).iter().any(|p|p.kind==Kind::AttackCombo)
        {
            let st=self.passive_talent_runtime.states.entry(o).or_default();
            st.hits=0;st.combo_clear_at=None;
            self.passive_talent_combo_clear_buff(o);
        }
    }
    pub(crate) fn passive_talent_spell(&mut self, o: Uid) {
        if !self.passive_talent_plans(o).is_empty() {
            self.passive_talent_runtime.states.entry(o).or_default().last_attack=Some(self.play_time);
        }
    }
    fn passive_talent_steal(&mut self, o: Uid, t: Uid, p: &Plan) {
        let st = self.passive_talent_runtime.states.entry(o).or_default();
        let atk = p
            .v("attack@steal_atk")
            .min((p.v("attack@steal_atk_max") - st.stolen_atk).max(Fp::ZERO));
        let def = p
            .v("attack@steal_def")
            .min((p.v("attack@steal_def_max") - st.stolen_def).max(Fp::ZERO));
        st.stolen_atk += atk;
        st.stolen_def += def;
        let totals = (st.stolen_atk, st.stolen_def);
        self.passive_talent_hold(
            o,
            "passive_talent_steal_stats",
            vec![
                (Attr::Atk, FormulaItem::Addition, totals.0),
                (Attr::Def, FormulaItem::Addition, totals.1),
            ],
            0,
        );
        let (a, d, old) = self
            .passive_talent_runtime
            .stolen
            .remove(&(o, t))
            .unwrap_or((Fp::ZERO, Fp::ZERO, None));
        if let Some(b) = old {
            self.remove_buff(b, "passive_talent_steal_refresh");
        }
        let spec = self.buffs.register(BuffSpec::simple(
            "passive_talent_stolen",
            SourceKind::Talent,
            None,
            vec![
                (Attr::Atk, FormulaItem::Addition, -a - atk),
                (Attr::Def, FormulaItem::Addition, -d - def),
            ],
        ));
        let b = self.add_buff(spec, t, Some(o));
        self.passive_talent_runtime
            .stolen
            .insert((o, t), (a + atk, d + def, b));
    }
    pub(crate) fn passive_talent_depart(&mut self, o: Uid) {
        self.passive_tail_endpoint(o, true);
        let keys: Vec<_> = self
            .passive_talent_runtime
            .stolen
            .keys()
            .copied()
            .filter(|(s, _)| *s == o)
            .collect();
        for k in keys {
            let (_, _, b) = self.passive_talent_runtime.stolen.remove(&k).unwrap();
            if let Some(b) = b {
                self.remove_buff(b, "passive_talent_source_left");
            }
        }
        self.passive_talent_runtime.states.remove(&o);
    }
    pub(crate) fn passive_talent_idle_heal(&mut self, o: Uid, p: &Plan) {
        if self.passive_talent_active(o) || !self.passive_talent_mode(o, p) {
            return;
        }
        let st = self.passive_talent_runtime.states.entry(o).or_default();
        if self.play_time < st.next {
            return;
        }
        st.next = self.play_time + p.v("attack@heal_cd");
        let target = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                    && self.world.abnormal[t as usize]
                        & (crate::buff::ABN_HEAL_FREE | crate::buff::ABN_ALLY_TARGET_FREE)
                        == 0
                    && self.multi_target_in_range(o, t)
            })
            .min_by_key(|&t| (self.world.hp[t as usize], t));
        if let Some(t) = target {
            self.heal(
                o,
                t,
                self.world.stats[o as usize]
                    .atk
                    .mul(p.v("attack@heal_scale")),
            );
        }
    }
    pub(crate) fn passive_talent_attack(&mut self, o: Uid) -> bool {
        use crate::{data::DamageType, world::World};
        let Some(p) = self
            .passive_talent_plans_ref(o)
            .iter()
            .find(|p| p.kind == Kind::HighSplash && self.passive_talent_mode(o, p)).cloned()
        else {
            return false;
        };
        if !self.entity_after_fsm(o) || !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let Some(t) = self.select_operator_targets(o, 1).first().copied() else {
            return true;
        };
        let centre = self.world.pos[t as usize];
        let radius = p.trait_bb["attack@ability_range_radius"];
        let atk = self.world.stats[o as usize].atk;
        self.deal_normal_damage_ex(o, t, atk, DamageType::Physical, Fp::ZERO, Fp::ZERO, false);
        for e in self.live_hostiles() {
            if e != t
                && self.world.alive[e as usize]
                && crate::route::distance(centre, self.world.pos[e as usize]) <= radius
            {
                self.deal_damage(
                    o,
                    e,
                    atk.mul(p.trait_bb["attack@atk_scale_2"])
                        .mul(p.v("damage_scale")),
                    DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        // Unspecified tile overlap uses tile centres, matching the written radius.
        let tiles: Vec<_> = self
            .level
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, t)| t.height_type == 1)
            .map(|(i, _)| {
                (
                    (i as i32 / self.level.width, i as i32 % self.level.width),
                    (
                        Fp::from_int((i as i32 % self.level.width) as i64),
                        Fp::from_int((i as i32 / self.level.width) as i64),
                    ),
                )
            })
            .filter(|(_, pos)| crate::route::distance(centre, *pos) <= radius)
            .map(|(c, _)| c)
            .collect();
        for (row, col) in tiles {
            for e in self.live_hostiles() {
                if !self.world.alive[e as usize]
                    || self.world.enemy[e as usize].is_none_or(|v| v.flying)
                {
                    continue;
                }
                let c = World::cell_of(self.world.pos[e as usize]);
                if (c.row - row).abs() + (c.col - col).abs() == 1 {
                    self.deal_damage(
                        o,
                        e,
                        atk.mul(p.v("attack@splash_atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(o, e, "sluggish", p.v("attack@sluggish"));
                }
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        self.passive_talent_spell(o);
        self.gain_sp(o, 2);
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn idle_camouflage_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        b.passive_talent_hold(o, "native_input", vec![], crate::buff::ABN_CAMOUFLAGE);
        let id = b.passive_talent_runtime.held[&(o, "native_input")];
        assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(1i64 << 17));
        assert!(b.native_buff_any_flag(o, &[17]).unwrap());
        b.remove_buff(id, "native_input_end");
        assert!(!b.native_buff_any_flag(o, &[17]).unwrap());
        b.passive_talent_hold(o, "native_input", vec![], u32::MAX);
        assert!(b.native_buff_any_flag(o, &[17]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
