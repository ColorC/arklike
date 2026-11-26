//! [STUB CastSkill/AbilitySequenceGroup] Literal compound-control lifecycle.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    crowd_special::{Kind, Plan},
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    snapshot::Direction,
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};

struct State {
    plan: Arc<Plan>,
    start: Fp,
    next: Fp,
    phase: u8,
    shots: usize,
    stacks: usize,
    upgraded: bool,
    held: Vec<u32>,
    dynamic: Option<u32>,
    center: Option<(Fp, Fp)>,
    origin: Option<((Fp, Fp), Cell)>,
    killed: bool,
    observed_sleep: BTreeMap<Uid, Fp>,
    rescue: BTreeMap<Uid, u32>,
}
#[derive(Default)]
pub struct Runtime {
    states: BTreeMap<Uid, State>,
    uses: BTreeMap<usize, usize>,
    camouflage: BTreeMap<Uid, u32>,
    coins: BTreeMap<usize, usize>,
    reload_bonus: BTreeMap<Uid, usize>,
    ammo: BTreeMap<Uid, (usize, Fp)>,
    camouflage_enabled: std::collections::BTreeSet<Uid>,
}
impl<S: Sink> Battle<S> {
    fn special_cc_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let s = self.skill_state(owner)?;
        self.ops[s.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .special_cc
            .clone()
    }
    fn special_cc_contains(&self, owner: Uid, target: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let c = World::cell_of(self.world.pos[target as usize]);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let bit = (c.row * self.level.width + c.col) as usize;
        op.range_bits
            .get(bit / 64)
            .is_some_and(|bits| bits & (1u64 << (bit % 64)) != 0)
    }
    fn special_cc_targets(&self, owner: Uid, ground: bool, sleeping: bool) -> Vec<Uid> {
        let mut v: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                let i = e as usize;
                self.world.alive[i]
                    && self.world.hp[i] > Fp::ZERO
                    && (!ground || self.world.enemy[i].is_some_and(|e| !e.flying))
                    && (sleeping || self.world.abnormal[i] & crate::buff::ABN_TARGET_FREE_SET == 0)
                    && self.special_cc_contains(owner, e)
            })
            .collect();
        // 假设：未指定的同优先级目标用距施法者距离、注册UID排序。
        let pos = self.world.pos[owner as usize];
        v.sort_by_key(|&e| {
            let p = self.world.pos[e as usize];
            (
                (p.0 - pos.0).mul(p.0 - pos.0) + (p.1 - pos.1).mul(p.1 - pos.1),
                e,
            )
        });
        v
    }
    fn special_cc_near(&self, center: (Fp, Fp), radius: Fp, ground: bool) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                let i = e as usize;
                let p = self.world.pos[i];
                self.world.alive[i]
                    && self.world.hp[i] > Fp::ZERO
                    && (!ground || self.world.enemy[i].is_some_and(|e| !e.flying))
                    && self.world.abnormal[i] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && (p.0 - center.0).mul(p.0 - center.0) + (p.1 - center.1).mul(p.1 - center.1)
                        <= radius.mul(radius)
            })
            .collect()
    }
    fn special_cc_attr(
        &mut self,
        owner: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        if mods.is_empty() {
            return None;
        }
        let spec = self
            .buffs
            .register(BuffSpec::simple(key, SourceKind::Skill, None, mods));
        self.add_buff(spec, owner, Some(owner))
    }
    fn special_cc_remove(&mut self, ids: impl IntoIterator<Item = u32>) {
        for id in ids {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "crowd_special_clear");
            }
        }
    }
    fn special_cc_complete(&mut self, owner: Uid, why: &'static str) {
        if let Some(id) = self.skill_state(owner).and_then(|s| s.active) {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, why);
            }
        }
    }
    fn special_cc_cost(&mut self, owner: Uid, value: Fp) {
        let pre = self.cost;
        self.cost = (self.cost + value.floor_int()).min(self.level.options.max_cost);
        if pre != self.cost {
            self.emit_cost_change(Some(owner), "crowd_special", pre, self.cost);
        }
    }
    fn special_cc_shot(&mut self, owner: Uid, target: Uid, scale: Fp, dtype: DamageType) {
        if self.world.alive[target as usize] {
            self.deal_damage(
                owner,
                target,
                self.world.stats[owner as usize].atk.mul(scale),
                dtype,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
    pub(crate) fn crowd_special_sp_cost(&self, owner: Uid) -> Option<Fp> {
        let p = self.special_cc_plan(owner)?;
        match p.kind {
            Kind::ChantMode => Some(p.value("sp_cost")),
            Kind::ChantBlast => Some(p.value("skill_cost_min_sp")),
            _ => None,
        }
    }
    pub(crate) fn crowd_special_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.special_cc_plan(owner) else {
            return true;
        };
        if matches!(
            p.kind,
            Kind::ChargeEndBlast
                | Kind::SleepThenAttack
                | Kind::ConditionalSlow
                | Kind::DecayingCamouflage
                | Kind::Coins
                | Kind::SleepCascade
                | Kind::StackSplash
        ) {
            return true;
        }
        !self
            .special_cc_targets(
                owner,
                matches!(
                    p.kind,
                    Kind::Flag | Kind::Anchor | Kind::LevitateWeight | Kind::LevitateBombard
                ),
                false,
            )
            .is_empty()
    }
    pub(crate) fn close_crowd_special(&mut self, owner: Uid) -> bool {
        let Some(state) = self.special_cc_runtime.states.get(&owner) else {
            return false;
        };
        if !state.plan.manual_close() || state.plan.kind == Kind::ChantMode && state.upgraded {
            return false;
        }
        self.special_cc_complete(owner, "discard");
        true
    }
    pub(crate) fn cast_crowd_special(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.special_cc_plan(owner) else {
            return false;
        };
        let Some(skill) = self.skill_state(owner) else {
            return false;
        };
        let def = skill.def as usize;
        let used = self.special_cc_runtime.uses.entry(def).or_default();
        *used += 1;
        let upgraded = *used > 1;
        self.special_cc_runtime.camouflage_enabled.remove(&owner);
        if let Some(id) = self.special_cc_runtime.camouflage.remove(&owner) {
            self.special_cc_remove([id]);
        }
        let active = self.add_buff(spec, owner, Some(owner));
        if let Some(mut s) = self.skill_state(owner) {
            s.active = active;
            self.set_skill_state(owner, s);
        }
        self.skill_active_since.insert(owner, self.frame);
        self.world.op_cast[owner as usize] = None;
        self.rebuild_range(owner);
        let mut state = State {
            plan: p.clone(),
            start: self.play_time,
            next: self.play_time,
            phase: 0,
            shots: 0,
            stacks: 0,
            upgraded,
            held: vec![],
            dynamic: None,
            center: None,
            origin: None,
            killed: false,
            observed_sleep: BTreeMap::new(),
            rescue: BTreeMap::new(),
        };
        let mut mods = vec![];
        // The same additive/multiplier attribute chain serves all these prose
        // shapes; temporary modifiers are removed together with the holder.
        if !matches!(p.kind, Kind::ChargeEndBlast | Kind::ChantMode) && p.value("atk") != Fp::ZERO {
            mods.push((Attr::Atk, FormulaItem::Multiplier, p.value("atk")));
        }
        if p.kind == Kind::Anchor {
            mods.push((Attr::MaxHp, FormulaItem::Multiplier, p.value("max_hp")));
        }
        if p.kind == Kind::StackSplash {
            mods.push((
                Attr::BaseAttackTime,
                FormulaItem::Addition,
                p.value("base_attack_time"),
            ));
        }
        if p.kind == Kind::DecayingCamouflage {
            mods.push((
                Attr::AbilityRangeForwardExtend,
                FormulaItem::Addition,
                Fp::ONE,
            ));
        }
        if let Some(id) = self.special_cc_attr(owner, "crowd_special_attributes", mods) {
            state.held.push(id);
        }
        match p.kind {
            Kind::ChargeEndBlast => state.next = self.play_time + p.duration,
            Kind::SleepThenAttack => {
                for t in self
                    .special_cc_targets(owner, false, false)
                    .into_iter()
                    .take(p.count("max_target"))
                {
                    self.literal_cc_status(owner, t, "sleep", p.value("sleep"));
                }
                state.next = self.play_time + p.value("sleep");
            }
            Kind::ConditionalSlow => {
                self.special_cc_cost(owner, p.value("cost"));
                for t in self
                    .special_cc_targets(owner, false, false)
                    .into_iter()
                    .take(p.count("max_target"))
                {
                    let slow = self.buffs.by_owner[t as usize].iter().any(|&id| {
                        let b = &self.buffs.insts[id as usize];
                        !b.finished
                            && b.enabled
                            && self.buffs.specs[b.spec as usize].key.contains("sluggish")
                    });
                    self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Magical);
                    self.literal_cc_status(owner, t, "sluggish", p.value("sluggish"));
                    if slow {
                        self.literal_cc_status(owner, t, "stun", p.value("stun"));
                    }
                }
                state.phase = 2;
            }
            Kind::DecayingCamouflage => self.special_cc_cost(owner, p.value("cost")),
            Kind::Flag => {
                self.special_cc_cost(owner, p.value("cost"));
                if let Some(&t) = self.special_cc_targets(owner, true, false).first() {
                    let center = self.world.pos[t as usize];
                    state.center = Some(center);
                    // 假设：未写半径的投旗冲击与周围8格光环都取1.5格。
                    for e in self.special_cc_near(center, Fp::from_data(1.5), false) {
                        self.special_cc_shot(owner, e, p.value("atk_scale"), DamageType::Physical);
                        self.literal_cc_status(owner, e, "stun", p.value("stun"));
                    }
                }
            }
            Kind::ChantMode | Kind::ChantBlast => {
                state.next = self.play_time + p.value("chant_duration");
                // Mana is spent when the chant finishes, as the text states.
                let cost = self.crowd_special_sp_cost(owner).unwrap();
                if let Some(mut s) = self.skill_state(owner) {
                    s.sp += cost;
                    self.set_skill_state(owner, s);
                }
            }
            Kind::Anchor => {
                state.origin = Some((
                    self.world.pos[owner as usize],
                    self.world.op[owner as usize].as_ref().unwrap().tile,
                ));
                let origin = self.world.pos[owner as usize];
                let dir = self.world.op[owner as usize].as_ref().unwrap().range_dir;
                let axis = match dir {
                    Direction::Up => (Fp::ZERO, Fp::ONE),
                    Direction::Right => (Fp::ONE, Fp::ZERO),
                    Direction::Down => (Fp::ZERO, -Fp::ONE),
                    Direction::Left => (-Fp::ONE, Fp::ZERO),
                };
                let target = self
                    .special_cc_targets(owner, true, false)
                    .into_iter()
                    .find(|&t| {
                        let q = self.world.pos[t as usize];
                        let cross = (q.0 - origin.0).mul(axis.1) - (q.1 - origin.1).mul(axis.0);
                        cross.abs() <= Fp::from_data(0.5)
                    });
                // 假设：文字未给出飞行速度，船锚在本次施放结算第一
                // 个碰撞点；最远位置由技能rangeId前沿给出。
                let reach = self.ops[def]
                    .skill_range
                    .as_ref()
                    .and_then(|g| g.iter().map(|(_, c)| *c).max())
                    .unwrap_or(4)
                    .max(1);
                let center = target.map(|t| self.world.pos[t as usize]).unwrap_or((
                    origin.0 + axis.0.mul(Fp::from_int(reach as i64)),
                    origin.1 + axis.1.mul(Fp::from_int(reach as i64)),
                ));
                for e in self.special_cc_near(center, p.value("projectile_range"), false) {
                    self.special_cc_shot(owner, e, p.value("atk_scale"), DamageType::Physical);
                    self.literal_cc_status(owner, e, "stun", p.value("stun"));
                }
                let cell = World::cell_of(center);
                if self
                    .level
                    .tile(cell)
                    .is_some_and(|t| t.height_type == 0 && t.buildable & 1 != 0)
                    && !self.live_ops.iter().any(|&a| {
                        a != owner
                            && self.world.alive[a as usize]
                            && self.world.op[a as usize]
                                .as_ref()
                                .is_some_and(|a| a.tile == cell)
                    })
                {
                    for e in self.live_hostiles() {
                        if self.world.blocked_by[e as usize] == Some(owner) {
                            self.release_block(e);
                        }
                    }
                    self.world.pos[owner as usize] =
                        (Fp::from_int(cell.col as i64), Fp::from_int(cell.row as i64));
                    self.world.op[owner as usize].as_mut().unwrap().tile = cell;
                    self.rebuild_range(owner);
                }
            }
            Kind::LevitateWeight => {
                for t in self
                    .special_cc_targets(owner, true, false)
                    .into_iter()
                    .take(p.count("max_target"))
                {
                    self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Physical);
                    let mass = self.effective_enemy_mass(t as u32);
                    if mass <= p.value("value").floor_int() {
                        self.literal_cc_status(owner, t, "levitate", p.value("levitate"));
                    }
                }
                state.phase = 2;
            }
            Kind::LevitateBombard => {
                for t in self.special_cc_targets(owner, true, false) {
                    self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Physical);
                    self.literal_cc_status(owner, t, "levitate", p.value("levitate"));
                }
                state.next = self.play_time + p.value("multi_hit_interval");
            }
            _ => {}
        }
        self.special_cc_runtime.states.insert(owner, state);
        true
    }
    pub(crate) fn tick_crowd_special(&mut self) {
        // Automatic full-charge activation uses the normal skill/SP input path.
        for owner in self.live_ops.clone() {
            if let Some(p) = self
                .special_cc_plan(owner)
                .filter(|p| p.kind == Kind::ChargeBurst)
            {
                if let Some(s) = self.skill_state(owner) {
                    let def = self.ops[s.def as usize].skill.as_ref().unwrap();
                    if s.active.is_none()
                        && s.charges + u32::from(s.sp >= def.sp_cost) >= def.max_charge
                        && !self.skill_locked(owner)
                    {
                        self.cast_skill(owner, "auto");
                    }
                }
                let _ = p;
            }
        }
        for owner in self.special_cc_runtime.camouflage_enabled.clone() {
            if !self.world.alive[owner as usize] {
                self.special_cc_runtime.camouflage_enabled.remove(&owner);
                self.special_cc_runtime.camouflage.remove(&owner);
                continue;
            }
            let blocking = self.live_hostiles().iter().any(|&e| {
                self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(owner)
            });
            if blocking {
                if let Some(id) = self.special_cc_runtime.camouflage.remove(&owner) {
                    self.special_cc_remove([id]);
                }
            } else if !self.special_cc_runtime.camouflage.contains_key(&owner)
                && self.world.alive[owner as usize]
            {
                let mut spec =
                    BuffSpec::simple("crowd_special_camouflage", SourceKind::Skill, None, vec![]);
                spec.abnormal = crate::buff::ABN_INVISIBLE;
                spec.native_abnormal_flags = Ok(1i64 << 17);
                let spec = self.buffs.register(spec);
                if let Some(id) = self.add_buff(spec, owner, Some(owner)) {
                    self.special_cc_runtime.camouflage.insert(owner, id);
                }
            }
        }
        let owners: Vec<_> = self.special_cc_runtime.states.keys().copied().collect();
        for owner in owners {
            let Some(mut st) = self.special_cc_runtime.states.remove(&owner) else {
                continue;
            };
            if !self.world.alive[owner as usize] {
                self.special_cc_runtime.states.insert(owner, st);
                self.finish_crowd_special(owner, "owner_dead");
                continue;
            }
            let p = st.plan.clone();
            let elapsed = self.play_time - st.start;
            match p.kind {
                Kind::ChargeEndBlast | Kind::DecayingCamouflage | Kind::StackSplash => {
                    let ratio = if p.duration > Fp::ZERO {
                        elapsed.div(p.duration).clamp(Fp::ZERO, Fp::ONE)
                    } else {
                        Fp::ONE
                    };
                    let mods = match p.kind {
                        Kind::ChargeEndBlast => vec![(
                            Attr::Atk,
                            FormulaItem::Multiplier,
                            p.value("atk").mul(ratio),
                        )],
                        Kind::DecayingCamouflage => vec![(
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.value("attack_speed").mul(Fp::ONE - ratio),
                        )],
                        _ => vec![(
                            Attr::Atk,
                            FormulaItem::Multiplier,
                            p.value("attack@atk").mul(Fp::from_int(st.stacks as i64)),
                        )],
                    };
                    if let Some(id) = st.dynamic.take() {
                        self.special_cc_remove([id]);
                    }
                    st.dynamic = self.special_cc_attr(owner, "crowd_special_dynamic", mods);
                }
                Kind::SleepThenAttack if st.phase == 0 && self.play_time >= st.next => {
                    st.phase = 1;
                    if let Some(id) = self.special_cc_attr(
                        owner,
                        "crowd_special_awake_speed",
                        vec![(
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.value("attack_speed"),
                        )],
                    ) {
                        st.held.push(id);
                    }
                }
                Kind::Flag => {
                    if let Some(c) = st.center {
                        for e in self.special_cc_near(c, Fp::from_data(1.5), false) {
                            self.literal_cc_status(
                                owner,
                                e,
                                "sluggish",
                                self.dt.mul(Fp::from_int(2)),
                            );
                        }
                    }
                }
                Kind::ChantMode if st.phase == 0 && self.play_time >= st.next => {
                    if let Some(mut s) = self.skill_state(owner) {
                        s.sp = (s.sp - p.value("sp_cost")).max(Fp::ZERO);
                        self.set_skill_state(owner, s);
                    }
                    let mut mods = vec![(Attr::Atk, FormulaItem::Multiplier, p.value("atk"))];
                    if st.upgraded {
                        mods.push((
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.value("attack_speed"),
                        ));
                        mods.push((
                            Attr::AbilityRangeForwardExtend,
                            FormulaItem::Addition,
                            Fp::ONE,
                        ));
                    }
                    if let Some(id) = self.special_cc_attr(owner, "crowd_special_familiar", mods) {
                        st.held.push(id);
                    }
                    self.rebuild_range(owner);
                    st.phase = 1;
                }
                Kind::ChantBlast if self.play_time >= st.next => {
                    if st.phase == 0 {
                        if let Some(mut s) = self.skill_state(owner) {
                            s.sp = (s.sp - p.value("skill_cost_min_sp")).max(Fp::ZERO);
                            self.set_skill_state(owner, s);
                        }
                        self.special_cc_blast_chant(owner, &p);
                        st.phase = 1;
                        st.next = self.play_time + p.value("extra_chant_duration");
                    } else if st.phase == 1 {
                        let mut n = 0;
                        if let Some(mut s) = self.skill_state(owner) {
                            n = s.sp.div(p.value("sp_cost_extra")).floor_int().max(0) as usize;
                            s.sp = Fp::ZERO;
                            self.set_skill_state(owner, s);
                        }
                        st.shots = n;
                        st.phase = 2;
                        st.next = self.play_time;
                    } else if st.shots > 0 {
                        self.special_cc_blast_chant(owner, &p);
                        st.shots -= 1;
                        st.next += p.value("interval");
                    } else {
                        st.phase = 3;
                    }
                }
                Kind::LevitateBombard if self.play_time >= st.next => {
                    if st.shots < p.count("multi_times") {
                        let targets = self.special_cc_targets(owner, false, false);
                        if !targets.is_empty() {
                            let t = targets[self.roll_index(targets.len())];
                            let center = self.world.pos[t as usize];
                            // 假设：轰击的“小范围”半径1.1格。
                            for e in self.special_cc_near(center, Fp::from_data(1.1), false) {
                                self.special_cc_shot(
                                    owner,
                                    e,
                                    p.value("multi_atk_scale"),
                                    DamageType::Physical,
                                );
                            }
                        }
                        st.shots += 1;
                        st.next += p.value("multi_hit_interval");
                        // The last authored bombardment is the end of this
                        // instantaneous sequence; do not wait for a phantom hit.
                        if st.shots == p.count("multi_times") {
                            st.phase = 2;
                        }
                    } else {
                        st.phase = 2;
                    }
                }
                _ => {}
            }
            if p.kind == Kind::SleepCascade {
                let asleep: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&e| {
                        self.world.alive[e as usize]
                            && self.world.abnormal[e as usize] & crate::buff::ABN_SLEEP != 0
                    })
                    .collect();
                let woke: Vec<_> = st
                    .observed_sleep
                    .iter()
                    .filter(|(e, _)| !asleep.contains(e))
                    .map(|(&e, &start)| (e, start))
                    .collect();
                for (e, start) in woke {
                    st.observed_sleep.remove(&e);
                    self.special_cc_sleep_burst(owner, e, start, &p);
                }
                for e in asleep {
                    st.observed_sleep.entry(e).or_insert(self.play_time);
                }
                let full: Vec<_> = st
                    .rescue
                    .iter()
                    .filter(|(&e, _)| {
                        !self.world.alive[e as usize]
                            || self.world.hp[e as usize] >= self.world.stats[e as usize].max_hp
                    })
                    .map(|(&e, &id)| (e, id))
                    .collect();
                for (e, id) in full {
                    st.rescue.remove(&e);
                    self.special_cc_remove([id]);
                }
            }
            let done = st.phase == 2
                && matches!(
                    p.kind,
                    Kind::ConditionalSlow | Kind::LevitateWeight | Kind::LevitateBombard
                )
                || st.phase == 3 && p.kind == Kind::ChantBlast
                || p.duration > Fp::ZERO
                    && elapsed >= p.duration
                    && !(p.kind == Kind::SecondInfinite && st.upgraded);
            self.special_cc_runtime.states.insert(owner, st);
            if done {
                self.special_cc_complete(owner, "time_up");
            }
        }
    }
    fn special_cc_blast_chant(&mut self, owner: Uid, p: &Plan) {
        let center = self
            .special_cc_targets(owner, false, false)
            .first()
            .map(|&t| self.world.pos[t as usize])
            .unwrap_or(self.world.pos[owner as usize]);
        // 假设：正前方爆炸以首个范围目标为中心，文字未给出半径取1.5格。
        for e in self.special_cc_near(center, Fp::from_data(1.5), false) {
            self.special_cc_shot(owner, e, p.value("atk_scale"), DamageType::Magical);
        }
        let high = self
            .level
            .tiles
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                if t.height_type != 1 {
                    return None;
                }
                let pos = (
                    Fp::from_int((i as i32 % self.level.width) as i64),
                    Fp::from_int((i as i32 / self.level.width) as i64),
                );
                ((pos.0 - center.0).mul(pos.0 - center.0)
                    + (pos.1 - center.1).mul(pos.1 - center.1)
                    <= Fp::from_data(2.25))
                .then_some(pos)
            })
            .collect::<Vec<_>>();
        for pos in high {
            for e in self.special_cc_near(pos, Fp::from_data(1.5), false) {
                self.literal_cc_status(owner, e, "stun", p.value("stun"));
            }
        }
    }
    fn special_cc_sleep_burst(&mut self, owner: Uid, target: Uid, start: Fp, p: &Plan) {
        let center = self.world.pos[target as usize];
        // 假设：未说明的伤害成长在完整一次5秒沉睡期间线性增长。
        let ratio = (self.play_time - start)
            .div(p.value("sleep"))
            .clamp(Fp::ZERO, Fp::ONE);
        let scale = p.value("min_atk_scale")
            + (p.value("max_atk_scale") - p.value("min_atk_scale")).mul(ratio);
        if self.world.alive[target as usize] {
            self.special_cc_shot(owner, target, scale, DamageType::Magical);
        }
        let candidates: Vec<_> = self
            .special_cc_near(center, p.value("range_radius"), false)
            .into_iter()
            .filter(|&e| e != target)
            .collect();
        if let Some(&e) = candidates.first() {
            self.literal_cc_status(owner, e, "sleep", p.value("sleep"));
        }
    }
    pub(crate) fn crowd_special_attack(&mut self, owner: Uid) -> bool {
        let Some(mut st) = self.special_cc_runtime.states.remove(&owner) else {
            if self
                .special_cc_plan(owner)
                .is_some_and(|p| p.kind == Kind::AmmoShot)
            {
                return self.crowd_special_hunter_attack(owner);
            }
            return false;
        };
        let p = st.plan.clone();
        let stopped = matches!(
            p.kind,
            Kind::ChargeEndBlast
                | Kind::Flag
                | Kind::ChantBlast
                | Kind::LevitateBombard
                | Kind::ConditionalSlow
                | Kind::LevitateWeight
        ) || matches!(p.kind, Kind::SleepThenAttack | Kind::ChantMode)
            && st.phase == 0;
        if stopped {
            self.special_cc_runtime.states.insert(owner, st);
            self.op_cooldown_tick(owner);
            return true;
        }
        let ready = matches!(p.kind, Kind::ChargeBurst | Kind::AmmoShot)
            || self.normal_attack_ready(owner, false, false);
        if !ready {
            self.special_cc_runtime.states.insert(owner, st);
            self.op_cooldown_tick(owner);
            return true;
        }
        let mut targets = self.special_cc_targets(owner, false, false);
        if p.kind == Kind::DecayingCamouflage {
            targets.retain(|&e| self.world.blocked_by[e as usize] == Some(owner));
        }
        if targets.is_empty() {
            self.special_cc_runtime.states.insert(owner, st);
            self.op_cooldown_tick(owner);
            return true;
        }
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        let dtype = self.world.attack[owner as usize]
            .as_ref()
            .unwrap()
            .damage_type;
        let mut done = false;
        match p.kind {
            Kind::ChargeBurst => {
                let target = targets[0];
                for _ in 0..4 {
                    self.special_cc_shot(
                        owner,
                        target,
                        p.value("atk_scale_1"),
                        DamageType::Physical,
                    );
                }
                let mut charged = false;
                if let Some(mut s) = self
                    .skill_state(owner)
                    .filter(|_| p.value("can_volley_extra") > Fp::ZERO)
                {
                    let cost = self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
                    if s.charges > 0 {
                        s.charges -= 1;
                        charged = true;
                    } else if s.sp >= cost {
                        s.sp -= cost;
                        charged = true;
                    }
                    self.set_skill_state(owner, s);
                }
                if charged {
                    for _ in 0..5 {
                        let available = self.special_cc_targets(owner, false, false);
                        if available.is_empty() {
                            break;
                        }
                        let t = available[0];
                        self.special_cc_shot(
                            owner,
                            t,
                            p.value("atk_scale_2"),
                            DamageType::Physical,
                        );
                        if self.roll(p.value("stun_prob")) {
                            self.literal_cc_status(owner, t, "stun", p.value("stun"));
                        }
                    }
                }
                done = true;
            }
            Kind::SecondInfinite => {
                let first = targets[0];
                let second = targets.get(1).copied().unwrap_or(first);
                for t in [first, second] {
                    self.special_cc_shot(owner, t, Fp::ONE, dtype);
                    if self.roll(p.value("attack@prob")) {
                        self.literal_cc_status(owner, t, "stun", p.value("attack@stun"));
                    }
                }
            }
            Kind::AmmoShot => {
                let t = targets[0];
                self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Physical);
                self.literal_cc_shift(owner, t, p.value("force"), false);
                if !self.world.alive[t as usize] || self.world.hp[t as usize] <= Fp::ZERO {
                    *self
                        .special_cc_runtime
                        .reload_bonus
                        .entry(owner)
                        .or_default() += p.count("cnt");
                }
                done = true;
            }
            Kind::SleepThenAttack => {
                for t in targets.into_iter().take(p.count("max_target")) {
                    self.special_cc_shot(owner, t, Fp::ONE, dtype);
                }
            }
            Kind::LevitateExtra => {
                targets.truncate(2);
                let one = targets.len() == 1;
                for t in targets {
                    self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Magical);
                    if one {
                        self.literal_cc_status(owner, t, "levitate", p.value("levitate"));
                    }
                }
                done = true;
            }
            Kind::LevitateFollow => {
                let t = targets[0];
                self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Physical);
                self.literal_cc_status(owner, t, "levitate", p.value("levitate"));
                self.special_cc_shot(owner, t, p.value("atk_scale"), DamageType::Physical);
                done = true;
            }
            Kind::DecayingCamouflage => {
                for t in targets {
                    self.special_cc_shot(owner, t, Fp::ONE, dtype);
                    self.literal_cc_status(owner, t, "stun", p.value("attack@stun"));
                    if !self.world.alive[t as usize] {
                        st.killed = true;
                    }
                }
            }
            Kind::ChantMode => {
                let t = targets[0];
                // 使魔攻击继承普通法术结算；主目标升级晕眩不扩散。
                for e in self.special_cc_near(self.world.pos[t as usize], Fp::from_data(1.1), false)
                {
                    self.special_cc_shot(owner, e, Fp::ONE, DamageType::Magical);
                    self.literal_cc_status(owner, e, "sluggish", p.value("attack@sluggish"));
                }
                if st.upgraded {
                    self.literal_cc_status(owner, t, "stun", p.value("attack@stun"));
                }
            }
            Kind::Coins => {
                for _ in 0..2 {
                    if let Some(&t) = self.special_cc_targets(owner, false, false).first() {
                        self.special_cc_shot(owner, t, Fp::ONE, dtype);
                        if !self.world.alive[t as usize] {
                            let def = self.skill_state(owner).unwrap().def as usize;
                            let n = self.special_cc_runtime.coins.entry(def).or_default();
                            *n = (*n + 1).min(p.count("sp"));
                        }
                    }
                }
            }
            Kind::SleepCascade => {
                for t in targets.into_iter().take(2) {
                    self.special_cc_shot(owner, t, Fp::ONE, DamageType::Magical);
                    if let Some(_) =
                        self.literal_cc_status(owner, t, "sleep", p.value("attack@sleep"))
                    {
                        st.observed_sleep.insert(t, self.play_time);
                    }
                }
            }
            Kind::StackSplash => {
                let target = targets[0];
                let radius = Fp::ONE
                    + p.value("attack@ability_range_forward_extend")
                        .mul(Fp::from_int(st.stacks as i64));
                for t in self.special_cc_near(self.world.pos[target as usize], radius, false) {
                    self.special_cc_shot(owner, t, Fp::ONE, DamageType::Physical);
                    self.literal_cc_status(
                        owner,
                        t,
                        "stun",
                        p.value(if t == target {
                            "attack@stun_main"
                        } else {
                            "attack@stun"
                        }),
                    );
                }
                st.stacks = (st.stacks + 1).min(p.count("attack@max_stack_cnt"));
            }
            Kind::Anchor => self.special_cc_shot(owner, targets[0], Fp::ONE, dtype),
            _ => {}
        }
        self.gain_sp(owner, 2);
        self.special_cc_runtime.states.insert(owner, st);
        if done {
            self.special_cc_complete(owner, "instant_complete");
        }
        true
    }
    pub(super) fn crowd_special_hunter_rounds(&self,owner:Uid)->Option<u32>{self.special_cc_runtime.ammo.get(&owner).map(|m|m.0 as u32)}
    fn crowd_special_hunter_attack(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.special_cc_plan(owner) else {
            return false;
        };
        let capacity = plan.count("hunter_capacity");
        if capacity == 0 {
            return false;
        }
        let mut ammo = self
            .special_cc_runtime
            .ammo
            .remove(&owner)
            .unwrap_or((capacity, self.play_time));
        let targets = self.special_cc_targets(owner, false, false);
        // [STUB HunterTrait] Selected trait supplies attack scale and magazine
        // capacity (4/6/8). Assumption: unspecified reload cadence uses
        // the ordinary attack interval. A kill bonus joins the next reload.
        let period = self.world.attack[owner as usize]
            .as_ref()
            .unwrap()
            .timer
            .period;
        if ammo.0 == 0 || targets.is_empty() {
            if self.play_time - ammo.1 >= period && ammo.0 < capacity {
                let bonus = self
                    .special_cc_runtime
                    .reload_bonus
                    .remove(&owner)
                    .unwrap_or(0);
                let extra=if ammo.0==0{plan.count("hunter_empty_extra")}else{0};
                ammo.0 = (ammo.0 + 1 + bonus + extra).min(capacity);
                ammo.1 = self.play_time;
            }
            self.special_cc_runtime.ammo.insert(owner, ammo);
            self.op_cooldown_tick(owner);
            return true;
        }
        if !self.normal_attack_ready(owner, false, false) {
            self.special_cc_runtime.ammo.insert(owner, ammo);
            self.op_cooldown_tick(owner);
            return true;
        }
        ammo.0 -= 1;
        ammo.1 = self.play_time;
        self.special_cc_runtime.ammo.insert(owner, ammo);
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        // [STUB OnAbilitySpell] A real shot uses the ordinary spell/talent/SP path.
        self.active_attack_deliver(owner,targets[0],1,plan.value("hunter_scale"),DamageType::Physical,true);
        true
    }
    pub(crate) fn finish_crowd_special(&mut self, owner: Uid, why: &str) {
        let Some(mut st) = self.special_cc_runtime.states.remove(&owner) else {
            return;
        };
        let p = st.plan.clone();
        let alive = self.world.alive[owner as usize];
        if p.kind == Kind::ChargeEndBlast && alive && matches!(why, "time_up" | "discard") {
            if let Some(id) = st.dynamic.take() {
                self.special_cc_remove([id]);
            }
            let ratio = (self.play_time - st.start)
                .div(p.duration)
                .clamp(Fp::ZERO, Fp::ONE);
            st.dynamic = self.special_cc_attr(
                owner,
                "crowd_special_charge",
                vec![(
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    p.value("atk").mul(ratio),
                )],
            );
            for t in self.special_cc_targets(owner, true, false) {
                self.special_cc_shot(owner, t, p.value("attack@atk_scale"), DamageType::Physical);
                self.literal_cc_status(owner, t, "stun", p.value("attack@stun"));
            }
        }
        if p.kind == Kind::Coins && alive && why == "discard" {
            let def = self.skill_state(owner).unwrap().def as usize;
            let count = self.special_cc_runtime.coins.remove(&def).unwrap_or(0);
            for _ in 0..count {
                let targets = self.special_cc_targets(owner, false, false);
                if targets.is_empty() {
                    break;
                }
                let target = targets[self.roll_index(targets.len())];
                self.special_cc_shot(owner, target, p.value("atk_scale"), DamageType::Physical);
                self.literal_cc_shift(owner, target, p.value("force"), false);
            }
        }
        if p.kind == Kind::DecayingCamouflage
            && alive
            && st.killed
            && matches!(why, "time_up" | "discard")
        {
            let mut spec =
                BuffSpec::simple("crowd_special_camouflage", SourceKind::Skill, None, vec![]);
            // [STUB Camouflage] Undeployed-to-block target immunity is maintained
            // below; blocking removes the projected invisibility immediately.
            spec.abnormal = crate::buff::ABN_INVISIBLE;
            spec.native_abnormal_flags = Ok(1i64 << 17);
            let id = self.buffs.register(spec);
            if let Some(id) = self.add_buff(id, owner, Some(owner)) {
                self.special_cc_runtime.camouflage.insert(owner, id);
                self.special_cc_runtime.camouflage_enabled.insert(owner);
            }
        }
        if let Some((pos, tile)) = st.origin {
            for e in self.live_hostiles() {
                if self.world.blocked_by[e as usize] == Some(owner) {
                    self.release_block(e);
                }
            }
            self.world.pos[owner as usize] = pos;
            if let Some(op) = self.world.op[owner as usize].as_mut() {
                op.tile = tile;
            }
            self.rebuild_range(owner);
        }
        self.special_cc_remove(st.held);
        if let Some(id) = st.dynamic {
            self.special_cc_remove([id]);
        }
        self.special_cc_remove(st.rescue.into_values());
    }
    pub(crate) fn special_cc_damage_scale(
        &self,
        _src: Option<Uid>,
        dst: Uid,
        _dtype: DamageType,
    ) -> Fp {
        let mut scale = Fp::ONE;
        for (&owner, st) in &self.special_cc_runtime.states {
            if !self.world.alive[owner as usize] {
                continue;
            }
            if owner == dst && st.plan.kind == Kind::ChargeEndBlast {
                scale = scale.mul(Fp::ONE - st.plan.value("damage_resistance"));
            }
            if st.plan.kind == Kind::Flag
                && st.center.is_some_and(|c| {
                    let p = self.world.pos[dst as usize];
                    (p.0 - c.0).mul(p.0 - c.0) + (p.1 - c.1).mul(p.1 - c.1) <= Fp::from_data(2.25)
                })
                && self.world.side[dst as usize] != self.world.side[owner as usize]
            {
                scale = scale.mul(Fp::ONE + st.plan.value("debuff.damage_scale"));
            }
        }
        scale
    }
    pub(crate) fn special_cc_after_damage(&mut self, src: Option<Uid>, dst: Uid) {
        if self.world.hp[dst as usize] > Fp::ZERO {
            return;
        }
        let owners: Vec<_> = self.special_cc_runtime.states.keys().copied().collect();
        for owner in owners {
            let Some(mut state) = self.special_cc_runtime.states.remove(&owner) else {
                continue;
            };
            if src == Some(owner) {
                if state.plan.kind == Kind::DecayingCamouflage {
                    state.killed = true;
                }
                if state.plan.kind == Kind::Coins {
                    let def = self.skill_state(owner).unwrap().def as usize;
                    let n = self.special_cc_runtime.coins.entry(def).or_default();
                    *n = (*n + 1).min(state.plan.count("sp"));
                }
            }
            if state.plan.kind == Kind::SleepCascade
                && self.world.abnormal[dst as usize] & crate::buff::ABN_SLEEP != 0
            {
                let start = state.observed_sleep.remove(&dst).unwrap_or(self.play_time);
                self.special_cc_sleep_burst(owner, dst, start, &state.plan);
            }
            self.special_cc_runtime.states.insert(owner, state);
        }
    }
    pub(crate) fn special_cc_lethal(&mut self, dst: Uid, next_hp: Fp) -> Option<Fp> {
        if next_hp > Fp::ZERO || self.world.op[dst as usize].is_none() {
            return None;
        }
        let source = self
            .special_cc_runtime
            .states
            .iter()
            .find(|(&owner, s)| {
                owner != dst
                    && s.plan.kind == Kind::SleepCascade
                    && self.world.side[owner as usize] == self.world.side[dst as usize]
                    && self.special_cc_contains(owner, dst)
            })
            .map(|(&owner, _)| owner)?;
        let Some(mut st) = self.special_cc_runtime.states.remove(&source) else {
            return None;
        };
        let remaining = (st.plan.duration - (self.play_time - st.start)).max(self.dt);
        let buff = self.literal_cc_status(source, dst, "sleep", remaining);
        if let Some(buff) = buff {
            st.rescue.insert(dst, buff);
        }
        self.special_cc_runtime.states.insert(source, st);
        buff.map(|_| Fp::ONE)
    }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn literal_special_coins(&self,o:Uid)->Option<u32>{let p=self.special_cc_plan(o)?;if p.kind!=Kind::Coins{return None;}let def=self.skill_state(o)?.def as usize;Some(self.special_cc_runtime.coins.get(&def).copied().unwrap_or(0) as u32)}
 pub(crate) fn literal_special_add_coins(&mut self,o:Uid,n:u32)->bool{let Some(p)=self.special_cc_plan(o).filter(|p|p.kind==Kind::Coins)else{return false;};let Some(sk)=self.skill_state(o)else{return false;};let cap=self.equipment_mode_coin_capacity(o,p.count("sp") as u32) as usize;let value=self.special_cc_runtime.coins.entry(sk.def as usize).or_default();*value=(*value+n as usize).min(cap);true}
}
