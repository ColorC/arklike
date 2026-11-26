//! [STUB OutputDamage/ModifyAttributeDataRangeOverride/ON_OWNER_FINISH]
use crate::{
    attributes::{Attr, AttrSet, FormulaItem as F},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_talent_hosts::{Kind as Host, Plan},
    event::Sink,
    fp::Fp,
    module_runtime_effects::Kind,
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    initialized: BTreeSet<(usize, usize)>,
    hides: BTreeMap<(Uid, usize), u32>,
    stacks: BTreeMap<Uid, (u32, Fp)>,
    skill_kill: BTreeMap<Uid, bool>,
    cooldown: BTreeMap<usize, Fp>,
    finished: BTreeSet<Uid>,
    fist: BTreeMap<Uid, bool>,
    floors: BTreeMap<Uid, (BTreeSet<String>, String)>,
    previous: BTreeMap<usize, crate::data::Cell>,
}
impl<S: Sink> Battle<S> {
    fn runtime_module_plans(&self, o: Uid) -> Vec<Kind> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |op| {
                self.ops[op.template as usize]
                    .equipment_talent_hosts
                    .iter()
                    .filter_map(|p| {
                        if let Host::RuntimeNext(k) = &p.kind {
                            Some(k.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
    }
    fn runtime_module_full(&self, o: Uid, mark: &str) -> bool {
        self.buffs.by_owner[o as usize].iter().any(|&b| !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).key==mark)
        || self.runtime_module_plans(o).iter().any(|p| matches!(p,Kind::DamageStacks{cap,..} if self.equipment_talent_hosts_runtime.runtime_next.stacks.get(&o).is_some_and(|&(n,end)|n>=*cap&&self.play_time<end)))
    }
    /// [STUB ON_SKILL_START/ON_OWNER_KILLED/ON_SKILL_END] One ordinary
    /// activation window records actual kills and awards one selected refund.
    pub(crate) fn runtime_module_skill_started(&mut self, o: Uid) {
        self.wave53_skill_start(o);
        self.goal54_skill_started(o);
        self.remaining54_skill_started(o);
        if self
            .runtime_module_plans(o)
            .iter()
            .any(|p| matches!(p, Kind::SkillRefund { .. } | Kind::EmptySkillRefund { .. }))
        {
            self.equipment_talent_hosts_runtime
                .runtime_next
                .skill_kill
                .insert(o, false);
        }
    }
    pub(crate) fn runtime_module_killed(&mut self, by: Option<Uid>) {
        if let Some(v) = by.and_then(|o| {
            self.equipment_talent_hosts_runtime
                .runtime_next
                .skill_kill
                .get_mut(&o)
        }) {
            *v = true;
        }
    }
    pub(crate) fn runtime_module_skill_finished(&mut self, o: Uid) {
        self.wave53_skill_finish(o);
        let Some(killed) = self
            .equipment_talent_hosts_runtime
            .runtime_next
            .skill_kill
            .remove(&o)
        else {
            return;
        };
        let sp = self
            .runtime_module_plans(o)
            .into_iter()
            .filter_map(|p| match p {
                Kind::SkillRefund { sp } if killed => Some(sp),
                Kind::EmptySkillRefund { sp } if !killed => Some(sp),
                _ => None,
            })
            .max();
        if let Some(sp) = sp {
            self.modify_entity_sp(o, sp, true, "module_skill_refund");
        }
    }
    pub(super) fn runtime_module_tick(
        &mut self,
        ti: usize,
        i: usize,
        source: Option<Uid>,
        p: &Plan,
        k: &Kind,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = source else {
            return;
        };
        if let Kind::SpeedFloor { mark } = k {
            self.equipment_talent_hosts_runtime
                .runtime_next
                .floors
                .entry(o)
                .or_insert_with(|| (p.members.clone(), mark.clone()));
        }
        match k {
            Kind::PassiveHide { attack } => {
                let key = (o, i);
                if self.literal_passive_window(o) {
                    if !self
                        .equipment_talent_hosts_runtime
                        .runtime_next
                        .hides
                        .contains_key(&key)
                    {
                        let mut spec = BuffSpec::simple(
                            "module_passive_hide",
                            SourceKind::Talent,
                            None,
                            vec![
                                (Attr::Atk, F::Multiplier, *attack),
                                (Attr::BlockCnt, F::FinalScaler, Fp::ZERO),
                            ],
                        );
                        spec.abnormal = crate::buff::ABN_CAMOUFLAGE;
                        spec.native_abnormal_flags = Ok(1i64 << 17); // [STUB Camouflage] 替身迷彩。
                        let spec = self.buffs.register(spec);
                        let Some(id) = self.add_buff(spec, o, Some(o)) else {
                            return;
                        };
                        self.equipment_talent_hosts_runtime
                            .runtime_next
                            .hides
                            .insert(key, id);
                    }
                } else if let Some(id) = self
                    .equipment_talent_hosts_runtime
                    .runtime_next
                    .hides
                    .remove(&key)
                {
                    self.remove_buff(id, "module_passive_end");
                }
            }
            Kind::DamageStacks { defense, speed, .. } => {
                if let Some((n, end)) = self
                    .equipment_talent_hosts_runtime
                    .runtime_next
                    .stacks
                    .get(&o)
                    .copied()
                {
                    if self.play_time < end {
                        self.equipment_host_mod(
                            (ti, i, o, 0),
                            Some(o),
                            vec![
                                (Attr::Def, F::Addition, defense.mul(Fp::from_int(n as i64))),
                                (
                                    Attr::AttackSpeed,
                                    F::Addition,
                                    speed.mul(Fp::from_int(n as i64)),
                                ),
                            ],
                            wanted,
                        );
                    }
                }
            }
            Kind::SpeedFloor { mark } if self.runtime_module_full(o, mark) => {
                for t in self.live_ops.clone() {
                    if self.world.alive[t as usize]
                        && self.world.side[t as usize] == self.world.side[o as usize]
                        && p.members.contains(&self.world.unit_meta[t as usize].id)
                    {
                        // A source-owned zero modifier drives ordinary recomputation
                        // on aura entry/exit. The range clamp is applied after fold.
                        self.equipment_host_mod(
                            (ti, i, t, 0),
                            Some(o),
                            vec![(Attr::AttackSpeed, F::Addition, Fp::ZERO)],
                            wanted,
                        );
                    }
                }
            }
            Kind::MapSummon {
                enabled: true,
                extra,
                ..
            } if !self
                .equipment_talent_hosts_runtime
                .runtime_next
                .initialized
                .contains(&(ti, i)) =>
            {
                if self.runtime_module_stock_capacity(ti, *extra) {
                    self.equipment_talent_hosts_runtime
                        .runtime_next
                        .initialized
                        .insert((ti, i));
                }
            }
            _ => {}
        }
    }
    pub(crate) fn runtime_module_attribute_floor(&self, o: Uid, a: &mut AttrSet) {
        let active = self
            .equipment_talent_hosts_runtime
            .runtime_next
            .floors
            .iter()
            .any(|(&source, (members, mark))| {
                self.world.alive[source as usize]
                    && !self.world.disappeared[source as usize]
                    && self.world.side[o as usize] == self.world.side[source as usize]
                    && members.contains(&self.world.unit_meta[o as usize].id)
                    && self.runtime_module_full(source, mark)
            });
        if active {
            a.fin[Attr::AttackSpeed.idx()] =
                a.get(Attr::AttackSpeed).max(a.raw[Attr::AttackSpeed.idx()]);
        }
    }
    pub(crate) fn runtime_module_born(&mut self, o: Uid) {
        let Some(ti) = self.world.op[o as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return;
        };
        let cell = crate::world::World::cell_of(self.world.pos[o as usize]);
        for p in self.runtime_module_plans(o) {
            if let Kind::Redeploy {
                attack, duration, ..
            } = p
            {
                if self
                    .equipment_talent_hosts_runtime
                    .runtime_next
                    .previous
                    .get(&ti)
                    .is_some_and(|&old| {
                        crate::module_runtime_effects::redeploy_range(&self.ops[ti], old, cell)
                    })
                {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "module_redeployment_attack",
                        SourceKind::Talent,
                        Some(duration),
                        vec![(Attr::Atk, F::Multiplier, attack)],
                    ));
                    self.add_buff(spec, o, Some(o));
                }
                self.equipment_talent_hosts_runtime
                    .runtime_next
                    .previous
                    .insert(ti, cell);
            }
        }
    }
    pub(crate) fn runtime_module_respawn_period(&self, ti: usize, seconds: Fp) -> Fp {
        self.ops[ti]
            .equipment_talent_hosts
            .iter()
            .fold(seconds, |out, p| match p.kind {
                Host::RuntimeNext(Kind::Respawn { seconds }) => out + seconds,
                _ => out,
            })
    }
    pub(crate) fn runtime_module_deploy_tile_allowed(
        &self,
        ti: usize,
        c: crate::data::Cell,
    ) -> bool {
        if !crate::module_runtime_effects::has_redeploy(&self.ops[ti])
            || self.ops[ti].melee
            || !self.level.tile(c).is_some_and(|t| t.buildable == 1)
        {
            return true;
        }
        self.equipment_talent_hosts_runtime
            .runtime_next
            .previous
            .get(&ti)
            .is_some_and(|&old| {
                crate::module_runtime_effects::redeploy_range(&self.ops[ti], old, c)
            })
    }
    fn mode_attack_talent_chance(&self, owner: Uid) -> Option<Fp> {
        let state = self.skill_state(owner)?;
        state.active?;
        let plan = self.ops[state.def as usize].skill.as_ref()?.prefab.as_ref()?;
        let (mode, _) = plan.mode.as_ref()?;
        let current = self.world.comp[owner as usize].as_ref()?;
        (current.mode_known && current.mode_present && current.mode == *mode)
            .then_some(plan.mode_attack_talent_chance)
            .flatten()
    }

    /// ProbAdditionNextAtkTalent.OnBeforeAttack  decides
    /// before CastToTarget can select a random group child.
    pub(crate) fn runtime_module_before_attack(&mut self, o: Uid) {
        self.runtime_module_after_attack(o);
        for p in self.runtime_module_plans(o) {
            if let Kind::Fist { chance, .. } = p {
                let chance = self.mode_attack_talent_chance(o).unwrap_or(chance);
                let yes = chance >= Fp::ONE || (chance > Fp::ZERO && self.roll(chance));
                self.equipment_talent_hosts_runtime
                    .runtime_next
                    .fist
                    .insert(o, yes);
            }
        }
    }
    /// ProbAdditionNextAtkTalent.OnAfterAttack  detaches
    /// the ability when the cast ends or is interrupted.
    pub(crate) fn runtime_module_after_attack(&mut self, o: Uid) {
        self.equipment_talent_hosts_runtime.runtime_next.fist.remove(&o);
    }

    pub(crate) fn runtime_module_attack(&self, o: Uid, t: Uid, atk: Fp, attack: bool) -> Fp {
        if !attack {
            return atk;
        }
        self.runtime_module_plans(o)
            .iter()
            .fold(atk, |atk, p| match p {
                Kind::StunHunter { scale }
                    if self.world.abnormal[t as usize] & crate::buff::ABN_STUNNED != 0 =>
                {
                    atk.mul(*scale)
                }
                Kind::Fist { scale, .. }
                    if self
                        .equipment_talent_hosts_runtime
                        .runtime_next
                        .fist
                        .get(&o)
                        == Some(&true) =>
                {
                    atk.mul(*scale)
                }
                _ => atk,
            })
    }
    pub(crate) fn runtime_module_target_priority(&self, o: Uid, t: Uid) -> u8 {
        for p in self.runtime_module_plans(o) {
            match p {
                Kind::StunHunter { .. } => {
                    return u8::from(
                        self.world.abnormal[t as usize] & crate::buff::ABN_STUNNED == 0,
                    )
                }
                Kind::ElementAttack { .. } => {
                    return u8::from(
                        self.world.element[t as usize].until[1..]
                            .iter()
                            .any(|&end| end > self.play_time),
                    )
                }
                _ => {}
            }
        }
        0
    }
    pub(crate) fn runtime_module_preferred_target(&self, o: Uid) -> Option<Uid> {
        if !self
            .runtime_module_plans(o)
            .iter()
            .any(|p| matches!(p, Kind::StunHunter { .. } | Kind::ElementAttack { .. }))
        {
            return None;
        }
        // Preserve the ordinary selector's legal set and ordering within each
        // textual preference group, including blocked and untargetable rules.
        self.select_operator_targets(o, usize::MAX)
            .into_iter()
            .find(|&t| self.runtime_module_target_priority(o, t) == 0)
    }
    pub(crate) fn runtime_module_output(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        attack: bool,
        amount: Fp,
    ) {
        let Some(o) = src.filter(|&o| {
            amount > Fp::ZERO && self.world.side[o as usize] != self.world.side[dst as usize]
        }) else {
            return;
        };
        for p in self.runtime_module_plans(o) {
            match p {
                Kind::DamageStacks { cap, duration, .. } => {
                    let st = self
                        .equipment_talent_hosts_runtime
                        .runtime_next
                        .stacks
                        .entry(o)
                        .or_insert((0, Fp::ZERO));
                    st.0 = if self.play_time < st.1 {
                        (st.0 + 1).min(cap)
                    } else {
                        1.min(cap)
                    };
                    st.1 = self.play_time + duration;
                }
                Kind::ElementAttack { normal, elite } if attack => {
                    let rank = self.world.enemy[dst as usize]
                        .and_then(|e| self.level.enemies.get(e.template as usize))
                        .map_or(0, |e| e.level_type);
                    let ratio = if rank > 0 { elite } else { normal };
                    let value = self.world.stats[o as usize].atk.mul(ratio);
                    for kind in [2, 3, 4] {
                        self.element_add(o, dst, kind, value, Fp::ONE);
                    }
                }
                Kind::AppendArts { scale } if attack => {
                    self.node_damage(super::damage::NodePacket {
                        src: Some(o),
                        at: dst,
                        dst,
                        atk: self.world.stats[o as usize].atk.mul(scale),
                        dtype: DamageType::Magical,
                        attack_type: Some(crate::damage_context::SourceAttackType::ADDITION),
                        calc: false,
                        skip: true,
                        unhurtable: true,
                        ignore_for_sp: false,
                    });
                }
                Kind::Fist {
                    attack: reduction,
                    duration,
                    ..
                } if attack
                    && self
                        .equipment_talent_hosts_runtime
                        .runtime_next
                        .fist
                        .get(&o)
                        == Some(&true) =>
                {
                    let mut spec = BuffSpec::simple(
                        "module_fist_attack_down",
                        SourceKind::Talent,
                        Some(duration),
                        vec![(Attr::Atk, F::Multiplier, reduction)],
                    );
                    spec.refresh_when_stack_max = true;
                    let id = self.buffs.register(spec);
                    self.add_buff(id, dst, Some(o));
                }
                _ => {}
            }
        }
    }
    pub(crate) fn runtime_module_token_created(&mut self, o: Uid, t: Uid) {
        let Some(ti) = self.world.op[o as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return;
        };
        for p in self.runtime_module_plans(o) {
            if let Kind::MapSummon {
                enabled: true,
                respawn,
                ..
            } = p
            {
                let token = self.world.op[t as usize].as_ref().unwrap().template as usize;
                self.equipment_talent_hosts_runtime
                    .runtime_next
                    .cooldown
                    .insert(
                        ti,
                        self.play_time
                            + Fp::from_int(self.ops[token].respawn_time).mul(Fp::ONE + respawn),
                    );
            }
        }
    }
    pub(crate) fn runtime_module_can_deploy(&self, o: Uid) -> bool {
        self.world.op[o as usize].as_ref().is_none_or(|o| {
            self.equipment_talent_hosts_runtime
                .runtime_next
                .cooldown
                .get(&(o.template as usize))
                .is_none_or(|&at| self.play_time >= at)
        })
    }
    pub(crate) fn runtime_module_token_finished(&mut self, t: Uid) {
        let Some(o) = self.world.unit_meta[t as usize].token_host else {
            return;
        };
        let plans = self.runtime_module_plans(o);
        if !plans
            .iter()
            .any(|p| matches!(p, Kind::MapSummon { enabled: true, .. }))
        {
            return;
        }
        if !self
            .equipment_talent_hosts_runtime
            .runtime_next
            .finished
            .insert(t)
        {
            return;
        }
        for p in plans {
            if let Kind::MapSummon {
                enabled: true,
                chance,
                sp,
                ..
            } = p
            {
                self.modify_entity_sp(o, sp, false, "module_token_finish_sp");
                if self.roll(chance) {
                    self.summon_gain(o, 1);
                }
            }
        }
    }
}
