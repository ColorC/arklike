//! [STUB PassiveBuffAbility] Literal T39b consumers on ordinary packets/ticks.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::{Cell, DamageType},
    event::Sink,
    evidence::{EffectBinding, EffectCondition, AttributeBinding, AttributeOperation},
    fp::Fp,
    talent_small_b::{Kind as K, Plan},
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime {
    held: BTreeMap<(Uid, usize), u32>,
    states: BTreeMap<Uid, State>,
    marks: BTreeMap<(Uid, Uid, KKey), Fp>,
    magic_bonus: BTreeMap<(Uid, Uid), (Fp, Fp)>,
    guard: bool,
    jumping: bool,
    aura: BTreeMap<(Uid, Uid), u32>,
    dying: BTreeMap<Uid, (Uid, Fp, Fp)>,
    rally: BTreeSet<usize>,
    discounts: BTreeMap<usize, i64>,
    token_held: BTreeMap<(Uid, Uid, Uid), u32>,
    departed: BTreeSet<Uid>,
    sync_hp: BTreeMap<usize, Fp>,
    token_cards: Vec<(Uid, Fp)>,
    icon_used: bool,
    fever: Option<(Fp, Fp, BTreeSet<String>)>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum KKey {
    Amp,
    Magic,
    First,
}
#[derive(Default)]
struct State {
    next: Fp,
    hits: u32,
    pen: u32,
    last: Option<Fp>,
    charge: bool,
    seen: BTreeSet<Uid>,
    kills: BTreeSet<String>,
    layers: u32,
    layer_next: Fp,
    first_kill: bool,
    once: bool,
    revives: u32,
    immortal: Option<Fp>,
    barrier: Fp,
    idle_since: Fp,
    stacks: u32,
    skill_kill: bool,
    in_skill: bool,
    hits_this_spell: u32,
    spell_targets: BTreeSet<Uid>,
    splash_targets: usize,
    merchant_next: Fp,
    pending_coin: bool,
    substitute_until: Option<Fp>,
    reset_count: u32,
}
impl<S: Sink> Battle<S> {
    fn small_b_plans(&self, o: Uid) -> crate::plan_table::View<Plan> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(crate::plan_table::View::empty, |c| self.ops[c.template as usize].small_b_talents.view())
    }
    /// Borrowed view for read-only callers (perf only, same plans and order).
    fn small_b_plans_ref(&self, o: Uid) -> &[Plan] {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or(&[][..], |c| &self.ops[c.template as usize].small_b_talents[..])
    }
    fn small_b_age(&self, o: Uid) -> Fp {
        self.world.op[o as usize]
            .as_ref()
            .map_or(Fp::ZERO, |c| self.play_time - c.deployed_at)
    }
    fn small_b_ratio(&self, o: Uid) -> Fp {
        self.world.hp[o as usize].div(self.world.stats[o as usize].max_hp.max(Fp::ONE))
    }
    fn small_b_near(&self, o: Uid, t: Uid) -> bool {
        let a = World::cell_of(self.world.pos[o as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        (a.row - b.row).abs() + (a.col - b.col).abs() <= 1
    }
    fn small_b_count(&self, o: Uid, range: bool) -> usize {
        self.live_hostiles().iter()
            .filter(|&&e| {
                self.world.alive[e as usize]
                    && if range {
                        self.multi_target_in_range(o, e)
                    } else {
                        self.small_b_near(o, e)
                    }
            })
            .count()
    }
    fn small_b_offset(&self, o: Uid, t: Uid, forward: i64) -> bool {
        let a = World::cell_of(self.world.pos[o as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        let d = self.world.op[o as usize].as_ref().unwrap().range_dir;
        let (r, c) = super::deploy::rotate(0, forward as i32, d);
        b.row == a.row + r && b.col == a.col + c
    }
    fn small_b_buff(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        abn: u32,
    ) -> Option<u32> {
        self.small_b_buff_bound(o, t, key, life, mods, abn, None)
    }
    fn small_b_buff_bound(&mut self, o: Uid, t: Uid, key: &str, life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>, abn: u32, binding: Option<EffectBinding>) -> Option<u32> {
        let mut s = BuffSpec::simple(key, SourceKind::Talent, life, mods);
        s.evidence = binding;
        s.override_type = buff::OverrideType::Extend;
        s.abnormal = abn;
        // [STUB TalentStatus] Authored tremble, stun, frozen, cold and dying clauses.
        // FROZEN is native16; LEVITATE is never inferred from that old shared projection.
        s.native_abnormal_flags = match abn {
            0 => Ok(0), buff::ABN_DISARMED_COMBAT => Ok(1i64 << 31),
            buff::ABN_STUNNED => Ok(1), buff::ABN_FROZEN => Ok(1i64 << 16),
            buff::ABN_COLD => Ok(1i64 << 23),
            f if f == buff::ABN_BLOCK_FREE | buff::ABN_FORCE_DISARMED => Ok((1i64 << 3) | (1i64 << 18)),
            _ => Err(format!("talent status {key}: unauthored native abnormal input {abn:#x}")),
        };
        let s = self.buffs.register(s);
        self.add_buff(s, t, Some(o))
    }
    fn small_b_hold(&mut self, o: Uid, i: usize, mods: Vec<(Attr, FormulaItem, Fp)>) {
        self.small_b_hold_bound(o, i, mods, None);
    }
    fn small_b_hold_bound(&mut self, o: Uid, i: usize, mods: Vec<(Attr, FormulaItem, Fp)>, binding: Option<EffectBinding>) {
        if let Some(&b) = self.small_b_runtime.held.get(&(o, i)) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "small_b_condition_changed");
            self.small_b_runtime.held.remove(&(o, i));
        }
        if !mods.is_empty() {
            if let Some(b) = self.small_b_buff_bound(o, o, &format!("small_b:{o}:{i}"), None, mods, 0, binding) {
                self.small_b_runtime.held.insert((o, i), b);
            }
        }
    }
    /// Conditions are reevaluated each normal update, including HP and blockers.
    pub fn tick_small_b_talents(&mut self) {
        self.small_b_final_tick();
        self.small_b_extra_tick();
        self.small_b_runtime
            .magic_bonus
            .retain(|(_, t), (end, _)| self.world.alive[*t as usize] && *end > self.play_time);
        let dead: Vec<_> = self
            .small_b_runtime
            .held
            .keys()
            .copied()
            .filter(|(o, _)| !self.world.alive[*o as usize])
            .collect();
        for k in dead {
            let b = self.small_b_runtime.held.remove(&k).unwrap();
            self.remove_buff(b, "small_b_source_left");
        }
        self.small_b_runtime
            .states
            .retain(|o, _| self.world.alive[*o as usize]);
        self.small_b_runtime.marks.retain(|(o, t, _), end| {
            self.world.alive[*o as usize] && self.world.alive[*t as usize] && *end > self.play_time
        });
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            for (i, p) in self.small_b_plans(o).into_iter().enumerate() {
                let mut mods = vec![];
                let mut binding = None;
                let mul = FormulaItem::Multiplier;
                let add = FormulaItem::Addition;
                match p.kind {
                    // [STUB Overheal/ToggleablePassiveBuffAbility] The
                    // selected full text adds DEF only while this owner's
                    // overflow barrier still has capacity; the same consumer
                    // removes the multiplier after damage exhausts it.
                    K::Overheal if self.small_b_barrier(o)>Fp::ZERO => {
                        if let Some(&def)=p.bb.get("def"){mods.push((Attr::Def,mul,def));}
                    }
                    // [STUB BlockRanged] The full selected talent text also grants DEF.
                    K::BlockRanged => {if let Some(&v)=p.bb.get("def"){mods.push((Attr::Def,mul,v));}}
                    K::BlockStats => {
                        let n = self.world.blocker[o as usize]
                            .as_ref()
                            .map_or(0, |b| b.used);
                        mods.extend([
                            (
                                Attr::Atk,
                                mul,
                                p.v("atk") + p.v("atk_add").mul(Fp::from_int(n as i64)),
                            ),
                            (
                                Attr::Def,
                                mul,
                                p.v("def") + p.v("def_add").mul(Fp::from_int(n as i64)),
                            ),
                        ]);
                    }
                    K::BehindHeal => mods.push((Attr::Def, mul, p.v("def"))),
                    K::MagicHitSp => {
                        mods.push((Attr::MagicResistance, add, p.v("magic_resistance")))
                    }
                    K::PeakAttack => {
                        mods.push((Attr::MaxHp, mul, p.v("max_hp")));
                        if self.small_b_ratio(o) > Fp::from_data(0.5) {
                            mods.push((Attr::Atk, mul, p.v("atk")));
                        }
                    }
                    K::GroundAttack => {
                        let n = self
                            .level
                            .tiles
                            .iter()
                            .enumerate()
                            .filter(|(j, t)| {
                                t.height_type == 0 && {
                                    let cell = Cell {
                                        row: *j as i32 / self.level.width,
                                        col: *j as i32 % self.level.width,
                                    };
                                    let bit = (cell.row * self.level.width + cell.col) as usize;
                                    self.world.op[o as usize]
                                        .as_ref()
                                        .unwrap()
                                        .range_bits
                                        .get(bit / 64)
                                        .is_some_and(|b| b & (1u64 << (bit % 64)) != 0)
                                }
                            })
                            .count();
                        binding = self.talent_effect_binding(o, &p.candidate, "CheckTileTypeCntInAttackRange").map(|mut b| {
                            b.condition = Some(EffectCondition::compare("ground_tiles_in_attack_range", Fp::from_int(n as i64), "ge", "cnt", n as i64 >= p.v("cnt").floor_int()));
                            b.attributes.push(AttributeBinding { attribute: Attr::Atk, formula: mul,
                                keys: vec!["atk".into(), "kjera_t_1[high].atk".into()], operation: AttributeOperation::Replace });
                            b
                        });
                        mods.push((
                            Attr::Atk,
                            mul,
                            p.v(if n as i64 >= p.v("cnt").floor_int() {
                                "kjera_t_1[high].atk"
                            } else {
                                "atk"
                            }),
                        ));
                    }
                    K::HeightSpeed => {
                        let a = World::cell_of(self.world.pos[o as usize]);
                        let n = [(0, 1), (0, -1), (1, 0), (-1, 0)]
                            .iter()
                            .filter(|&&(r, c)| {
                                self.level
                                    .tile(Cell {
                                        row: a.row + r,
                                        col: a.col + c,
                                    })
                                    .is_some_and(|t| t.height_type == 1)
                            })
                            .count();
                        binding = self.talent_effect_binding(o, &p.candidate, "CheckHeightTypeInRange").map(|mut b| {
                            b.condition = Some(EffectCondition::compare("adjacent_highland_tiles", Fp::from_int(n as i64), "ge", "cnt", n as i64 >= p.v("cnt").floor_int()));
                            b.attributes.push(AttributeBinding { attribute: Attr::AttackSpeed, formula: add,
                                keys: vec!["attack_speed".into(), "attack_speed_add".into()], operation: AttributeOperation::Add });
                            b
                        });
                        mods.push((
                            Attr::AttackSpeed,
                            add,
                            p.v("attack_speed")
                                + if n as i64 >= p.v("cnt").floor_int() {
                                    p.v("attack_speed_add")
                                } else {
                                    Fp::ZERO
                                },
                        ));
                    }
                    K::Isolated if self.small_b_count(o, false) == 0 => {
                        mods.push((Attr::Atk, mul, p.v("atk")))
                    }
                    K::SingleEnemy
                        if self.small_b_count(o, false) as i64 == p.v("cnt").floor_int() =>
                    {
                        mods.push((Attr::Atk, mul, p.v("atk")))
                    }
                    K::CrowdSpeed
                        if self.small_b_count(o, true) as i64 >= p.v("cnt").floor_int() =>
                    {
                        mods.push((Attr::AttackSpeed, add, p.v("attack_speed")))
                    }
                    K::DamageCount
                        if self
                            .small_b_runtime
                            .states
                            .get(&o)
                            .is_some_and(|s| s.hits as i64 >= p.v("count").floor_int()) =>
                    {
                        mods.push((Attr::Atk, mul, p.v("atk")))
                    }
                    K::Overcharge
                        if self.skill_state(o).is_some_and(|s| {
                            self.ops[s.def as usize].skill.as_ref().is_some_and(|d| {
                                s.sp + d.sp_cost.mul(Fp::from_int(s.charges as i64)) > d.sp_cost
                            })
                        }) =>
                    {
                        mods.push((Attr::SpRecoveryPerSec, add, p.v("sp_recovery_per_sec")))
                    }
                    K::HpDrain => {
                        let next = self.small_b_runtime.states.entry(o).or_default().next;
                        if self.play_time >= next {
                            self.small_b_runtime.states.get_mut(&o).unwrap().next =
                                self.play_time + p.v("interval");
                            let max=self.world.stats[o as usize].max_hp;
                            // [STUB HpRatioToggleChecker] The upgraded full
                            // sentence supplies the minimum remaining health.
                            // min_hp_ratio is its stop-check blackboard key.
                            let stop=p.bb.get("min_hp_ratio").copied();
                            if stop.is_none_or(|r|self.world.hp[o as usize]>max.mul(r)){
                                let floor=p.bb.get("$drain_floor").map_or(Fp::ONE,|r|max.mul(*r));
                                self.world.hp[o as usize]=(self.world.hp[o as usize]-max.mul(p.v("hp_ratio"))).max(floor);
                            }
                        }
                        let hp = self.small_b_ratio(o);
                        let v = if hp > p.v("phenxi_t_1[peak_2].peak_performance.hp_ratio") {
                            p.v("phenxi_t_1[peak_2].peak_performance.atk")
                        } else if hp > p.v("phenxi_t_1[peak_1].peak_performance.hp_ratio") {
                            p.v("phenxi_t_1[peak_1].peak_performance.atk")
                        } else {
                            Fp::ZERO
                        };
                        mods.push((Attr::Atk, mul, v));
                    }
                    _ => {}
                }
                match p.kind {
                    K::BeforeKill
                        if !self
                            .small_b_runtime
                            .states
                            .get(&o)
                            .is_some_and(|s| s.first_kill) =>
                    {
                        mods.push((Attr::AttackSpeed, add, p.v("attack_speed")))
                    }
                    K::SpendAttack => mods.push((
                        Attr::Atk,
                        mul,
                        p.v("atk").mul(Fp::from_int(
                            self.small_b_runtime.states.get(&o).map_or(0, |s| s.stacks) as i64,
                        )),
                    )),
                    _ => {}
                }
                self.small_b_hold_bound(o, i, mods, binding);
            }
        }
    }
    pub fn small_b_heal_scale(&self, src: Option<Uid>, t: Uid) -> Fp {
        let mut scale = Fp::ONE;
        for p in self.small_b_plans_ref(t) {
            if p.kind == K::HealReceived {
                scale = scale.mul(p.v("heal_scale"));
            }
        }
        if let Some(o) = src {
            for p in self.small_b_plans_ref(o) {
                match p.kind {
                    K::BehindHeal
                        if self.small_b_offset(o, t, -1)
                            && self.world.op[t as usize]
                                .as_ref()
                                .is_some_and(|x| !self.ops[x.template as usize].melee) =>
                    {
                        scale = scale.mul(p.v("heal_scale"))
                    }
                    K::AbnormalHeal
                        if self.world.abnormal[t as usize]
                            & (buff::ABN_STUNNED
                                | buff::ABN_FROZEN
                                | buff::ABN_COLD
                                | buff::ABN_SLEEP
                                | buff::ABN_LEVITATE
                                | buff::ABN_PALSY
                                | buff::ABN_UNMOVABLE_ANY
                                | buff::ABN_FEARED)
                            != 0 =>
                    {
                        scale = scale.mul(p.v("heal_scale_up"))
                    }
                    _ => {}
                }
            }
        }
        scale
    }
    pub fn small_b_healed(&mut self, src: Option<Uid>, t: Uid) {
        if self.small_b_runtime.guard {
            return;
        }
        self.small_b_extra_healed(src, t);
        let Some(o) = src else {
            return;
        };
        for p in self.small_b_plans(o) {
            match p.kind {
                K::HealSp => {
                    self.node_modify_sp(t, p.v("sp"), false);
                }
                K::HealResistance => {
                    let high = self.small_b_ratio(t) > p.v("hp_ratio");
                    self.small_b_buff(
                        o,
                        t,
                        "small_b_heal_resistance",
                        Some(p.v(if high {
                            "lumen_t_1[special].status_resistance[limit]"
                        } else {
                            "status_resistance[limit]"
                        })),
                        vec![(
                            Attr::OneMinusStatusResistance,
                            FormulaItem::Multiplier,
                            p.v("one_minus_status_resistance"),
                        )],
                        0,
                    );
                }
                _ => {}
            }
        }
    }
    pub fn small_b_can_sleep(&self, o: Uid) -> bool {
        self.small_b_plans_ref(o)
            .iter()
            .any(|p| matches!(p.kind, K::SleepPen | K::SleepAttack))
    }
    pub fn small_b_pen(&mut self, o: Uid, t: Uid, dt: DamageType, normal: bool) -> (Fp, Fp) {
        let mut ratio = Fp::ZERO;
        let mut fixed = Fp::ZERO;
        for p in self.small_b_plans(o) {
            match p.kind {
                K::MagicPen if dt == DamageType::Magical => {
                    fixed += p.v("magic_resist_penetrate_fixed")
                }
                K::SleepPen
                    if dt == DamageType::Physical
                        && self.world.abnormal[t as usize] & buff::ABN_SLEEP != 0 =>
                {
                    ratio += p.v("def_penetrate")
                }
                K::HeavyPen
                    if dt == DamageType::Physical
                        && self.world.enemy[t as usize].is_some_and(|e| {
                            self.level.enemies[e.template as usize].mass_level
                                >= p.v("value").floor_int()
                        }) =>
                {
                    ratio += p.v("def_penetrate")
                }
                K::AirPen if dt == DamageType::Physical => {
                    if self.world.motion[t as usize].mode == 1
                        || self.world.enemy[t as usize].is_some_and(|e| e.flying)
                        || self.world.abnormal[t as usize] & buff::ABN_LEVITATE != 0
                        || self.roll(p.v("prob"))
                    {
                        ratio += p.v("def_penetrate");
                    }
                }
                K::KillPen
                    if dt == DamageType::Physical
                        && self.small_b_runtime.states.get(&o).is_some_and(|s| {
                            s.kills.contains(&self.world.unit_meta[t as usize].id)
                        }) =>
                {
                    ratio += p.v("def_penetrate")
                }
                K::PenRamp if normal && dt == DamageType::Physical => {
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    if st
                        .last
                        .is_some_and(|at| self.play_time - at >= p.v("duration"))
                    {
                        st.pen = 0;
                    }
                    ratio += p.v("def_penetrate").mul(Fp::from_int(st.pen as i64));
                }
                _ => {}
            }
        }
        let owner = self.world.unit_meta[o as usize].token_host.unwrap_or(o);
        for p in self.small_b_plans_ref(owner) {
            if p.kind == K::WolfPen
                && dt == DamageType::Physical
                && self.world.blocked_by[t as usize]
                    .is_some_and(|b| self.world.unit_meta[b as usize].token_host == Some(owner))
            {
                fixed += p.v("def_penetrate_fixed");
            }
        }
        (ratio, fixed)
    }
    /// [STUB PassiveBuffAbility] Roll once per attack and capture its scale
    /// in the existing hit/projectile record, rather than rerolling each victim.
    pub fn small_b_spell_scale(&mut self, o: Uid, t: Uid, heal: bool) -> Fp {
        if heal {
            return Fp::ONE;
        }
        let mut scale = Fp::ONE;
        self.small_b_band_attack(o);
        self.small_b_runtime.states.entry(o).or_default().idle_since = self.play_time;
        self.small_b_runtime
            .states
            .entry(o)
            .or_default()
            .hits_this_spell = 0;
        self.small_b_runtime
            .states
            .entry(o)
            .or_default()
            .spell_targets
            .clear();
        for p in self.small_b_plans(o) {
            match p.kind {
                K::MineCritical => {
                    let mine = self.buffs.by_owner[t as usize].iter().any(|&b| {
                        !self.buffs.insts[b as usize].finished
                            && self.buffs.spec_of(b).key.contains("ela")
                    });
                    if mine || self.roll(p.v("prob")) {
                        scale = scale.mul(p.v("atk_scale"));
                    }
                }
                K::Critical => {
                    if self.roll(p.v("prob")) {
                        scale = scale.mul(p.v("atk_scale"));
                    }
                }
                K::FrontCritical => {
                    if self.roll(p.v(if self.small_b_offset(o, t, 1) {
                        "prob2"
                    } else {
                        "prob"
                    })) {
                        scale = scale.mul(p.v("atk_scale"));
                    }
                }
                K::EvadeCharge => {
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    if st.charge {
                        st.charge = false;
                        scale = scale.mul(Fp::ONE + p.v("charge_on_evade.atk"));
                    }
                }
                K::PenRamp => {
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    if st
                        .last
                        .is_none_or(|at| self.play_time - at >= p.v("duration"))
                    {
                        st.pen = 0;
                    }
                    st.pen = (st.pen + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                    st.last = Some(self.play_time);
                }
                _ => {}
            }
        }
        scale
    }
    pub fn small_b_atk(&mut self, o: Uid, _t: Uid, atk: Fp, _normal: bool) -> Fp {
        let mut scale = Fp::ONE;
        for p in self.small_b_plans_ref(o) {
            if p.kind == K::CrowdAttack {
                scale = scale.mul(p.v(
                    if self.small_b_count(o, false) as i64 >= p.v("cnt").floor_int() {
                        "atk_scale_up"
                    } else {
                        "atk_scale_base"
                    },
                ));
            }
        }
        for p in self.small_b_plans_ref(o) {
            match p.kind {
                K::RangedAttack
                    if self.world.enemy[_t as usize].is_some_and(|e| e.apply_way != 0) =>
                {
                    scale = scale.mul(p.v("atk_scale"))
                }
                K::SleepAttack if self.world.abnormal[_t as usize] & buff::ABN_SLEEP != 0 => {
                    scale = scale.mul(p.v("atk_scale"))
                }
                _ => {}
            }
        }
        atk.mul(scale)
    }
    /// [STUB BlockDamage/EnsureDmgOrHeal] Whole-packet blockers, minimum
    /// damage, damage reductions. Unspecified neighbourhood means four tiles.
    pub fn small_b_value(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dt: DamageType,
        normal: bool,
        mut value: Fp,
    ) -> Fp {
        if let Some(o) = src {
            for p in self.small_b_plans(o) {
                match p.kind {
                    K::Minimum if normal => {
                        let scale = if p.bb.contains_key("atk_scale_2")
                            && (self.small_b_offset(o, t, 1) || self.small_b_offset(o, t, 2))
                        {
                            p.v("atk_scale_2")
                        } else {
                            p.v("atk_scale")
                        };
                        value = value.max(self.world.stats[o as usize].atk.mul(scale));
                    }
                    K::TargetAmp => {
                        if normal && self.roll(p.v("prob")) {
                            self.small_b_runtime
                                .marks
                                .insert((o, t, KKey::Amp), self.play_time + p.v("up_duration"));
                        }
                        if self
                            .small_b_runtime
                            .marks
                            .get(&(o, t, KKey::Amp))
                            .is_some_and(|e| *e > self.play_time)
                        {
                            value = value.mul(p.v("damage_scale"));
                        }
                    }
                    K::HpDamage => {
                        let f = (p.v("min_hp_ratio") - self.small_b_ratio(t))
                            .div(p.v("min_hp_ratio") - p.v("max_hp_ratio"))
                            .clamp(Fp::ZERO, Fp::ONE);
                        value = value.mul(
                            Fp::ONE
                                + p.v("min_add_on_scale")
                                + (p.v("max_add_on_scale") - p.v("min_add_on_scale")).mul(f),
                        );
                    }
                    _ => {}
                }
            }
        }
        for p in self.small_b_plans(t) {
            match p.kind {
                K::BlockAll if self.roll(p.v("prob")) => {
                    // [STUB BlockDamage/OnSuccess] This authored temporary
                    // attack bonus refreshes after each successful resistance.
                    if let (Some(&atk),Some(&duration))=(p.bb.get("atk"),p.bb.get("duration")) {
                        self.small_b_buff(t,t,"module_resist_attack",Some(duration),vec![(Attr::Atk,FormulaItem::Multiplier,atk)],0);
                    }
                    return Fp::ZERO;
                },
                K::BlockRanged
                    if normal
                        && dt == DamageType::Physical
                        && src.is_some_and(|s| {
                            self.world.enemy[s as usize].is_some_and(|e| e.apply_way != 0)
                                && self.world.blocked_by[s as usize] != Some(t)
                        })
                        && self.roll(p.v("prob")) =>
                {
                    return Fp::ZERO
                }
                K::DecayEvade if matches!(dt, DamageType::Physical | DamageType::Magical) => {
                    let n = self
                        .small_b_age(t)
                        .floor_int()
                        .min(p.v("trig_cnt").floor_int());
                    if self.roll(p.v("init_prob") - p.v("dec_prob").mul(Fp::from_int(n))) {
                        return Fp::ZERO;
                    }
                }
                K::EvadeCharge
                    if dt == DamageType::Physical
                        && normal
                        && src.is_some_and(|s| self.world.enemy[s as usize].is_some_and(|e|e.apply_way==1)) =>
                {
                    if self.roll(p.v("tiger_t_1[evade].prob")) {
                        self.small_b_runtime.states.entry(t).or_default().charge = true;
                        return Fp::ZERO;
                    }
                }
                K::TimedProtect if dt == DamageType::Physical => {
                    value = value.mul(
                        Fp::ONE
                            - p.v("damage_resistance")
                            - if self.small_b_age(t) >= p.v("interval") {
                                p.v("damage_resistance_addtion")
                            } else {
                                Fp::ZERO
                            },
                    )
                }
                K::CrowdAttack if self.small_b_count(t, false) as i64 >= p.v("cnt").floor_int() => {
                    value = value.mul(Fp::ONE - p.v("damage_resistance"))
                }
                _ => {}
            }
        }
        let value = self.small_b_final_value(src, t, dt, value);
        self.small_b_extra_value(src, t, dt, normal, value)
    }
    // [STUB AtkAdditionUpBeforeCalcDamage] The blackboard flat addition
    // belongs before magical resistance, including packets from other allies.
    pub fn small_b_magic_add(&self, t: Uid, dt: DamageType) -> Fp {
        if dt != DamageType::Magical {
            return Fp::ZERO;
        }
        self.small_b_runtime
            .magic_bonus
            .iter()
            .filter(|((_, target), (end, _))| {
                *target == t && *end > self.play_time && self.world.alive[t as usize]
            })
            .map(|(_, (_, value))| *value)
            .max()
            .unwrap_or(Fp::ZERO)
    }
    pub fn small_b_hit(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dt: DamageType,
        normal: bool,
        damage: Fp,
        killed: bool,
    ) {
        if damage <= Fp::ZERO || self.small_b_runtime.guard {
            return;
        }
        self.small_b_final_hit(src, t, normal, killed);
        self.small_b_extra_hit(src, t, dt, normal, damage, killed);
        for p in self.small_b_plans(t) {
            match p.kind {
                K::MagicHitSp
                    if normal
                        && dt == DamageType::Magical
                        && src.is_some_and(|s| {
                            self.world.side[s as usize] != self.world.side[t as usize]
                        }) =>
                {
                    self.node_modify_sp(t, p.v("sp"), false);
                }
                K::HurtAttack => {
                    self.small_b_buff(
                        t,
                        t,
                        "small_b_hurt_attack",
                        Some(p.v("add_atk_duration")),
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                        0,
                    );
                }
                _ => {}
            }
        }
        let Some(o) = src else {
            return;
        };
        for p in self.small_b_plans(o) {
            match p.kind {
                K::DamageCount if dt == DamageType::Physical => {
                    self.small_b_runtime.states.entry(o).or_default().hits += 1
                }

                K::FirstFear => {
                    if self
                        .small_b_runtime
                        .states
                        .entry(o)
                        .or_default()
                        .seen
                        .insert(t)
                        && !killed
                    {
                        self.small_b_buff(
                            o,
                            t,
                            "small_b_first_fear",
                            Some(p.v("not_combat")),
                            vec![],
                            buff::ABN_DISARMED_COMBAT,
                        );
                    }
                }
                K::MagicMark if normal && !killed => {
                    self.small_b_runtime.magic_bonus.insert(
                        (o, t),
                        (self.play_time + p.v("duration"), p.v("atk_addition")),
                    );
                    self.small_b_runtime
                        .marks
                        .insert((o, t, KKey::Magic), self.play_time + p.v("duration"));
                    self.small_b_buff(
                        o,
                        t,
                        "small_b_magic_mark",
                        Some(p.v("duration")),
                        vec![(
                            Attr::MagicResistance,
                            FormulaItem::Addition,
                            p.v("magic_resistance"),
                        )],
                        0,
                    );
                }
                K::HpDamage if normal && !killed => {
                    let mut s = BuffSpec::simple(
                        "small_b_def_stack",
                        SourceKind::Talent,
                        Some(p.v("attack@def_dec_duration")),
                        vec![(Attr::Def, FormulaItem::Multiplier, p.v("attack@def"))],
                    );
                    s.override_type = buff::OverrideType::Stack;
                    s.max_stack = p.v("attack@limited_stack_cnt").floor_int() as i32;
                    s.max_valid_stack = s.max_stack as i32;
                    s.refresh_when_stack_max = true;
                    let s = self.buffs.register(s);
                    self.add_buff(s, t, Some(o));
                }
                K::ExtraRoot
                    if normal
                        && !killed
                        && (self.world.abnormal[t as usize] & buff::ABN_UNMOVABLE_ANY != 0
                            || self.buffs.by_owner[t as usize].iter().any(|&b| {
                                !self.buffs.insts[b as usize].finished
                                    && self.buffs.insts[b as usize].enabled
                                    && self.buffs.spec_of(b).key.contains("sluggish")
                            })) =>
                {
                    self.small_b_runtime.guard = true;
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.small_b_runtime.guard = false;
                }
                _ => {}
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    fn small_b_cost(&mut self, o: Uid, delta: i64) {
        let pre = self.cost;
        self.cost = (self.cost + delta).clamp(0, self.level.options.max_cost.max(pre));
        if pre != self.cost {
            self.emit_cost_change(Some(o), "small_b_talent", pre, self.cost);
        }
    }
    pub fn small_b_deploy(&mut self, o: Uid) {
        self.small_b_final_deploy(o);
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        if let Some(old) = self.small_b_runtime.discounts.remove(&ti) {
            self.ops[ti].card_cost_delta -= old;
        }
        for p in self.small_b_plans(o) {
            match p.kind {
                K::ShieldLayers => {
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    st.layers = p.bb.get("times").map_or(1, |v| v.floor_int() as u32);
                    if let Some(&d) = p.bb.get("interval") {
                        st.layer_next = self.play_time + d;
                    }
                }
                K::WholeBarrier => {
                    self.small_b_runtime.states.entry(o).or_default().barrier =
                        self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio"))
                }
                K::DeployStun => {
                    self.small_b_buff(
                        o,
                        o,
                        "small_b_deploy_stun",
                        Some(p.v("stun")),
                        vec![],
                        buff::ABN_STUNNED,
                    );
                }
                K::IdleBarrier => {
                    self.small_b_runtime.states.entry(o).or_default().idle_since = self.play_time
                }
                K::GuardCost => {
                    for i in 0..self.n_squad {
                        if self.ops[i].profession == "WARRIOR" && self.cards[i].on_field.is_none() {
                            let old = self.small_b_runtime.discounts.entry(i).or_default();
                            let cap = -p.v("value").floor_int() * p.v("max_stack_cnt").floor_int();
                            let next = (*old + p.v("value").floor_int()).max(-cap);
                            self.ops[i].card_cost_delta += next - *old;
                            *old = next;
                        }
                    }
                }
                K::SpendAttack if self.cards.get(ti).is_some_and(|c| c.paid > 0) => {
                    self.small_b_spent(o)
                }
                _ => {}
            }
        }
        if let Some(host) = self.world.unit_meta[o as usize].token_host {
            for p in self.small_b_plans(host) {
                if p.kind == K::WholeBarrier {
                    self.small_b_runtime.states.entry(o).or_default().barrier =
                        self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio"));
                }
            }
        }
    }
    pub fn small_b_spent(&mut self, o: Uid) {
        for p in self.small_b_plans(o) {
            if p.kind == K::SpendAttack {
                let st = self.small_b_runtime.states.entry(o).or_default();
                st.stacks = (st.stacks + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize] && self.multi_target_in_range(o, t) {
                        self.small_b_buff(
                            o,
                            t,
                            "small_b_spend_stun",
                            Some(p.v("stun")),
                            vec![],
                            buff::ABN_STUNNED,
                        );
                    }
                }
            }
        }
    }
    pub fn small_b_start(&mut self, o: Uid) {
        self.small_b_final_start(o);
        let st = self.small_b_runtime.states.entry(o).or_default();
        st.skill_kill = false;
        st.in_skill = true;
    }
    pub fn small_b_finish(&mut self, o: Uid, why: &str) {
        self.small_b_final_finish(o);
        self.small_b_runtime.states.entry(o).or_default().in_skill = false;
        if matches!(why, "owner_dead" | "retreat" | "fake_death") {
            return;
        }
        if self
            .small_b_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.skill_kill)
        {
            for p in self.small_b_plans(o) {
                if p.kind == K::SkillKillSp {
                    self.node_modify_sp(o, p.v("sp"), false);
                }
            }
            self.small_b_runtime.states.entry(o).or_default().skill_kill = false;
        }
    }
    pub fn small_b_target_allowed(&self, o: Uid, t: Uid) -> bool {
        !self.small_b_runtime.dying.contains_key(&t)
            || !self.small_b_plans_ref(o).iter().any(|p| p.kind == K::Dying)
    }
    pub fn small_b_sleep_target(&self, o: Uid) -> Option<Uid> {
        if !self
            .small_b_plans_ref(o)
            .iter()
            .any(|p| p.kind == K::SleepAttack)
        {
            return None;
        }
        self.live_hostiles().iter().copied().find(|&t| {
            self.world.alive[t as usize]
                && self.world.abnormal[t as usize] & buff::ABN_SLEEP != 0
                && self.multi_target_in_range(o, t)
        })
    }
    /// [STUB WholeBarrier] Share the existing consumer's ownership rule with
    /// token birth and module regeneration; one birth grant has one balance.
    pub(crate) fn small_b_owns_whole_barrier(&self, o: Uid) -> bool {
        self.small_b_plans_ref(o).iter().any(|p| p.kind == K::WholeBarrier)
            || self.world.unit_meta[o as usize].token_host.is_some_and(|h| {
                self.small_b_plans_ref(h).iter().any(|p| p.kind == K::WholeBarrier)
            })
    }
    /// Add only the missing amount below the regeneration ceiling. The
    /// original birth shield may exceed that ceiling and must not shrink.
    pub(crate) fn small_b_whole_barrier_stack(&mut self, o: Uid, amount: Fp, cap: Fp) -> Result<(), String> {
        if !self.small_b_owns_whole_barrier(o) {
            return Err("WholeBarrier regeneration has no ordinary WholeBarrier consumer".into());
        }
        let st = self.small_b_runtime.states.get_mut(&o)
            .ok_or("WholeBarrier regeneration has no initialized birth state")?;
        st.barrier += amount.max(Fp::ZERO).min((cap - st.barrier).max(Fp::ZERO));
        Ok(())
    }
    pub fn small_b_barrier(&self, o: Uid) -> Fp {
        self.small_b_runtime
            .states
            .get(&o)
            .map_or(Fp::ZERO, |s| s.barrier)
    }
    pub fn small_b_layers(&self, o: Uid) -> u32 {
        self.small_b_runtime.states.get(&o).map_or(0, |s| s.layers)
    }
    pub fn small_b_overheal(&mut self, t: Uid, over: Fp) {
        if over <= Fp::ZERO {
            return;
        }
        for p in self.small_b_plans(t) {
            if p.kind == K::Overheal {
                let cap = self.world.stats[t as usize].max_hp.mul(p.v("max_hp_ratio"));
                let st = self.small_b_runtime.states.entry(t).or_default();
                st.barrier = (st.barrier + over).min(cap);
            }
        }
    }
    pub fn small_b_lethal(&mut self, src: Option<Uid>, t: Uid, next: Fp) -> Fp {
        if next > Fp::ZERO {
            return next;
        }
        if let Some(hp) = self.small_b_substitute_lethal(t) {
            return hp;
        }
        for p in self.small_b_plans(t) {
            match p.kind {
                K::CostRevive => {
                    let n = self.small_b_runtime.states.get(&t).map_or(0, |s| s.revives);
                    let need = (-p.v("cost"))
                        .mul(Fp::from_int(
                            p.v("cost_multi").floor_int().saturating_pow(n),
                        ))
                        .floor_int();
                    if self.cost >= need {
                        self.small_b_cost(t, -need);
                        self.small_b_runtime.states.entry(t).or_default().revives += 1;
                        return self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio"));
                    }
                }
                K::ColdRevive => {
                    let st = self.small_b_runtime.states.entry(t).or_default();
                    if !st.once {
                        st.once = true;
                        self.small_b_buff(
                            t,
                            t,
                            "small_b_revive_freeze",
                            Some(p.v("freeze")),
                            vec![],
                            buff::ABN_FROZEN,
                        );
                        for e in self.live_hostiles() {
                            if self.world.alive[e as usize] && self.multi_target_in_range(t, e) {
                                self.small_b_buff(
                                    t,
                                    e,
                                    "small_b_revive_enemy_freeze",
                                    Some(p.v("c2e_freeze")),
                                    vec![],
                                    buff::ABN_FROZEN,
                                );
                            }
                        }
                        return self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio"));
                    }
                }
                K::Immortal => {
                    let st = self.small_b_runtime.states.entry(t).or_default();
                    if st.immortal.is_none() {
                        st.immortal = Some(self.play_time + p.v("surtr_t_2[withdraw].interval"));
                    }
                    return Fp::ONE;
                }
                _ => {}
            }
        }
        if let Some(o) = src {
            // saga_t_1 ON_OUTPUT_DAMAGE: every damage the owner outputs is
            // undeadable, so a crippled target stays at 1 HP.
            if self.small_b_runtime.dying.contains_key(&t)
                && self.small_b_plans_ref(o).iter().any(|p| p.kind == K::Dying)
            {
                return Fp::ONE;
            }
            if self.world.enemy[t as usize].is_some()
                && !self.small_b_runtime.dying.contains_key(&t)
            {
                for p in self.small_b_plans(o) {
                    if p.kind == K::Dying {
                        self.small_b_runtime
                            .dying
                            .insert(t, (o, self.play_time + p.v("interval"), p.v("sp")));
                        self.small_b_buff(
                            o,
                            t,
                            "small_b_dying",
                            Some(p.v("interval")),
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, p.v("move_speed"))],
                            buff::ABN_BLOCK_FREE | buff::ABN_FORCE_DISARMED,
                        );
                        return Fp::ONE;
                    }
                }
            }
        }
        next
    }
    pub fn small_b_kill(&mut self, by: Option<Uid>, t: Uid) {
        if let Some((owner, _, sp)) = self.small_b_runtime.dying.remove(&t) {
            if let Some(o) = by {
                // cripple ON_OWNER_KILLED_BY_MAIN_TARGET ModifySp (MAIN_TARGET =
                // the killer): the modifier's source is the buff source, saga
                // (B1 s1 784: svrash kills nsabr#1, SP +2 from saga).
                self.node_modify_sp_from(o, sp, false, false, Some(owner));
            }
        }
        let Some(o) = by else {
            return;
        };
        let first = !self
            .small_b_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.first_kill);
        self.small_b_runtime.states.entry(o).or_default().first_kill = true;
        if first {
            self.small_b_reset_passive(o);
        }
        let active = self.skill_state(o).is_some_and(|s| s.active.is_some())
            || self
                .small_b_runtime
                .states
                .get(&o)
                .is_some_and(|s| s.in_skill);
        let st = self.small_b_runtime.states.entry(o).or_default();
        st.first_kill = true;
        if active {
            st.skill_kill = true;
        }
        st.kills.insert(self.world.unit_meta[t as usize].id.clone());
    }
    fn small_b_extra_tick(&mut self) {
        let expired: Vec<_> = self
            .small_b_runtime
            .dying
            .iter()
            .filter(|(_, (_, end, _))| self.play_time >= *end)
            .map(|(&t, _)| t)
            .collect();
        for t in expired {
            self.small_b_runtime.dying.remove(&t);
            if self.world.alive[t as usize] {
                self.kill(t, None);
            }
        }
        let old: Vec<_> = self
            .small_b_runtime
            .aura
            .keys()
            .copied()
            .filter(|(o, t)| !self.world.alive[*o as usize] || !self.world.alive[*t as usize])
            .collect();
        for k in old {
            let b = self.small_b_runtime.aura.remove(&k).unwrap();
            self.remove_buff(b, "small_b_aura_left");
        }
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            if self
                .small_b_runtime
                .states
                .get(&o)
                .is_some_and(|s| s.immortal.is_some_and(|end| self.play_time >= end))
            {
                self.withdraw_node(o, false, true, true);
                continue;
            }
            for p in self.small_b_plans(o) {
                match p.kind {
                    K::ShieldLayers if p.bb.contains_key("interval") => {
                        let st = self.small_b_runtime.states.entry(o).or_default();
                        if self.play_time >= st.layer_next {
                            st.layer_next = self.play_time + p.v("interval");
                            st.layers = (st.layers + 1).min(p.v("max_times").floor_int() as u32);
                        }
                    }
                    K::IdleBarrier => {
                        let st = self.small_b_runtime.states.entry(o).or_default();
                        if st.barrier <= Fp::ZERO
                            && self.play_time - st.idle_since >= p.v("interval")
                        {
                            st.barrier = self.world.stats[o as usize].max_hp.mul(p.v("shield"));
                        }
                    }
                    K::DelayedResist if self.small_b_age(o) >= p.v("interval") => {
                        for t in self.live_ops.clone() {
                            if self.world.alive[t as usize]
                                && p.members.contains(&self.world.unit_meta[t as usize].id)
                                && !self.small_b_runtime.aura.contains_key(&(o, t))
                            {
                                if let Some(b) = self.small_b_buff(
                                    o,
                                    t,
                                    "small_b_faction_resistance",
                                    None,
                                    vec![(
                                        Attr::OneMinusStatusResistance,
                                        FormulaItem::Multiplier,
                                        p.v("one_minus_status_resistance"),
                                    )],
                                    0,
                                ) {
                                    self.small_b_runtime.aura.insert((o, t), b);
                                }
                            }
                        }
                    }
                    K::DeckRally if self.small_b_age(o) >= p.v("interval") => {
                        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
                        if self.small_b_runtime.rally.insert(ti) {
                            for i in 0..self.n_squad {
                                if matches!(self.ops[i].profession.as_str(), "TANK" | "SUPPORT") {
                                    self.ops[i].atk = self.ops[i].atk.mul(Fp::ONE + p.v("atk"));
                                    if let Some(t) = self.cards[i].on_field {
                                        self.small_b_buff(
                                            o,
                                            t,
                                            "small_b_deck_rally",
                                            None,
                                            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                                            0,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    fn small_b_extra_value(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dt: DamageType,
        normal: bool,
        mut value: Fp,
    ) -> Fp {
        if let Some(o) = src {
            // P3 (11-19, s1 754): saga_t_1 never zeroes saga's damage on a
            // crippled target; ON_OUTPUT_DAMAGE SetSharedFlag
            // DAMAGE_IS_UNDEADABLE_THIS_TIME keeps it at 1 HP instead
            // (small_b_lethal). Device 754: the S3 main hit after the
            // extra hit is m_value 960, realDelta 0.
            for p in self.small_b_plans_ref(o) {
                match p.kind {
                    K::KillSpecies => {
                        let n = self
                            .small_b_runtime
                            .states
                            .get(&o)
                            .map_or(0, |s| s.kills.len())
                            .min(p.v("max_stack_cnt").floor_int() as usize);
                        value =
                            value.mul(Fp::ONE + p.v("damage_scale").mul(Fp::from_int(n as i64)));
                    }
                    K::SplashCount
                        if normal
                            && self.small_b_runtime.states.get(&o).is_some_and(|s| {
                                s.splash_targets as i64 >= p.v("min_target_cnt").floor_int()
                            }) =>
                    {
                        value = value.mul(p.v("damage_scale"))
                    }
                    _ => {}
                }
            }
        }
        for p in self.small_b_plans(t) {
            match p.kind {
                K::BeforeKill
                    if !self
                        .small_b_runtime
                        .states
                        .get(&t)
                        .is_some_and(|s| s.first_kill) =>
                {
                    value = value.mul(Fp::ONE - p.v("damage_resistance"))
                }
                K::RemoteProtect
                    if matches!(dt, DamageType::Physical | DamageType::Magical)
                        && self.world.blocker[t as usize]
                            .as_ref()
                            .is_some_and(|b| b.used > 0)
                        && src.is_some_and(|s| self.world.blocked_by[s as usize] != Some(t)) =>
                {
                    value = value.mul(Fp::ONE - p.v("damage_resistance"))
                }
                K::ShieldLayers if self.small_b_layers(t) > 0 && value > Fp::ZERO => {
                    self.small_b_runtime.states.get_mut(&t).unwrap().layers -= 1;
                    if let Some(&hp) = p.bb.get("hp_ratio") {
                        self.heal_ex(
                            Some(t),
                            t,
                            self.world.stats[t as usize].max_hp.mul(hp),
                            true,
                        );
                    }
                    if let Some(&sp) = p.bb.get("sp") {
                        self.node_modify_sp(t, sp, false);
                    }
                    // [STUB ShieldLayerBreak/CreateBuff] Each broken layer
                    // feeds one permanent stat stack; a new deployment resets
                    // this same native per-owner layer/stack state.
                    if let Some(max)=p.bb.get("max_stack_cnt") {
                        let st=self.small_b_runtime.states.get_mut(&t).unwrap();
                        st.stacks=(st.stacks+1).min(max.floor_int() as u32);
                        let count=Fp::from_int(st.stacks as i64);
                        let mods=[("atk",Attr::Atk),("def",Attr::Def)].into_iter().filter_map(|(k,a)|p.bb.get(k).map(|v|(a,FormulaItem::Multiplier,v.mul(count)))).collect();
                        self.small_b_hold(t,10000+K::ShieldLayers as usize,mods);
                    }
                    return Fp::ZERO;
                }
                K::EliteShield
                    if value > Fp::ZERO
                        && normal
                        && src.is_some_and(|s| self.world.blocked_by[s as usize] == Some(t))
                        && self.small_b_layers(t) > 0 =>
                {
                    self.small_b_runtime.states.get_mut(&t).unwrap().layers = 0;
                    return Fp::ZERO;
                }
                _ => {}
            }
        }
        if value > Fp::ZERO {
            let whole = self
                .small_b_plans_ref(t)
                .iter()
                .any(|p| p.kind == K::WholeBarrier)
                || self.world.unit_meta[t as usize]
                    .token_host
                    .is_some_and(|h| {
                        self.small_b_plans_ref(h)
                            .iter()
                            .any(|p| p.kind == K::WholeBarrier)
                    });
            if let Some(st) = self.small_b_runtime.states.get_mut(&t) {
                if st.barrier > Fp::ZERO {
                    let absorb = st.barrier.min(value);
                    st.barrier = (st.barrier - value).max(Fp::ZERO);
                    if st.barrier == Fp::ZERO {
                        st.idle_since = self.play_time;
                    }
                    value = if whole { Fp::ZERO } else { value - absorb };
                }
            }
        }
        value
    }
    fn small_b_extra_hit(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dt: DamageType,
        normal: bool,
        _damage: Fp,
        killed: bool,
    ) {
        for p in self.small_b_plans(t) {
            if p.kind == K::ColdRevive {
                if let Some(o) =
                    src.filter(|&s| self.world.side[s as usize] != self.world.side[t as usize])
                {
                    self.small_b_buff(
                        t,
                        o,
                        "small_b_taken_cold",
                        Some(p.v("cold")),
                        vec![],
                        buff::ABN_COLD,
                    );
                }
            }
        }
        let Some(o) = src else {
            return;
        };

        for p in self.small_b_plans(o) {
            match p.kind {
                K::FirstMark => {
                    if self
                        .small_b_runtime
                        .states
                        .entry(o)
                        .or_default()
                        .seen
                        .insert(t)
                    {
                        self.small_b_runtime
                            .marks
                            .insert((o, t, KKey::First), self.play_time + p.v("interval"));
                    } else if self
                        .small_b_runtime
                        .marks
                        .get(&(o, t, KKey::First))
                        .is_some_and(|end| *end > self.play_time)
                        && !killed
                    {
                        self.small_b_runtime.guard = true;
                        self.deal_damage(
                            o,
                            t,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        self.small_b_runtime.guard = false;
                    }
                }
                K::EliteShield
                    if normal
                        && self.world.enemy[t as usize].is_some_and(|e| {
                            self.level.enemies[e.template as usize].level_type > 0
                        })
                        && self.roll(p.v("prob")) =>
                {
                    self.small_b_runtime.states.entry(o).or_default().layers = 1
                }
                K::ElementHitHeal if normal => {
                    let cap = self.world.blocker[o as usize]
                        .as_ref()
                        .map_or(0, |b| b.capacity)
                        .max(0) as u32;
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    if st.hits_this_spell < cap && st.spell_targets.insert(t) {
                        st.hits_this_spell += 1;
                        for bar in &mut self.world.element[o as usize].bar {
                            *bar = (*bar - p.v("value")).max(Fp::ZERO);
                        }
                    }
                }
                K::AttackHeal if normal => {
                    self.heal_ex(Some(o), o, p.v("value"), false);
                    for ally in self.live_ops.clone() {
                        if ally != o
                            && self.world.alive[ally as usize]
                            && self.small_b_offset(o, ally, 1)
                        {
                            self.heal_ex(Some(o), ally, p.v("value"), false);
                        }
                    }
                }
                _ => {}
            }
        }
        let _ = dt;
    }
    pub fn small_b_extra_healed(&mut self, src: Option<Uid>, t: Uid) {
        let Some(s) = src else {
            return;
        };
        let o = self.world.unit_meta[s as usize].token_host.unwrap_or(s);
        for p in self.small_b_plans(o) {
            if p.kind == K::HealSpeed {
                for target in BTreeSet::from([o, t]) {
                    self.small_b_buff(
                        o,
                        target,
                        "small_b_heal_speed",
                        Some(p.v("buff_duration")),
                        vec![(
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.v("attack_speed"),
                        )],
                        0,
                    );
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_b_splash_begin(&mut self, o: Uid, n: usize) {
        self.small_b_runtime
            .states
            .entry(o)
            .or_default()
            .splash_targets = n;
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::Snapshot,
    };
    use serde_json::json;
    use std::sync::OnceLock;
    type B = Battle<JsonlSink<Vec<u8>>>;
    fn fixture(kind: K, board: &[(&str, f64)]) -> (B, Uid, Uid) {
        static D: OnceLock<GameData> = OnceLock::new();
        let d = D
            .get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap());
        let mut snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.squad=vec![serde_json::from_value(json!({"charId":"char_123_fang","evolvePhase":1,"level":1,"mainSkillLvl":1,"skillIndex":0,"potentialRank":0,"favorPoint":0})).unwrap()];
        let mut dep = snap.deploy_script[0].clone();
        dep.char_id = "char_123_fang".into();
        dep.tick = 0;
        snap.deploy_script = vec![dep];
        snap.skill_script.clear();
        snap.max_ticks = 20000;
        let mut b = Battle::new(d, &snap, JsonlSink::new(vec![]), false).unwrap();
        b.sched.done = true;
        b.cost = 99;
        for _ in 0..60 {
            b.tick();
            if !b.live_ops.is_empty() {
                break;
            }
        }
        let o = b.live_ops[0];
        b.ops[0].small_b_talents = vec![Plan {
            kind,
            bb: board
                .iter()
                .map(|(k, v)| (k.to_string(), Fp::from_data(*v)))
                .collect(),
            members: vec![],
            definition: serde_json::Value::Null,
            candidate: serde_json::Value::Null,
            token: None,
        }].into();
        let mut attrs = b.world.attrs[o as usize];
        attrs.raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        attrs.recompute(std::iter::empty());
        let e = b
            .world
            .spawn(Side::Enemy, 0, b.world.pos[o as usize], attrs);
        b.world.enemy[e as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.buffs.ensure_owner(e);
        b.live_enemies.push(e);
        b.sched.unmanaged.push(e);
        (b, o, e)
    }
    #[test]
    fn inactive_skill_range_does_not_override_current_operator_range() {
        let (mut b, o, t) = fixture(K::Overheal, &[("max_hp_ratio", 1.0)]);
        b.ops[0].skill_range = Some(vec![(100, 100)]);
        b.world.op[o as usize]
            .as_mut()
            .unwrap()
            .range_bits
            .cover_map();
        assert!(b.multi_target_in_range(o, t));
        b.world.op[o as usize]
            .as_mut()
            .unwrap()
            .skill
            .as_mut()
            .unwrap()
            .active = Some(0);
        assert!(!b.multi_target_in_range(o, t));
    }
    #[test]
    fn ordinary_packet_pays_revive_cost_and_propagates_unaffordable_death() {
        let (mut b, o, e) = fixture(
            K::CostRevive,
            &[("cost", -5.0), ("cost_multi", 2.0), ("hp_ratio", 0.8)],
        );
        b.cost = 10;
        b.deal_normal_damage_ex(
            e,
            o,
            Fp::from_int(999999),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.cost, 5);
        assert!(b.world.alive[o as usize]);
        assert!(
            (b.world.hp[o as usize] - b.world.stats[o as usize].max_hp.mul(Fp::from_data(0.8)))
                .abs()
                < Fp::from_data(0.001)
        );
        b.deal_normal_damage_ex(
            e,
            o,
            Fp::from_int(999999),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert!(!b.world.alive[o as usize]);
        assert_eq!(b.cost, 5);
    }
    #[test]
    fn ordinary_heal_overflow_becomes_barrier_and_normal_damage_consumes_it() {
        let (mut b, o, e) = fixture(K::Overheal, &[("max_hp_ratio", 1.04)]);
        b.world.hp[o as usize] = b.world.stats[o as usize].max_hp;
        let hp = b.world.hp[o as usize];
        b.heal_ex(None, o, Fp::from_int(50), false);
        assert_eq!(b.small_b_barrier(o), Fp::from_int(50));
        b.deal_normal_damage_ex(
            e,
            o,
            Fp::from_int(20),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.hp[o as usize], hp);
        assert_eq!(b.small_b_barrier(o), Fp::from_int(30));
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_b_departed(&self, o: Uid) -> bool {
        self.small_b_runtime.departed.contains(&o)
    }
    pub fn small_b_depart(&mut self, o: Uid, reason: u8) {
        if let Some(c) = self.world.op[o as usize].as_ref() {
            let ti = c.template as usize;
            for p in self.small_b_plans(o) {
                if p.kind == K::HpSync {
                    let value = if reason == 11 {
                        self.small_b_ratio(o)
                    } else {
                        -Fp::ONE
                    };
                    self.small_b_runtime.sync_hp.insert(ti, value);
                }
            }
        }
        if self
            .small_b_plans_ref(o)
            .iter()
            .any(|p| matches!(p.kind, K::MonstrToken | K::Reconstructor))
        {
            let tokens: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                })
                .collect();
            for t in tokens {
                self.finish_unit(t, None, "small_b_token_host_left");
            }
        }
        let token_keys: Vec<_> = self
            .small_b_runtime
            .token_held
            .keys()
            .copied()
            .filter(|&(h, t, who)| h == o || t == o || who == o)
            .collect();
        for k in token_keys {
            let b = self.small_b_runtime.token_held.remove(&k).unwrap();
            self.remove_buff(b, "small_b_token_owner_left");
        }
        self.small_b_runtime.departed.insert(o);
        let keys: Vec<_> = self
            .small_b_runtime
            .held
            .keys()
            .copied()
            .filter(|(s, _)| *s == o)
            .collect();
        for k in keys {
            let b = self.small_b_runtime.held.remove(&k).unwrap();
            self.remove_buff(b, "small_b_owner_left");
        }
    }
    pub fn small_b_saved_hp(&self, o: Uid) -> Option<Fp> {
        let ti = self.world.op[o as usize].as_ref()?.template as usize;
        self.small_b_runtime.sync_hp.get(&ti).copied()
    }
    pub fn small_b_fever_config(&self) -> Option<(Fp, Fp, BTreeSet<String>)> {
        self.small_b_runtime.fever.clone()
    }
    pub fn small_b_fever_add(&mut self, value: Fp) {
        self.aura_gain_fever(value);
    }
    pub fn small_b_visual_height(&self, o: Uid) -> Option<Fp> {
        if !self.world.alive[o as usize] {
            return None;
        }
        let p = self
            .small_b_plans_ref(o)
            .into_iter()
            .find(|p| matches!(p.kind, K::GraphicHeight | K::FlyingDefinition))?;
        let duration = p.v("height_duration");
        Some(
            p.v("height_offset")
                .mul(self.small_b_age(o).div(duration).clamp(Fp::ZERO, Fp::ONE)),
        )
    }
    pub fn small_b_fly_block(&self, o: Uid) -> bool {
        self.changeable_motion_mode(o)==1 && self.small_b_plans_ref(o)
            .iter()
            .any(|p| matches!(p.kind, K::FlyingStats | K::FlyingDefinition))
    }
    pub fn small_b_block_radius(&self, o: Uid) -> Fp {
        self.small_b_plans_ref(o)
            .iter()
            .filter(|p| p.kind == K::FlyingStats)
            .map(|p| p.v("block_radius_scale"))
            .max()
            .unwrap_or(Fp::ZERO)
    }
    pub fn small_b_card_icon(&self, o: Uid) -> Option<serde_json::Value> {
        self.small_b_card_icon_for_template(self.world.op[o as usize].as_ref()?.template as usize)
    }
    pub fn small_b_card_icon_for_template(&self, ti: usize) -> Option<serde_json::Value> {
        let p = self
            .ops
            .get(ti)?
            .small_b_talents
            .iter()
            .find(|p| p.kind == K::CardIcon && p.bb.get("icon_enabled") == Some(&Fp::ONE))?;
        if self.small_b_runtime.icon_used {
            return None;
        }
        let raw = p.definition["comps"]
            .as_array()?
            .iter()
            .find(|c| c["class"] == "Svash2Skchr3CardIconPluginTalent")?;
        let mask = raw["opts"]["_deckSelectorRight"]["categoryMask"].as_i64()?;
        let cards: Vec<_> = self.ops[..self.n_squad]
            .iter()
            .map(|c| c.char_id.clone())
            .collect();
        let right: Vec<_> = self.ops[..self.n_squad]
            .iter()
            .filter(|c| {
                let bit = match c.profession.as_str() {
                    "WARRIOR" => 1,
                    "SNIPER" => 2,
                    "TANK" => 4,
                    "CASTER" => 8,
                    "MEDIC" => 16,
                    "SUPPORT" => 32,
                    "SPECIAL" => 64,
                    "PIONEER" => 512,
                    _ => 0,
                };
                bit & mask != 0
            })
            .map(|c| c.char_id.clone())
            .collect();
        Some(
            serde_json::json!({"icon":raw["opts"]["_iconId"],"slots":p.v("cnt").floor_int(),"cards":cards,"preferred":right}),
        )
    }
    fn small_b_final_deploy(&mut self, o: Uid) {
        for p in self.small_b_plans(o) {
            match p.kind {
                K::FlyingStats | K::FlyingDefinition => {
                    self.change_motion_mode(o, 1, false);
                }
                K::HpSync => {
                    if let Some(r) = self.small_b_saved_hp(o).filter(|r| *r > Fp::ZERO) {
                        self.world.hp[o as usize] = self.world.stats[o as usize].max_hp.mul(r);
                    }
                }
                K::FeverDefinition => {
                    if self.small_b_runtime.fever.is_none() {
                        self.small_b_runtime.fever = Some((
                            p.v("feverNeed"),
                            p.v("feverDuration"),
                            p.members.iter().cloned().collect(),
                        ));
                    }
                }
                K::Coins | K::CounterStun => {
                    let st = self.small_b_runtime.states.entry(o).or_default();
                    st.merchant_next = self.play_time + p.v("trait:interval");
                }
                K::GraphicHeight | K::CardIcon => {
                    let me = self.world.uref(o);
                    let logic = if p.kind == K::GraphicHeight {
                        serde_json::json!({"height_offset":p.v("height_offset").to_f64(),"height_duration":p.v("height_duration").to_f64()})
                    } else {
                        self.small_b_card_icon(o)
                            .unwrap_or(serde_json::json!({"card_icon_hidden":true}))
                    };
                    self.emit(crate::event::Kind::StateChange, Some(me), None, || {
                        crate::event::Payload::Raw {
                            logic: logic.as_object().unwrap().clone(),
                            pre: Default::default(),
                            post: Default::default(),
                        }
                    });
                }
                _ => {}
            }
        }
    }
    fn small_b_final_start(&mut self, o: Uid) {
        for p in self.small_b_plans(o) {
            if p.kind == K::CardIcon && p.bb.get("icon_enabled") == Some(&Fp::ONE) {
                self.small_b_runtime.icon_used = true;
            }
            if p.kind == K::Coins && self.literal_passive_coins(o).is_none() {
                let st = self.small_b_runtime.states.entry(o).or_default();
                st.pending_coin = true;
                st.stacks = 0;
            }
        }
    }
    fn small_b_final_finish(&mut self, o: Uid) {
        if self.small_b_plans_ref(o).iter().any(|p| p.kind == K::Coins) {
            self.small_b_runtime.states.entry(o).or_default().stacks = 0;
        }
    }
    fn small_b_passive_window(&self, o: Uid) -> bool {
        self.skill_state(o).is_some_and(|s| s.active.is_some()) || self.literal_passive_window(o)
    }
    fn small_b_reset_passive(&mut self, o: Uid) {
        for p in self.small_b_plans(o) {
            if p.kind == K::FirstKillReset {
                self.heal_ex(
                    Some(o),
                    o,
                    self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")),
                    true,
                );
                let mut ok = self.literal_passive_recast(o);
                if !ok {
                    if let Some(spec) = self.skill_spec_of(o) {
                        if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
                            self.remove_buff(b, "small_b_passive_reset");
                        }
                        self.skill_spell(o, spec);
                        ok = true;
                    }
                }
                if ok {
                    self.small_b_runtime
                        .states
                        .entry(o)
                        .or_default()
                        .reset_count += 1;
                } else {
                    self.refuse(
                        crate::backend::Mech::OperatorTalent,
                        "Passive skill recast Host absent".into(),
                    );
                }
            }
        }
    }
    pub fn small_b_reset_count(&self, o: Uid) -> u32 {
        self.small_b_runtime
            .states
            .get(&o)
            .map_or(0, |s| s.reset_count)
    }
    pub fn small_b_coins(&self, o: Uid) -> Option<u32> {
        self.literal_passive_coins(o)
            .or_else(|| self.literal_special_coins(o))
    }
    pub fn small_b_incoming_status(&mut self, o: Uid, src: Option<Uid>, abnormal: u32) -> u32 {
        if abnormal & (buff::ABN_STUNNED | buff::ABN_FROZEN) == 0 {
            return abnormal;
        }
        for p in self.small_b_plans(o) {
            if p.kind == K::CounterStun
                && self
                    .small_b_runtime
                    .states
                    .get(&o)
                    .is_some_and(|s| s.charge)
            {
                self.small_b_runtime.states.get_mut(&o).unwrap().charge = false;
                if let Some(s) = src.filter(|&s| s != o) {
                    self.small_b_buff(
                        o,
                        s,
                        "small_b_counter_stun",
                        Some(p.v("stun")),
                        vec![],
                        buff::ABN_STUNNED,
                    );
                }
                return abnormal & !(buff::ABN_STUNNED | buff::ABN_FROZEN);
            }
        }
        abnormal
    }
    pub fn small_b_token_healer(&self, s: Uid, t: Uid) -> bool {
        let Some(o) = self.world.unit_meta[t as usize].token_host else {
            return false;
        };
        (s == o || s == t)
            && self
                .small_b_plans_ref(o)
                .iter()
                .any(|p| matches!(p.kind, K::MonstrToken | K::Reconstructor))
    }
    pub fn small_b_heal_allowed(&self, src: Option<Uid>, t: Uid) -> bool {
        let Some(o) = self.world.unit_meta[t as usize].token_host else {
            return true;
        };
        if self
            .small_b_plans_ref(o)
            .iter()
            .any(|p| matches!(p.kind, K::MonstrToken | K::Reconstructor))
        {
            return src.is_some_and(|s| s == o || s == t);
        }
        true
    }
    pub fn small_b_heal_preference(&self, o: Uid, t: Uid) -> bool {
        !self
            .small_b_plans_ref(o)
            .iter()
            .any(|p| p.kind == K::MonstrToken)
            || t != o && self.world.unit_meta[t as usize].token_host != Some(o)
    }
    pub fn small_b_reconstruct_jump(&mut self, src: Option<Uid>, t: Uid, amount: Fp) {
        if self.small_b_runtime.jumping {
            return;
        }
        let Some(o) = self.world.unit_meta[t as usize].token_host else {
            return;
        };
        if !src.is_some_and(|s| s == o || s == t)
            || !self
                .small_b_plans_ref(o)
                .iter()
                .any(|p| p.kind == K::Reconstructor)
        {
            return;
        }
        // Assume the normal owner heal range and lowest-HP priority for the extra hop.
        let next = self
            .live_ops
            .iter()
            .copied()
            .filter(|&x| {
                x != t
                    && self.world.alive[x as usize]
                    && self.world.hp[x as usize] < self.world.stats[x as usize].max_hp
                    && self.multi_target_in_range(o, x)
                    && self.small_b_heal_allowed(Some(o), x)
            })
            .min_by_key(|&x| self.small_b_ratio(x));
        if let Some(x) = next {
            self.small_b_runtime.jumping = true;
            self.heal_ex(Some(o), x, amount, false);
            self.small_b_runtime.jumping = false;
        }
    }
    pub fn small_b_liberator_full(&self, o: Uid) -> bool {
        self.support_liberator_full(o)
    }
    pub fn small_b_idle_no_attack(&self, o: Uid) -> bool {
        self.small_b_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.substitute_until.is_some())

    }
    pub fn small_b_funnel_stage(&self, o: Uid) -> (Fp, Fp, usize) {
        let Some(p) = self
            .small_b_plans_ref(o)
            .into_iter()
            .find(|p| p.kind == K::FunnelGrowth)
        else {
            return (Fp::ONE, Fp::ZERO, 0);
        };
        let stage = self.small_b_age(o).div(p.v("interval")).floor_int();
        (
            if stage >= 1 { p.v("scale") } else { Fp::ONE },
            if stage >= 2 {
                p.v("attack@silence_duration")
            } else {
                Fp::ZERO
            },
            usize::from(stage >= 3),
        )
    }
    // [STUB PassiveBuffAbility] The shared trait owns the payment clock; these
    // talent clauses alter the payment and react to that same payment once.
    pub(crate) fn small_b_pay_merchant(&mut self,o:Uid,base:i64)->bool{
        let Some(p)=self.small_b_plans_ref(o).iter().find(|p|matches!(p.kind,K::Coins|K::CounterStun)).cloned()else{return false;};
        let extra=if p.kind==K::CounterStun {Some(-p.v("extra_cost").floor_int())}else{None};
        let cost=extra.filter(|&v|self.cost>=v).unwrap_or(base);
        if self.cost<cost{self.withdraw_node(o,false,true,true);return true;}
        self.small_b_cost(o,-cost);
        self.equipment_talent_merchant_paid(o,cost);
        if p.kind==K::CounterStun{
            if Some(cost)==extra{self.small_b_runtime.states.entry(o).or_default().charge=true;}
        }else if self.small_b_passive_window(o){
            if self.literal_passive_coins(o).is_some(){self.passive_merchant_paid(o);}
            else {
                let terms=self.equipment_mode_coin_terms(o,1,p.v("max_stack_cnt").floor_int() as u32);
                let (inc,cap,bonus)=match terms{Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::OperatorTalent,e);return true;}};
                self.literal_special_add_coins(o,(p.v("trait_sp").floor_int() as u32).saturating_add(bonus));
                let st=self.small_b_runtime.states.entry(o).or_default();
                st.stacks=st.stacks.saturating_add(inc).min(cap);
            }
        }
        true
    }
    fn small_b_final_tick(&mut self) {
        let mut wanted = BTreeSet::new();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            let return_body = self
                .small_b_runtime
                .states
                .get(&o)
                .is_some_and(|s| s.substitute_until.is_some_and(|end| self.play_time >= end));
            if return_body {
                self.small_b_runtime
                    .states
                    .get_mut(&o)
                    .unwrap()
                    .substitute_until = None;
                self.small_b_hold(o, 10000 + K::Substitute as usize, vec![]);
                self.world.hp[o as usize] = self.world.stats[o as usize].max_hp;
            }
            for p in self.small_b_plans(o) {
                let key = 10000 + p.kind as usize;
                match p.kind {
                    K::FirstKillReset => self.small_b_hold(
                        o,
                        key,
                        if self.small_b_passive_window(o) {
                            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))]
                        } else {
                            vec![]
                        },
                    ),
                    K::FlyingStats => self.small_b_hold(
                        o,
                        key,
                        vec![
                            (Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")),
                            (Attr::Def, FormulaItem::Multiplier, p.v("def")),
                            (Attr::BlockCnt, FormulaItem::Addition, p.v("block_cnt")),
                        ],
                    ),
                    K::Coins | K::CounterStun => {
                        if p.kind == K::Coins && self.literal_passive_coins(o).is_some() {
                            continue;
                        }
                        if p.kind == K::Coins
                            && self
                                .small_b_runtime
                                .states
                                .get(&o)
                                .is_some_and(|s| s.pending_coin)
                        {
                            if self.literal_special_add_coins(o, p.v("sp").floor_int() as u32) {
                                self.small_b_runtime
                                    .states
                                    .entry(o)
                                    .or_default()
                                    .pending_coin = false;
                            }
                        }
                        let next = self
                            .small_b_runtime
                            .states
                            .get(&o)
                            .map_or(self.play_time + p.v("trait:interval"), |s| s.merchant_next);
                        if self.play_time >= next && !self.support_kind(o,crate::trait_support::Kind::Merchant) {
                            let cost = if p.kind == K::CounterStun
                                && self.cost >= -p.v("extra_cost").floor_int()
                            {
                                -p.v("extra_cost").floor_int()
                            } else {
                                -p.v("trait:cost").floor_int()
                            };
                            if self.cost < cost {
                                self.withdraw_node(o, false, true, true);
                                break;
                            }
                            self.small_b_cost(o, -cost);
                            let st = self.small_b_runtime.states.entry(o).or_default();
                            st.merchant_next = next + p.v("trait:interval");
                            if p.kind == K::CounterStun {
                                if cost == -p.v("extra_cost").floor_int() {
                                    st.charge = true;
                                }
                            } else if self.small_b_passive_window(o) {
                                self.literal_special_add_coins(
                                    o,
                                    p.v("trait_sp").floor_int() as u32,
                                );
                                let st = self.small_b_runtime.states.entry(o).or_default();
                                st.stacks =
                                    (st.stacks + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                            }
                        }
                        if p.kind == K::Coins {
                            let n = self.small_b_runtime.states.get(&o).map_or(0, |s| s.stacks);
                            self.small_b_hold(
                                o,
                                key,
                                if self.small_b_passive_window(o) {
                                    vec![(
                                        Attr::Atk,
                                        FormulaItem::Multiplier,
                                        p.v("atk").mul(Fp::from_int(n as i64)),
                                    )]
                                } else {
                                    vec![]
                                },
                            );
                        }
                    }
                    K::MonstrToken | K::Reconstructor => {
                        for token in self.live_ops.clone() {
                            if !self.world.alive[token as usize]
                                || self.world.unit_meta[token as usize].token_host != Some(o)
                            {
                                continue;
                            }
                            if p.kind == K::MonstrToken && !self.multi_target_in_range(o, token) {
                                self.small_b_token_hold(
                                    (o, token, token),
                                    vec![(Attr::Def, FormulaItem::FinalScaler, Fp::ZERO)],
                                    &mut wanted,
                                );
                            }
                            if p.kind == K::Reconstructor {
                                for t in self.live_ops.clone() {
                                    if self.world.alive[t as usize]
                                        && self.world.side[t as usize]
                                            == self.world.side[o as usize]
                                        && self.small_b_near(token, t)
                                    {
                                        self.small_b_token_hold(
                                            (o, token, t),
                                            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                                            &mut wanted,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let stale: Vec<_> = self
            .small_b_runtime
            .token_held
            .keys()
            .copied()
            .filter(|k| !wanted.contains(k))
            .collect();
        for k in stale {
            let b = self.small_b_runtime.token_held.remove(&k).unwrap();
            self.remove_buff(b, "small_b_token_effect_left");
        }
    }
    fn small_b_token_hold(
        &mut self,
        key: (Uid, Uid, Uid),
        mods: Vec<(Attr, FormulaItem, Fp)>,
        wanted: &mut BTreeSet<(Uid, Uid, Uid)>,
    ) {
        wanted.insert(key);
        if let Some(&b) = self.small_b_runtime.token_held.get(&key) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "small_b_token_refresh");
        }
        if let Some(b) = self.small_b_buff(key.0, key.2, "small_b_token_clause", None, mods, 0) {
            self.small_b_runtime.token_held.insert(key, b);
        }
    }
    fn small_b_final_value(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dt: DamageType,
        mut value: Fp,
    ) -> Fp {
        for p in self.small_b_plans(t) {
            if p.kind == K::Substitute && matches!(dt, DamageType::Physical | DamageType::Magical) {
                let diverted = value.mul(p.v("damage_resistance"));
                self.element_add(
                    src.unwrap_or(t),
                    t,
                    4,
                    diverted.mul(p.v("dark_damage_mul_factor")),
                    Fp::ONE,
                );
                value -= diverted;
            }
        }
        value
    }
    fn small_b_substitute_lethal(&mut self, o: Uid) -> Option<Fp> {
        let p = self
            .small_b_plans_ref(o)
            .iter()
            .find(|p| p.kind == K::Substitute).cloned()?;
        if self
            .small_b_runtime
            .states
            .get(&o)
            .is_some_and(|s| s.substitute_until.is_some())
        {
            return None;
        }
        self.small_b_runtime
            .states
            .entry(o)
            .or_default()
            .substitute_until = Some(self.play_time + p.v("trait:duration"));
        self.small_b_hold(
            o,
            10000 + K::Substitute as usize,
            vec![
                (Attr::Def, FormulaItem::Multiplier, p.v("def")),
                (Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO),
            ],
        );
        Some(self.world.stats[o as usize].max_hp)
    }
    fn small_b_band_attack(&mut self, o: Uid) {
        for doll in self.live_ops.clone() {
            for p in self.small_b_plans(doll) {
                if p.kind == K::Substitute
                    && p.members.contains(&self.world.unit_meta[o as usize].id)
                    && self
                        .small_b_runtime
                        .states
                        .get(&doll)
                        .is_some_and(|s| s.substitute_until.is_some())
                    && self.roll(p.v("prob"))
                {
                    let st = self.small_b_runtime.states.get_mut(&doll).unwrap();
                    st.substitute_until = st
                        .substitute_until
                        .map(|end| (end - p.v("delta_time")).max(self.play_time));
                }
            }
        }
    }
    // [STUB OnAbilitySpell] The first attack is consumed at the ordinary spell event,
    // before evasion or damage; attached damage packets are not new attacks.
    pub fn small_b_first_summon_spell(&mut self,o:Uid,targets:&[Uid]) {
        let Some(&t)=targets.first()else{return;};
        for p in self.small_b_plans(o){match p.kind {
                K::FirstSummon => {
                    if self
                        .small_b_runtime
                        .states
                        .entry(o)
                        .or_default()
                        .seen
                        .insert(u32::MAX)
                    {
                        let cell = World::cell_of(self.world.pos[t as usize]);
                        let mut cells=vec![cell];
                        if p.v("$first_summon_adjacent")>Fp::ZERO {
                            // Assumption: prefer the target tile, then the
                            // four orthogonal neighbors in stable grid order.
                            cells.extend([(-1,0),(0,-1),(0,1),(1,0)].map(|(r,c)|crate::data::Cell{row:cell.row+r,col:cell.col+c}));
                        }
                        if let Some(profile) = self.passive_token_profile(o).cloned() {
                            let mut count=0;
                            for cell in cells {
                                if count>=p.v("$first_summon_count").floor_int(){break;}
                                if !self.level.tile(cell).is_some_and(|t|t.height_type==0&&t.buildable&1!=0){continue;}
                                let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
                                if self.spawn_crowd_token(
                                    o,
                                    cell,
                                    dir,
                                    &profile.summon,
                                    Some(self.play_time + p.v("attack@tokenduration")),
                                ).is_some(){count+=1;}
                            }
                        }
                    }
                }
                _=>{}
        }}
    }
    fn small_b_final_hit(&mut self, src: Option<Uid>, t: Uid, normal: bool, killed: bool) {
        let Some(o) = src else {
            return;
        };
        for p in self.small_b_plans(o) {
            match p.kind {
                K::FullTraitExtra if normal && !killed && self.small_b_liberator_full(o) => {
                    self.small_b_runtime.guard = true;
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.small_b_runtime.guard = false;
                }

                _ => {}
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_b_token_cell_allowed(&self, o: Uid, cell: Cell) -> bool {
        if !self
            .small_b_plans_ref(o)
            .iter()
            .any(|p| p.kind == K::Reconstructor)
        {
            return true;
        }
        let Some(tile) = self.level.tile(cell) else {
            return false;
        };
        if tile.height_type != 0 || tile.buildable & 1 == 0 {
            return false;
        }
        let bit = (cell.row * self.level.width + cell.col) as usize;
        self.world.op[o as usize].as_ref().is_some_and(|c| {
            c.range_bits
                .get(bit / 64)
                .is_some_and(|bits| bits & (1u64 << (bit % 64)) != 0)
        })
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_DISARMED_COMBAT, 1i64<<31),
            (crate::buff::ABN_STUNNED, 1),
            (crate::buff::ABN_FROZEN, 1i64<<16),
            (crate::buff::ABN_COLD, 1i64<<23),
            (crate::buff::ABN_BLOCK_FREE | crate::buff::ABN_FORCE_DISARMED, (1i64<<3)|(1i64<<18))] {
            let id = b.small_b_buff(o, o, "native_input", None, vec![], flags).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let flags = u32::MAX;
        let id = b.small_b_buff(o, o, "native_input", None, vec![], flags).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
