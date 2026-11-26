//! [STUB AuraAbility/AttachOrDetachSkill] Shared ordinary skill lifecycle.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_other_lz::{Kind, Plan},
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    uses: BTreeMap<Uid, u32>,
    decay: BTreeMap<Uid, Fp>,
    transferring: bool,
    receiving: std::collections::BTreeSet<Uid>,
    element_shields: BTreeMap<Uid, Fp>,
}
#[derive(Default)]
struct State {
    held: BTreeMap<(Uid, &'static str), u32>,
    next: Fp,
    next_cost: Fp,
    targets: Vec<Uid>,
    start: Fp,
    ready: Fp,
    stacks: i64,
    stack_buff: Option<u32>,
    lock: Option<Uid>,
    lock_since: Fp,
    lock_buff: Option<u32>,
    phase_buff: Option<u32>,
    support_held: BTreeMap<(Uid, &'static str), u32>,
}
impl<S: Sink> Battle<S> {
    // [STUB ChannelingMeleeAttack/BuffDuringSkill] The description leaves
    // the first periodic tick unspecified: wait one full authored interval.
    fn other_lz_channel_tick(
        &mut self,
        o: Uid,
        p: &Plan,
        s: &mut State,
        wanted: &mut Vec<(Uid, &'static str, Vec<(Attr, F, Fp)>, u32)>,
    ) {
        let enemies = self.other_lz_enemies(o);
        let ground = |b: &Self, t: Uid| {
            b.world.enemy[t as usize].is_some() && b.changeable_motion_mode(t) != 1
        };
        let ts: Vec<_> = match p.kind {
            Kind::FrightEnd => enemies
                .into_iter()
                .filter(|&t| self.world.blocked_by[t as usize] == Some(o))
                .collect(),
            Kind::StunField => enemies,
            Kind::Magnet | Kind::SwordBoundary => {
                enemies.into_iter().filter(|&t| ground(self, t)).collect()
            }
            Kind::WeightRoot | Kind::CostRoot => s
                .targets
                .iter()
                .copied()
                .filter(|&t| self.world.alive[t as usize])
                .collect(),
            _ => return,
        };
        for &t in &ts {
            match p.kind {
                Kind::FrightEnd => {
                    wanted.push((t, "o09_fright", vec![], buff::ABN_DISARMED_COMBAT))
                }
                Kind::StunField => wanted.push((t, "o09_stun", vec![], buff::ABN_STUNNED)),
                Kind::WeightRoot | Kind::CostRoot => {
                    wanted.push((t, "o09_root", vec![], buff::ABN_UNMOVABLE))
                }
                Kind::SwordBoundary => wanted.push((
                    t,
                    "o09_sword_slow",
                    vec![(Attr::MoveSpeed, F::FinalScaler, Fp::from_data(0.2))],
                    0,
                )),
                _ => {}
            }
        }
        if matches!(p.kind, Kind::FrightEnd | Kind::SwordBoundary) {
            return;
        }
        let interval = match p.kind {
            Kind::Magnet => p.v("interval"),
            Kind::WeightRoot => p.v("hit_interval"),
            _ => Fp::ONE,
        };
        while s.next <= self.play_time {
            s.next += interval;
            for &t in &ts {
                if !self.world.alive[t as usize] {
                    continue;
                }
                let (scale, dtype) = match p.kind {
                    Kind::StunField => (p.v("atk_scale"), DamageType::Magical),
                    Kind::Magnet => (p.v("magic_atk_scale"), DamageType::Magical),
                    Kind::WeightRoot => (Fp::ONE, DamageType::Physical),
                    _ => (p.v("atk_scale"), DamageType::Physical),
                };
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(scale),
                    dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                if p.kind == Kind::Magnet && self.world.blocked_by[t as usize].is_none() {
                    self.literal_cc_shift(o, t, p.v("p_force"), true);
                }
            }
        }
        if p.kind == Kind::CostRoot {
            while s.next_cost <= self.play_time {
                s.next_cost += p.v("talr_s_2[cost].interval");
                let pre = self.cost;
                self.cost = (self.cost + p.v("talr_s_2[cost].cost").floor_int()).max(0);
                self.emit_cost_change(Some(o), "literal_root_cost", pre, self.cost);
            }
        }
    }
    fn other_lz_boundary(&mut self, o: Uid, p: &Plan, end: bool) {
        let (scale, dtype) = match (p.kind, end) {
            (Kind::FrightEnd, true) => (p.v("atk_scale"), DamageType::Physical),
            (Kind::SwordBoundary, false) => (p.v("sword_begin_atk_scale"), DamageType::Magical),
            (Kind::SwordBoundary, true) => (p.v("sword_end_atk_scale"), DamageType::Physical),
            _ => return,
        };
        for t in self.other_lz_enemies(o) {
            let valid = if p.kind == Kind::FrightEnd {
                self.world.blocked_by[t as usize] == Some(o)
            } else {
                self.world.enemy[t as usize].is_some() && self.changeable_motion_mode(t) != 1
            };
            if valid {
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(scale),
                    dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
    }
    pub(super) fn other_lz_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        op.skill.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_lz
            .clone()
    }
    pub(super) fn other_lz_running(&self, o: Uid) -> bool {
        self.world.alive[o as usize]
            && self
                .skill_state(o)
                .and_then(|s| s.active)
                .is_some_and(|b| !self.buffs.insts[b as usize].finished)
    }
    fn other_lz_buff(
        &mut self,
        o: Uid,
        t: Uid,
        key: &'static str,
        mods: Vec<(Attr, F, Fp)>,
        abn: u32,
    ) -> Option<u32> {
        let status = match abn {
            buff::ABN_SLEEP => Some("sleep"),
            buff::ABN_STUNNED => Some("stun"),
            buff::ABN_UNMOVABLE => Some("root"),
            buff::ABN_DISARMED_COMBAT => Some("disarmed_combat"),
            _ => None,
        };
        if let Some(key) = status {
            let b = self.literal_cc_status(o, t, key, Fp::from_int(1000000))?;
            self.buffs.insts[b as usize].remaining = None;
            return Some(b);
        }
        let mut spec = BuffSpec::simple(key, SourceKind::Skill, None, mods);
        spec.abnormal = abn;
        // [STUB OtherSkill] Controls above use literal_cc_status; the remaining clauses
        // are self attack-stop and allied camouflage. Do not invert arbitrary projections.
        spec.native_abnormal_flags = match abn {
            0 => Ok(0), buff::ABN_DISARMED => Ok(1i64 << 11),
            buff::ABN_CAMOUFLAGE => Ok(1i64 << 17),
            _ => Err(format!("other skill {key}: unauthored native abnormal input {abn:#x}")),
        };
        spec.independent_source = true;
        if key == "inspire_atk" || key == "inspire_def" {
            spec.priority = spec.mods[0].2.mul(Fp::from_int(1000)).floor_int();
            spec.independent_source = false;
        }
        let s = self.buffs.register(spec);
        self.add_buff(s, t, Some(o))
    }
    pub(crate) fn other_lz_deploy(&mut self, o: Uid) {
        if let Some(p) = self
            .other_lz_plan(o)
            .filter(|p| p.kind == Kind::ConditionalRest)
        {
            self.other_lz_buff(
                o,
                o,
                "literal_o09_passive_block",
                vec![(Attr::BlockCnt, F::Addition, p.v("block_cnt"))],
                0,
            );
        }
    }
    pub(crate) fn other_lz_ready(&self, o: Uid) -> bool {
        self.other_lz_plan(o).is_none_or(|p| {
            if p.kind == Kind::Flight {
                return self.other_lz_runtime.receiving.contains(&o);
            }
            p.kind != Kind::ConditionalRest
                || self.world.hp[o as usize]
                    < self.world.stats[o as usize].max_hp.mul(p.v("max_hp_ratio"))
        })
    }
    pub(crate) fn cast_other_lz(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.other_lz_plan(o) else {
            return false;
        };
        let count = self.other_lz_runtime.uses.entry(o).or_default();
        let prior = *count;
        *count += 1;
        let b = self.add_buff(spec, o, Some(o));
        let Some(mut s) = self.skill_state(o) else {
            return true;
        };
        s.active = b;
        self.set_skill_state(o, s);
        self.skill_active_since.insert(o, self.frame);
        if p.kind == Kind::PermanentSecond && prior > 0 {
            if let Some(b) = b {
                self.buffs.insts[b as usize].remaining = None;
            }
        }
        let mut mods = p.mods.clone();
        match p.kind {
            Kind::StackingAttack => mods.push((
                Attr::Atk,
                F::Multiplier,
                p.v([
                    "pinecn_s_2[a].atk",
                    "pinecn_s_2[b].atk",
                    "pinecn_s_2[c].atk",
                    "pinecn_s_2[d].atk",
                ][prior.min(3) as usize]),
            )),
            Kind::StackingSpeed => mods.push((
                Attr::AttackSpeed,
                F::Addition,
                p.v("attack_speed_extra").mul(Fp::from_int(
                    i64::from(prior).min(p.v("max_stack_cnt").floor_int()),
                )),
            )),
            Kind::PermanentSecond if prior > 0 => {
                mods.retain(|(a, _, _)| !matches!(a, Attr::Atk | Attr::AttackSpeed));
                mods.extend([
                    (Attr::Atk, F::Multiplier, p.v("thorns_s_3[b].atk")),
                    (
                        Attr::AttackSpeed,
                        F::Addition,
                        p.v("thorns_s_3[b].attack_speed"),
                    ),
                ]);
            }
            _ => {}
        }
        if let Some(b) = self.other_lz_buff(
            o,
            o,
            "literal_o09_self",
            mods,
            if p.stop { buff::ABN_DISARMED } else { 0 },
        ) {
            self.world.op[o as usize]
                .as_mut()
                .unwrap()
                .skill_buffs
                .push(b);
        }
        self.rebuild_range(o);
        let mut targets = self.other_lz_enemies(o);
        targets.retain(|&t| self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0);
        if p.kind == Kind::WeightRoot {
            targets.sort_by_key(|&t| std::cmp::Reverse(self.effective_enemy_mass(t)));
        }
        if matches!(p.kind, Kind::WeightRoot | Kind::CostRoot) {
            targets.truncate(p.v("max_target").floor_int() as usize);
        } else {
            targets.clear();
        }
        if p.kind == Kind::SwordBoundary {
            self.other_lz_boundary(o, &p, false);
        }
        self.other_lz_runtime.states.insert(
            o,
            State {
                held: BTreeMap::new(),
                next: self.play_time
                    + if p.kind == Kind::Magnet {
                        p.v("interval")
                    } else if p.kind == Kind::WeightRoot {
                        p.v("hit_interval")
                    } else {
                        Fp::ONE
                    },
                next_cost: self.play_time
                    + if p.kind == Kind::CostRoot {
                        p.v("talr_s_2[cost].interval")
                    } else {
                        Fp::ONE
                    },
                targets,
                start: self.play_time,
                ready: self.play_time,
                ..Default::default()
            },
        );
        self.other_lz_support_cast(o, &p);
        self.other_lz_reactive_cast(o, &p);
        self.tick_other_lz();
        true
    }
    fn other_lz_allies(&self, o: Uid) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 1)
                    && (self.multi_target_in_range(o, t) || self.tokens_extended_scope(o, t))
            })
            .collect()
    }
    fn other_lz_enemies(&self, o: Uid) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 2)
                    && (self.multi_target_in_range(o, t) || self.tokens_extended_scope(o, t))
            })
            .collect()
    }
    pub(crate) fn tick_other_lz(&mut self) {
        self.other_lz_support_tick();
        self.other_lz_reactive_tick();
        let states = std::mem::take(&mut self.other_lz_runtime.states);
        for (o, mut s) in states {
            if !self.other_lz_running(o) {
                for (_, b) in s.held {
                    self.remove_buff(b, "o09_aura_end");
                }
                continue;
            }
            let p = self.other_lz_plan(o).unwrap();
            let allies = self.other_lz_allies(o);
            let enemies = self.other_lz_enemies(o);
            let mut wanted: Vec<(Uid, &'static str, Vec<(Attr, F, Fp)>, u32)> = vec![];
            self.other_lz_channel_tick(o, &p, &mut s, &mut wanted);
            match p.kind {
                Kind::AllyDefense => {
                    for t in allies {
                        wanted.push((
                            t,
                            "o09_ally_def",
                            vec![(Attr::Def, F::Multiplier, p.v("def"))],
                            0,
                        ));
                    }
                }
                Kind::AllyGuard => {
                    for t in allies
                        .into_iter()
                        .filter(|&t| t != o && self.world.unit_meta[t as usize].actual_character)
                    {
                        wanted.push((
                            t,
                            "o09_ally_guard",
                            vec![
                                (Attr::Def, F::Multiplier, p.v("nian_s_3[ally].def")),
                                (Attr::BlockCnt, F::Addition, p.v("nian_s_3[ally].block_cnt")),
                                (
                                    Attr::OneMinusStatusResistance,
                                    F::Multiplier,
                                    p.v("one_minus_status_resistance"),
                                ),
                            ],
                            0,
                        ));
                    }
                }
                Kind::EnemySpeed => {
                    for t in enemies {
                        wanted.push((
                            t,
                            "o09_enemy_speed",
                            vec![(Attr::AttackSpeed, F::Addition, p.v("attack_speed"))],
                            0,
                        ));
                    }
                }
                Kind::EnemyDefense => {
                    for t in enemies {
                        wanted.push((
                            t,
                            "o09_enemy_def",
                            vec![
                                (Attr::Def, F::Multiplier, p.v("def")),
                                (
                                    Attr::MagicResistance,
                                    F::Multiplier,
                                    p.v("magic_resistance"),
                                ),
                            ],
                            0,
                        ));
                    }
                }
                Kind::Inspire | Kind::InspireDual => {
                    // [STUB AuraAbility] Trait rate is replaced, never added to
                    // the baseline. Sea scope is deduplicated by the ally list.
                    if p.kind == Kind::InspireDual && !self.support_kind(o,crate::trait_support::Kind::Bard) {
                        while s.next <= self.play_time {
                            for &t in &allies {
                                self.heal(o, t, self.world.stats[o as usize].atk.mul(p.v("attack@atk_to_hp_recovery_ratio")));
                            }
                            s.next += Fp::ONE;
                        }
                    }
                    for t in allies.into_iter().filter(|&t| t != o) {
                        if self.world.op[t as usize]
                            .as_ref()
                            .is_some_and(|u| self.ops[u.template as usize].sub_profession == "bard")
                        {
                            continue;
                        }
                        wanted.push((
                            t,
                            "inspire_atk",
                            vec![(
                                Attr::Atk,
                                F::FinalAddition,
                                self.world.stats[o as usize].atk.mul(p.v("atk")),
                            )],
                            0,
                        ));
                        if p.kind == Kind::InspireDual {
                            wanted.push((t, "inspire_def", vec![(Attr::Def, F::FinalAddition,
                                self.world.stats[o as usize].def.mul(p.v("def")))], 0));
                        }
                    }
                }
                Kind::SleepSong => {
                    for t in enemies {
                        wanted.push((t, "o09_sleep_song", vec![], buff::ABN_SLEEP));
                    }
                    while s.next <= self.play_time && !self.support_kind(o,crate::trait_support::Kind::Bard) {
                        for t in &allies {
                            self.heal(
                                o,
                                *t,
                                self.world.stats[o as usize]
                                    .atk
                                    .mul(p.v("attack@atk_to_hp_recovery_ratio")),
                            );
                        }
                        s.next += Fp::ONE;
                    }
                }
                Kind::Camouflage => {
                    for t in self.live_ops.iter().copied().filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(o, t, 1)
                            && (t == o
                                || self.world.unit_meta[t as usize].actual_character && {
                                    let a = self.world.pos[t as usize];
                                    let b = self.world.pos[o as usize];
                                    (a.0 - b.0).abs() + (a.1 - b.1).abs() <= Fp::ONE
                                })
                    }) {
                        wanted.push((t, "o09_camouflage", vec![], buff::ABN_CAMOUFLAGE));
                    }
                }
                Kind::ConditionalRest => wanted.push((
                    o,
                    "o09_conditional_rest",
                    vec![
                        (Attr::BlockCnt, F::FinalScaler, Fp::ZERO),
                        (Attr::TauntLevel, F::Addition, p.v("taunt_level")),
                        (
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            F::Addition,
                            p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                        ),
                    ],
                    buff::ABN_DISARMED,
                )),
                _ => {}
            }
            let stale: Vec<_> = s
                .held
                .keys()
                .copied()
                .filter(|&(t, k)| !wanted.iter().any(|(v, n, _, _)| *v == t && *n == k))
                .collect();
            for k in stale {
                self.remove_buff(s.held.remove(&k).unwrap(), "o09_left_scope");
            }
            for (t, k, m, a) in wanted {
                if s.held.get(&(t,k)).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==m){continue;}
                if let Some(b)=s.held.remove(&(t,k)){self.remove_buff(b,"o09_aura_value_changed");}
                if let Some(b) = self.other_lz_buff(o, t, k, m, a) {
                    s.held.insert((t, k), b);
                }
            }
            self.other_lz_runtime.states.insert(o, s);
        }
    }
    pub(crate) fn finish_other_lz(&mut self, o: Uid, why: &str) {
        self.other_lz_support_finish(o, why);
        self.other_lz_reactive_finish(o, why);
        let mut state = self.other_lz_runtime.states.remove(&o);
        if why == "time_up" || why == "text_end" {
            if let Some(p) = self.other_lz_plan(o) {
                if why == "time_up" {
                    if let Some(mut state) = state.take() {
                        self.other_lz_channel_tick(o, &p, &mut state, &mut vec![]);
                        for (_, b) in state.held {
                            self.remove_buff(b, "o09_end");
                        }
                        self.other_lz_boundary(o, &p, true);
                        return;
                    }
                }
                self.other_lz_boundary(o, &p, true);
            }
        }
        if let Some(s) = state {
            for (_, b) in s.held {
                self.remove_buff(b, "o09_end");
            }
        }
    }
    pub(crate) fn other_lz_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self.other_lz_plan(o).filter(|_| self.other_lz_running(o)) else {
            return false;
        };
        if self.other_lz_support_attack(o, &p) {
            return true;
        }
        if self.other_lz_reactive_attack(o, &p) {
            return true;
        }
        if p.stop
            || p.kind == Kind::ConditionalRest
                && self.world.abnormal[o as usize] & buff::ABN_DISARMED != 0
        {
            return true;
        }
        if !matches!(
            p.kind,
            Kind::EnemySpeed | Kind::StackingSpeed | Kind::PermanentSecond
        ) {
            return false;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        if self.ops[ti].profession == "MEDIC" {
            if let Some((t, _, _, _)) = self.select_heal_target(o) {
                self.heal(o, t, self.world.stats[o as usize].atk);
                self.world.attack[o as usize].as_mut().unwrap().timer.next();
            }
            return true;
        }
        let mut ts = self.select_operator_targets(o, usize::MAX);
        if p.kind == Kind::StackingSpeed {
            for i in (1..ts.len()).rev() {
                let j = (self.rng.next_f64() * (i + 1) as f64) as usize;
                ts.swap(i, j);
                self.rng_rolls += 1;
            }
        }
        ts.truncate(p.targets);
        if ts.is_empty() {
            return true;
        }
        self.world.op_cast[o as usize] = None;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        for t in ts {
            self.active_attack_deliver(
                o,
                t,
                1,
                Fp::ONE,
                self.world.attack[o as usize].unwrap().damage_type,
                true,
            );
        }
        true
    }
}

#[path = "prefab_other_lz_reactive.rs"]
mod reactive;

#[path = "prefab_other_lz_support.rs"]
mod support;

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_DISARMED, 1i64<<11),
            (crate::buff::ABN_CAMOUFLAGE, 1i64<<17)] {
            let id = b.other_lz_buff(o, o, "native_input", vec![], flags).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let flags = u32::MAX;
        let id = b.other_lz_buff(o, o, "native_input", vec![], flags).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
