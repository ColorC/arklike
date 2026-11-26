//! [STUB ToggleablePassiveBuffAbility] Literal conditions use live units and ordinary buffs.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    evidence::{AttributeBinding, EffectBinding, EffectCondition, EffectWindow, WindowPhase},
    fp::Fp,
    talent_small_c::{Kind, Plan},
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
type Mods = Vec<(Attr, FormulaItem, Fp)>;
#[derive(Default)]
pub(crate) struct Runtime {
    held: BTreeMap<(Uid, usize, Uid), u32>,
    choices: BTreeMap<(Uid, usize), Vec<Uid>>,
    one: BTreeMap<(Uid, usize), usize>,
    last_damage: BTreeMap<Uid, Fp>,
    damaged: BTreeSet<Uid>,
    last_heal: BTreeMap<Uid, Fp>,
    casts: BTreeMap<Uid, u32>,
    once: BTreeSet<(Uid, usize)>,
    last_spell: BTreeMap<Uid, Fp>,
    last_attacked: BTreeMap<Uid, Fp>,
    next: BTreeMap<(Uid, usize), Fp>,
    power: BTreeMap<Uid, u32>,
    dodges: BTreeSet<Uid>,
    upgraded: BTreeSet<Uid>,
    projectile_force: BTreeMap<u32, Fp>,
    next_cost: Option<i64>,
    fragile: BTreeMap<Uid, (Fp, Fp)>,
    floor: BTreeMap<Uid, (Fp, Fp)>,
    saga: BTreeMap<Uid, Fp>,
    once_windows: BTreeMap<Uid, (EffectBinding, EffectWindow, u32)>,
    down: BTreeSet<Uid>,
    sub: BTreeMap<Uid, Fp>,
    phantom: BTreeSet<Uid>,
    glass: BTreeMap<Uid, Fp>,
    stolen: BTreeMap<Uid, Fp>,
    steals: BTreeMap<(Uid, Uid), (u32, u32, Fp)>,
    hp_lost: BTreeMap<Uid, Vec<u32>>,
    seen: BTreeSet<(Uid, Uid)>,
    dots: BTreeMap<(Uid, Uid), (Fp, Fp, Fp)>,
    decay: BTreeMap<(Uid, Uid), Fp>,
    energy: BTreeMap<Uid, u32>,
    /// veen's FilterBuffToggleChecker: its PeriodicTicker(10), the last
    /// sampled toggle and the ChargeTimeListener's state after its previous
    /// tick (see `small_c_energy_on`).
    energy_toggle: BTreeMap<Uid, (crate::filter_buff_checker::Ticker, bool, bool)>,
    /// The mystic release of this frame: (frame, charges before it).
    energy_release: BTreeMap<Uid, (u32, u32)>,
    last_pos: BTreeMap<usize, crate::data::Cell>,
    sui: Option<(Fp, Fp)>,
}
impl<S: Sink> Battle<S> {
    /// Snapshot for callers that mutate the battle while iterating: the
    /// template's shared table (perf: no per-call deep clone), same plans,
    /// order and alive / disappeared gate as `small_c_plans_ref`.
    fn small_c_plans(&self, o: Uid) -> crate::plan_table::View<Plan> {
        if !self.world.alive[o as usize] || self.world.disappeared[o as usize] {
            return crate::plan_table::View::empty();
        }
        self.world.op[o as usize]
            .as_ref()
            .map_or_else(crate::plan_table::View::empty, |c| self.ops[c.template as usize].small_c_talents.view())
    }
    /// Borrowed view of the same plans: read-only (`&self`) callers iterate
    /// in place instead of deep-cloning every Plan (perf only, same order).
    fn small_c_plans_ref(&self, o: Uid) -> &[Plan] {
        if !self.world.alive[o as usize] || self.world.disappeared[o as usize] {
            return &[];
        }
        self.world.op[o as usize]
            .as_ref()
            .map_or(&[][..], |c| &self.ops[c.template as usize].small_c_talents[..])
    }
    fn small_c_active(&self, o: Uid) -> bool {
        self.world.op[o as usize]
            .as_ref()
            .and_then(|c| c.skill)
            .is_some_and(|s| s.active.is_some())
    }
    fn small_c_prof(&self, t: Uid, p: &str) -> bool {
        p.is_empty()
            || self.world.op[t as usize]
                .as_ref()
                .is_some_and(|c| self.ops[c.template as usize].profession == p)
    }
    fn small_c_tag(&self, t: Uid, p: &Plan) -> bool {
        p.tag.is_empty()
            || self.world.unit_meta[t as usize]
                .filter_tags
                .contains(&p.tag)
            || p.groups
                .get(&self.world.unit_meta[t as usize].id)
                .is_some_and(|s| s.contains(&p.tag))
    }
    fn small_c_range(&self, o: Uid, t: Uid) -> bool {
        let Some(c) = self.world.op[o as usize].as_ref() else {
            return false;
        };
        let cell = World::cell_of(self.world.pos[t as usize]);
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return false;
        }
        let n = (cell.row * self.level.width + cell.col) as usize;
        c.range_bits
            .get(n / 64)
            .is_some_and(|b| b & (1 << (n % 64)) != 0)
    }
    fn small_c_near(&self, o: Uid, t: Uid, diagonal: bool) -> bool {
        let a = World::cell_of(self.world.pos[o as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        let r = (a.row - b.row).abs();
        let c = (a.col - b.col).abs();
        if diagonal {
            r.max(c) <= 1
        } else {
            r + c == 1
        }
    }
    fn small_c_hp(&self, o: Uid) -> Fp {
        self.world.hp[o as usize]
            .div(self.world.stats[o as usize].max_hp.max(Fp::ONE))
            .clamp(Fp::ZERO, Fp::ONE)
    }
    fn small_c_age(&self, o: Uid) -> Fp {
        self.play_time - self.world.op[o as usize].as_ref().unwrap().deployed_at
    }
    fn small_c_unhurt(&self, o: Uid) -> Fp {
        self.play_time
            - self
                .small_c_runtime
                .last_damage
                .get(&o)
                .copied()
                .unwrap_or(self.world.op[o as usize].as_ref().unwrap().deployed_at)
    }
    fn small_c_buff(
        &mut self,
        o: Uid,
        t: Uid,
        i: usize,
        mods: Mods,
        want: &mut BTreeSet<(Uid, usize, Uid)>,
    ) {
        self.small_c_buff_flags(o, t, i, mods, 0, want);
    }
    fn small_c_buff_flags(
        &mut self,
        o: Uid,
        t: Uid,
        i: usize,
        mods: Mods,
        flags: u32,
        want: &mut BTreeSet<(Uid, usize, Uid)>,
    ) {
        if mods.is_empty() && flags == 0 {
            return;
        }
        let k = (o, i, t);
        want.insert(k);
        if let Some(&b) = self.small_c_runtime.held.get(&k) {
            if !self.buffs.insts[b as usize].finished
                && self.buffs.spec_of(b).mods == mods
                && self.buffs.spec_of(b).abnormal == flags
            {
                return;
            }
            self.remove_buff(b, "small_c_changed");
        }
        let mut spec = BuffSpec::simple(
            format!("small_c:{o}:{i}:{t}"),
            SourceKind::Talent,
            None,
            mods,
        );
        if self.evidence.is_some() && self.small_c_plans_ref(o).get(i).is_some_and(|p| p.kind == Kind::Energy) {
            let transposed = self.small_c_runtime.energy_toggle.get(&o).map(|t| t.1).unwrap_or_else(|| self.small_c_energy_count(o)
                >= self.small_c_plans_ref(o)[i].trait_bb["merge_cnt"].floor_int() as u32);
            spec.evidence = self.energy_attribute_binding(o, transposed);
        }
        // This producer owns only modifiers/flags: no graph, Effect or
        // Ability-event subscriptions are installed on these attribute Buffs.
        spec.native_ability_events_empty = true;
        spec.trigger_actions_known_empty = true;
        spec.abnormal = flags;
        spec.native_abnormal_flags = Ok(if flags & crate::buff::ABN_INVISIBLE != 0 {
            1i64 << 9
        } else {
            0
        } | if flags & crate::buff::ABN_CAMOUFLAGE != 0 {
            1i64 << 17
        } else {
            0
        });
        if flags & crate::buff::ABN_HEAL_FREE != 0 {
            spec.native_abnormal_flags = Ok(spec.native_abnormal_flags.unwrap_or(0) | (1i64 << 7));
        }
        let spec = self.buffs.register(spec);
        if let Some(b) = self.add_buff(spec, t, Some(o)) {
            self.small_c_runtime.held.insert(k, b);
        }
    }
    pub(crate) fn tick_small_c_talents(&mut self) {
        let ops: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|o| self.world.alive[*o as usize] && !self.world.disappeared[*o as usize])
            .collect();
        let mut want = BTreeSet::new();
        for &o in &ops {
            if let Some((_, window, id)) = self.small_c_runtime.once_windows.get(&o) {
                let inst = self.buffs.insts[*id as usize];
                if inst.finished {
                    if inst.remaining != Some(Fp::ZERO) {
                        self.small_c_once_endpoint(o, true);
                    } else if self.play_time >= window.deadline {
                        self.small_c_once_endpoint(o, false);
                    }
                }
            }
            for (i, p) in self.small_c_plans(o).into_iter().enumerate() {
                let current = self.world.hp[o as usize];
                let next = self.small_c_before_hp(o, current);
                if next != current {
                    self.world.hp[o as usize] = next;
                }
                let mut mods = vec![];
                match p.kind {
                    Kind::Berserk => {
                        // Text specifies both endpoints; assume a linear gain between full HP and min_hp_ratio.
                        let f = (Fp::ONE - self.small_c_hp(o))
                            .div(Fp::ONE - p.v("min_hp_ratio"))
                            .clamp(Fp::ZERO, Fp::ONE);
                        for (k, a, item) in [
                            ("min_atk", Attr::Atk, FormulaItem::Multiplier),
                            ("min_def", Attr::Def, FormulaItem::Multiplier),
                            ("min_attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
                            (
                                "min_magic_resistance",
                                Attr::MagicResistance,
                                FormulaItem::Addition,
                            ),
                            (
                                "min_sp_recovery_per_sec",
                                Attr::SpRecoveryPerSec,
                                FormulaItem::Addition,
                            ),
                        ] {
                            if let Some(v) = p.bb.get(k) {
                                mods.push((a, item, v.mul(f)));
                            }
                        }
                    }
                    Kind::Isolated => {
                        if !ops
                            .iter()
                            .any(|&t| t != o && self.small_c_near(o, t, false))
                        {
                            mods = p.mods();
                        }
                    }
                    Kind::Highland => {
                        let c = World::cell_of(self.world.pos[o as usize]);
                        let n = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                            .iter()
                            .filter(|&&(r, col)| {
                                let (r, col) = (c.row + r, c.col + col);
                                r >= 0
                                    && col >= 0
                                    && r < self.level.height
                                    && col < self.level.width
                                    && self.level.tiles[(r * self.level.width + col) as usize]
                                        .height_type
                                        > 0
                            })
                            .count();
                        if n >= p.v("cnt").floor_int() as usize {
                            mods = p.mods();
                        }
                    }
                    Kind::NearbyResistance => {
                        let x = p.v("baslin_t[self].magic_resistance")
                            + if ops.iter().any(|&t| {
                                t != o
                                    && self.world.unit_meta[t as usize].actual_character
                                    && self.small_c_near(o, t, true)
                            }) {
                                p.v("baslin_t[ally].magic_resistance")
                            } else {
                                Fp::ZERO
                            };
                        mods.push((Attr::MagicResistance, FormulaItem::Addition, x));
                    }
                    Kind::ProfessionAura => {
                        if ops
                            .iter()
                            .filter(|&&t| self.small_c_prof(t, &p.profession))
                            .count()
                            >= 2
                        {
                            for &t in &ops {
                                if self.small_c_prof(t, &p.profession) {
                                    self.small_c_buff(o, t, i, p.mods(), &mut want);
                                }
                            }
                        }
                    }
                    Kind::SkillGroup => {
                        if self.small_c_active(o) {
                            for &t in &ops {
                                if p.text.contains("所有场上") || self.small_c_tag(t, &p) {
                                    let factor =
                                        if p.text.contains("翻倍") && self.small_c_tag(t, &p) {
                                            p.v("scale_bonus")
                                        } else {
                                            Fp::ONE
                                        };
                                    self.small_c_buff(
                                        o,
                                        t,
                                        i,
                                        p.mods()
                                            .into_iter()
                                            .map(|(a, f, v)| (a, f, v.mul(factor)))
                                            .collect(),
                                        &mut want,
                                    );
                                }
                            }
                        }
                    }
                    Kind::RandomStats | Kind::RandomProtect => {
                        let k = (o, i);
                        let protect = p.kind == Kind::RandomProtect;
                        let mut chosen = self
                            .small_c_runtime
                            .choices
                            .get(&k)
                            .cloned()
                            .unwrap_or_default();
                        chosen.retain(|&t| {
                            self.world.alive[t as usize] && (!protect || self.small_c_range(o, t))
                        });
                        let eligible: Vec<_> = ops
                            .iter()
                            .copied()
                            .filter(|&t| {
                                t != o
                                    && self.small_c_prof(t, &p.profession)
                                    && self.small_c_tag(t, &p)
                                    && (!protect || self.small_c_range(o, t))
                                    && !chosen.contains(&t)
                            })
                            .collect();
                        let mut pool = eligible;
                        let cap = if protect { 2 } else { 1 };
                        // Text does not specify tie ordering: sample without replacement from current live eligible units.
                        while chosen.len() < cap && !pool.is_empty() {
                            let j = (self.rng.next_f64() * pool.len() as f64) as usize;
                            chosen.push(pool.remove(j));
                        }
                        self.small_c_runtime.choices.insert(k, chosen.clone());
                        if !protect && (!p.text.contains("自身和其") || !chosen.is_empty()) {
                            mods = p.mods();
                        }
                        for t in chosen {
                            if !protect {
                                self.small_c_buff(o, t, i, p.mods(), &mut want);
                            }
                        }
                    }
                    Kind::RandomOne => {
                        // PassiveOneOfBuffAbility (_selectMethod RANDOM=0) GetPassiveBuffs:
                        // BattleController.randomImp.Uniform(_buffs), one draw, index into the
                        // prefab _buffs array. char_109_fmout/Talents/1 _buffs native order is
                        // [ATTACK_SPEED ADDITION, ATK MULTIPLIER, MAX_HP MULTIPLIER]; p.mods is
                        // a canonical atk/def/max_hp/attack_speed order and must not be indexed.
                        let choices = [
                            (Attr::AttackSpeed, FormulaItem::Addition, p.v("attack_speed")),
                            (Attr::Atk, FormulaItem::Multiplier, p.v("atk")),
                            (Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")),
                        ];
                        let k = (o, i);
                        let j = if let Some(&j) = self.small_c_runtime.one.get(&k) {
                            j
                        } else {
                            let j = ((self.rng.next_f64() * choices.len() as f64) as usize)
                                .min(choices.len() - 1);
                            self.small_c_runtime.one.insert(k, j);
                            j
                        };
                        mods = vec![choices[j]];
                    }
                    Kind::SkillChoice => {
                        if p.skill == 1 {
                            mods = p.mods();
                        }
                    }
                    Kind::Unharmed => {
                        if self.small_c_unhurt(o) >= p.v("delay") {
                            mods = p.mods();
                        }
                    }
                    Kind::HealOutput => {
                        mods = p.mods();
                    }
                    Kind::Reflect => {
                        if let Some(v) = p.bb.get("magic_resistance") {
                            mods.push((Attr::MagicResistance, FormulaItem::Addition, *v));
                        }
                    }
                    Kind::WeakAttack | Kind::DroneSlow => {
                        mods = p.mods();
                    }
                    Kind::NeuralKillAttack => {
                        mods.push((
                            Attr::Atk,
                            FormulaItem::Multiplier,
                            p.v(if self.small_c_runtime.upgraded.contains(&o) {
                                "atk_bonus"
                            } else {
                                "atk"
                            }),
                        ));
                    }
                    Kind::SkillHide if self.small_c_active(o) => {
                        let mut m = p.mods();
                        m.push((Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO));
                        self.small_c_buff_flags(o, o, i, m, crate::buff::ABN_CAMOUFLAGE, &mut want);
                    }
                    Kind::IdleHide => {
                        if self
                            .small_c_runtime
                            .last_spell
                            .get(&o)
                            .is_none_or(|last| self.play_time - *last >= p.v("delay"))
                        {
                            self.small_c_buff_flags(
                                o,
                                o,
                                i,
                                vec![],
                                crate::buff::ABN_INVISIBLE,
                                &mut want,
                            );
                        }
                    }
                    Kind::BlockSpeed => {
                        let enemies = self.small_c_blockees(o);
                        let factor = if p.text.contains("翻倍")
                            && self.live_hostiles().iter()
                                .filter(|&&t| {
                                    self.world.alive[t as usize] && self.small_c_near(o, t, true)
                                })
                                .count()
                                == 1
                        {
                            Fp::from_int(2)
                        } else {
                            Fp::ONE
                        };
                        let factor = factor.mul(if self.small_c_active(o) {
                            p.bb.get("skill_block_scale").copied().unwrap_or(Fp::ONE)
                        } else {
                            Fp::ONE
                        });
                        if !enemies.is_empty() {
                            if let Some(v) = p
                                .bb
                                .iter()
                                .find(|(k, _)| k.contains("[self]") && k.ends_with("attack_speed"))
                                .map(|(_, v)| *v)
                            {
                                mods.push((
                                    Attr::AttackSpeed,
                                    FormulaItem::Addition,
                                    v.mul(factor),
                                ));
                            }
                        }
                        let value = p.bb.get("attack_speed").copied().or_else(|| {
                            p.bb.iter()
                                .find(|(k, _)| k.contains("[enemy]") && k.ends_with("attack_speed"))
                                .map(|(_, v)| *v)
                        });
                        if let Some(v) = value {
                            for t in enemies {
                                self.small_c_buff(
                                    o,
                                    t,
                                    i,
                                    vec![(Attr::AttackSpeed, FormulaItem::Addition, v.mul(factor))],
                                    &mut want,
                                );
                            }
                        }
                    }
                    Kind::Elysium if self.small_c_active(o) => {
                        for &t in &ops {
                            if self.small_c_prof(t, "SNIPER") {
                                self.small_c_buff(
                                    o,
                                    t,
                                    i,
                                    vec![(
                                        Attr::AttackSpeed,
                                        FormulaItem::Addition,
                                        p.v("attack_speed"),
                                    )],
                                    &mut want,
                                );
                            }
                        }
                    }
                    Kind::MapSp
                        if self
                            .level
                            .rune_map_data
                            .as_ref()
                            .and_then(|m| m["tags"].as_array())
                            .is_some_and(|tags| {
                                tags.iter().any(|t| {
                                    t.as_str()
                                        .is_some_and(|t| p.map_tags.iter().any(|k| k == t))
                                })
                            }) =>
                    {
                        for &t in &ops {
                            if self.world.unit_meta[t as usize].actual_character
                                && self.small_c_range(o, t)
                            {
                                self.small_c_buff(
                                    o,
                                    t,
                                    i,
                                    vec![(
                                        Attr::SpRecoveryPerSec,
                                        FormulaItem::Addition,
                                        p.v("sp_recovery_per_sec"),
                                    )],
                                    &mut want,
                                );
                            }
                        }
                    }
                    Kind::CountHeal
                        if ops
                            .iter()
                            .filter(|&&t| self.world.unit_meta[t as usize].actual_character)
                            .count()
                            >= p.v("cnt").floor_int() as usize
                            && !(self.small_c_active(o)
                                && p.bb.contains_key("count_heal_in_skill")) =>
                    {
                        mods.push((
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            FormulaItem::Addition,
                            p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                        ));
                        if self.small_c_due(o, i, p.v("interval")) {
                            self.healing_element(
                                o,
                                o,
                                self.world.stats[o as usize]
                                    .max_hp
                                    .mul(p.v("ep_heal_ratio")),
                            );
                        }
                    }
                    Kind::CostRegen if self.small_c_unhurt(o) >= p.v("interval") => {
                        mods.push((
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            FormulaItem::Addition,
                            p.v("vulpis_t_2[heal][interval].hp_recovery_per_sec_by_max_hp_ratio"),
                        ));
                    }
                    Kind::BlockBurn | Kind::BlockElement => {
                        if self.small_c_due(o, i, Fp::ONE) {
                            for t in self.small_c_blockees(o) {
                                if p.kind == Kind::BlockBurn {
                                    self.deal_damage(
                                        o,
                                        t,
                                        self.world.stats[o as usize]
                                            .atk
                                            .mul(p.v("yu_t_1[enemy].atk_scale")),
                                        DamageType::Magical,
                                        Fp::ZERO,
                                        Fp::ZERO,
                                    );
                                    self.element_damage(
                                        o,
                                        t,
                                        3,
                                        p.v("yu_t_1[enemy].ep_damage_ratio"),
                                    );
                                } else {
                                    self.element_damage(o, t, 1, p.v("ep_damage_ratio"));
                                }
                            }
                        }
                    }
                    Kind::QuietCure => {
                        let start = self
                            .small_c_runtime
                            .last_damage
                            .get(&o)
                            .copied()
                            .unwrap_or(self.world.op[o as usize].as_ref().unwrap().deployed_at);
                        let next = self
                            .small_c_runtime
                            .next
                            .entry((o, i))
                            .or_insert(start + p.v("stack_time"));
                        if *next < start + p.v("stack_time") {
                            *next = start + p.v("stack_time");
                        }
                        if self.play_time >= *next {
                            *next += p.v("stack_time");
                            let lo = p.v("heal_atk_scale_min").floor_int();
                            let hi = p.v("heal_atk_scale_max").floor_int();
                            let n = lo + (self.rng.next_f64() * (hi - lo) as f64) as i64;
                            self.heal_ex(
                                Some(o),
                                o,
                                self.world.stats[o as usize].atk.mul(Fp::from_ratio(n, 100)),
                                true,
                            );
                            self.small_c_runtime.dodges.insert(o);
                        }
                    }
                    Kind::Down if self.small_c_runtime.down.contains(&o) => {
                        self.small_c_buff_flags(
                            o,
                            o,
                            i,
                            vec![],
                            crate::buff::ABN_HEAL_FREE,
                            &mut want,
                        );
                        self.world.hp[o as usize] = (self.world.hp[o as usize]
                            + self.world.stats[o as usize]
                                .max_hp
                                .mul(p.v("hp_recovery_per_sec_by_max_hp_ratio"))
                                .mul(self.dt))
                        .min(self.world.stats[o as usize].max_hp);
                        if self.world.hp[o as usize] >= self.world.stats[o as usize].max_hp {
                            self.small_c_runtime.down.remove(&o);
                            for t in self.live_hostiles() {
                                if self.world.alive[t as usize]
                                    && crate::route::distance(
                                        self.world.pos[o as usize],
                                        self.world.pos[t as usize],
                                    ) <= Fp::from_data(1.5)
                                {
                                    self.literal_cc_status(o, t, "stun", p.v("stun"));
                                }
                            }
                        }
                    }
                    Kind::MinusHp if self.world.hp[o as usize] <= Fp::ZERO => {
                        self.small_c_buff_flags(
                            o,
                            o,
                            i,
                            vec![],
                            crate::buff::ABN_HEAL_FREE,
                            &mut want,
                        );
                        if self.small_c_unhurt(o) >= p.v("hsgma2_t_1[heal].interval") {
                            self.world.hp[o as usize] += self.world.stats[o as usize]
                                .max_hp
                                .mul(p.v("hsgma2_t_1[heal].hp_recovery_per_sec_by_max_hp_ratio"))
                                .mul(self.dt);
                        }
                    }
                    Kind::DollHeal | Kind::Hologram => {
                        if let Some(end) = self.small_c_runtime.sub.get(&o).copied() {
                            if self.play_time >= end {
                                self.small_c_runtime.sub.remove(&o);
                                self.world.hp[o as usize] = self.world.stats[o as usize].max_hp;
                            } else {
                                mods.push((Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO));
                                if p.kind == Kind::DollHeal {
                                    mods.push((
                                        Attr::HpRecoveryPerSecByMaxHpRatio,
                                        FormulaItem::Addition,
                                        p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                                    ));
                                }
                            }
                        }
                    }
                    Kind::Energy if self.small_c_tv_energy(o).is_none() => {
                        let merge = p.trait_bb["merge_cnt"].floor_int() as u32;
                        match self.small_c_energy_on(o, merge) {
                            None => {}
                            Some(true) => mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk"))),
                            Some(false) => mods.push((
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                p.v("attack_speed"),
                            )),
                        }
                    }
                    Kind::Snow => {
                        if self.small_c_due(o, i, p.v("interval")) {
                            let talent = crate::crowd_displacement::SnowTalent {
                                damage: p.v("talent_magic_scale"),
                                slow: p.v("move_speed"),
                                max_layers: p.v("max_cast_cnt").floor_int() as usize,
                            };
                            for row in 0..self.level.height {
                                for col in 0..self.level.width {
                                    let cell = crate::data::Cell { row, col };
                                    let pos = (Fp::from_int(col as i64), Fp::from_int(row as i64));
                                    let tile =
                                        &self.level.tiles[(row * self.level.width + col) as usize];
                                    if tile.height_type == 0
                                        && tile.walkable()
                                        && self.small_c_grid(o, pos)
                                    {
                                        self.add_active_snow(
                                            o,
                                            cell,
                                            talent.clone(),
                                            false,
                                            Fp::ZERO,
                                            Fp::ZERO,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    Kind::Shu => {
                        // char_2025_shu Talents/2: ProfessionCntToggleChecker
                        // (`_professionMask` 639, `_minCount` 3) and the
                        // GlobalAuraAbility TargetValidator (targetSide 1
                        // ally, professionMask 639: no TOKEN 128 / TRAP 256).
                        // Device s6 (P3 trace 20261119-005219) f1058:
                        // shu_t_2[different_profession] on headbr / thorns /
                        // shu only, the enemy-side trap_109_smrbox kept
                        // 15000 / 15000 (the sim gave them max_hp x 1.12).
                        let eligible = |t: Uid| {
                            self.world.unit_meta[t as usize].actual_character
                                && self.world.side[t as usize] == self.world.side[o as usize]
                                && self.world.op[t as usize].as_ref().is_some_and(|c| crate::template::profession_bit(&self.ops[c.template as usize].profession) & 639 != 0)
                        };
                        let mut counts = BTreeMap::new();
                        for &t in &ops {
                            if eligible(t) {
                                if let Some(c) = self.world.op[t as usize].as_ref() {
                                    *counts
                                        .entry(self.ops[c.template as usize].profession.clone())
                                        .or_insert(0) += 1;
                                }
                            }
                        }
                        let targets: Vec<Uid> = ops.iter().copied().filter(|&t| eligible(t)).collect();
                        for t in targets {
                            let mut m = vec![];
                            if counts.len() >= 3 {
                                m.push((Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")));
                            }
                            if counts.values().any(|n| *n >= 3) {
                                m.push((
                                    Attr::AttackSpeed,
                                    FormulaItem::Addition,
                                    p.v("attack_speed"),
                                ));
                            }
                            self.small_c_buff(o, t, i, m, &mut want);
                        }
                    }
                    Kind::ShieldToken => {
                        let tokens: Vec<_> = ops
                            .iter()
                            .copied()
                            .filter(|&t| self.world.unit_meta[t as usize].token_host == Some(o))
                            .collect();
                        if let Some(&t) = tokens.first() {
                            self.face_to_target(o, t);
                            let facing = self.world.op[o as usize].as_ref().unwrap().range_dir;
                            let (back_r, back_c) = super::deploy::rotate(0, -1, facing);
                            let here = World::cell_of(self.world.pos[o as usize]);
                            for &a in &ops {
                                let cell = World::cell_of(self.world.pos[a as usize]);
                                if a == o
                                    || (cell.row == here.row + back_r
                                        && cell.col == here.col + back_c)
                                {
                                    self.small_c_buff(
                                        o,
                                        a,
                                        i,
                                        vec![(Attr::Def, FormulaItem::Multiplier, p.v("def"))],
                                        &mut want,
                                    );
                                }
                            }
                        }
                    }
                    Kind::ShadowToken => {
                        if ops.iter().any(|&t| {
                            self.world.unit_meta[t as usize].token_host == Some(o)
                                && self.small_c_near(o, t, true)
                        }) {
                            self.small_c_buff_flags(
                                o,
                                o,
                                i,
                                vec![],
                                crate::buff::ABN_CAMOUFLAGE,
                                &mut want,
                            );
                        }
                    }
                    Kind::LoseSpeed => {
                        if !self.small_c_runtime.damaged.contains(&o) {
                            mods = p.mods();
                        }
                    }
                    _ => {}
                }
                self.small_c_buff(o, o, i, mods, &mut want);
            }
        }
        self.small_c_special_tick(&ops);
        let stale: Vec<_> = self
            .small_c_runtime
            .held
            .keys()
            .copied()
            .filter(|k| !want.contains(k))
            .collect();
        for k in stale {
            let b = self.small_c_runtime.held.remove(&k).unwrap();
            self.remove_buff(b, "small_c_condition_end");
        }
    }
    pub(crate) fn small_c_taken(&mut self, t: Uid, amount: Fp) {
        if amount > Fp::ZERO {
            self.small_c_runtime.last_damage.insert(t, self.play_time);
            self.small_c_runtime.damaged.insert(t);
        }
    }
    pub(crate) fn small_c_evade(&mut self, t: Uid, dt: DamageType) -> bool {
        if !matches!(dt, DamageType::Physical | DamageType::Magical) {
            return false;
        }
        for p in self.small_c_plans(t) {
            if p.kind == Kind::OnceEvade
                && dt == DamageType::Physical
                && self
                    .small_c_runtime
                    .saga
                    .get(&t)
                    .is_some_and(|end| self.play_time < *end)
                && self.rng.next_f64() < p.v("prob").to_f64()
            {
                return true;
            }
            if p.kind == Kind::QuietCure && self.small_c_runtime.dodges.remove(&t) {
                return true;
            }
            if p.kind == Kind::QuietDodge {
                let last = self
                    .small_c_runtime
                    .last_attacked
                    .get(&t)
                    .copied()
                    .unwrap_or(self.world.op[t as usize].as_ref().unwrap().deployed_at);
                self.small_c_runtime.last_attacked.insert(t, self.play_time);
                if self.play_time - last >= p.v("stack_time") {
                    return true;
                }
            }
            if p.kind == Kind::TerrainGuard
                && dt == DamageType::Physical
                && self.small_c_high_side(t)
                && self.rng.next_f64() < p.v("prob").to_f64()
            {
                return true;
            }
            if p.kind == Kind::SkillChoice
                && p.skill == 0
                && self.rng.next_f64() < p.v("prob").to_f64()
            {
                return true;
            }
        }
        false
    }
    pub(crate) fn small_c_scale(&self, t: Uid, dt: DamageType) -> Fp {
        if !matches!(dt, DamageType::Physical | DamageType::Magical) {
            return Fp::ONE;
        }
        let mut best = Fp::ZERO;
        for (&(o, i), targets) in &self.small_c_runtime.choices {
            if targets.contains(&t) {
                if let Some(p) = self.small_c_plans_ref(o).get(i) {
                    if p.kind == Kind::RandomProtect && self.small_c_range(o, t) {
                        best = best.max(p.v("damage_resistance"));
                    }
                }
            }
        }
        for p in self.small_c_plans_ref(t) {
            if p.kind == Kind::BlockBurn && !self.small_c_blockees(t).is_empty() {
                best = best.max(p.v("damage_resistance"));
            }
        }
        (Fp::ONE - best).mul(
            self.small_c_runtime
                .fragile
                .get(&t)
                .filter(|(_, end)| self.play_time < *end)
                .map_or(Fp::ONE, |(v, _)| *v),
        )
    }
}

// [STUB FilterByTargetMassLevel / InverseDamage / ModifierScaleUp]
impl<S: Sink> Battle<S> {
    fn small_c_mass(&self, t: Uid) -> i64 {
        self.effective_enemy_mass(t)
    }
    pub(crate) fn small_c_pen(&self, s: Option<Uid>, t: Uid, dt: DamageType) -> (Fp, Fp) {
        if dt != DamageType::Physical {
            return (Fp::ZERO, Fp::ZERO);
        }
        let (mut ratio, mut fixed) = (Fp::ZERO, Fp::ZERO);
        if let Some(s) = s {
            for p in self.small_c_plans_ref(s) {
                if p.kind == Kind::HeavyPen && self.small_c_mass(t) >= p.v("value").floor_int() {
                    ratio += p.bb.get("def_penetrate").copied().unwrap_or(Fp::ZERO);
                    fixed += p.bb.get("def_penetrate_fixed").copied().unwrap_or(Fp::ZERO);
                }
            }
        }
        (ratio, fixed)
    }
    pub(crate) fn small_c_atk(&self, s: Option<Uid>, t: Uid, v: Fp) -> Fp {
        let mut x = v;
        if let Some(s) = s {
            for p in self.small_c_plans_ref(s) {
                if p.kind == Kind::LightAttack && self.small_c_mass(t) <= p.v("value").floor_int() {
                    x = x.mul(p.v("atk_scale"));
                }
            }
        }
        x
    }
    pub(crate) fn small_c_heal_scale(&mut self, s: Option<Uid>, t: Uid) -> Fp {
        let mut x = Fp::ONE;
        for p in self.small_c_plans_ref(t) {
            if p.kind == Kind::HealReceived {
                x = x.mul(if self.small_c_hp(t) < p.v("hp_ratio") {
                    p.v("heal_scale_2")
                } else {
                    p.v("heal_scale_1")
                });
            }
        }
        if let Some(s) = s {
            for p in self.small_c_plans_ref(s) {
                match p.kind {
                    Kind::HealOutput => x = x.mul(p.v("heal_scale")),
                    Kind::HealRest => {
                        let last = self
                            .small_c_runtime
                            .last_heal
                            .get(&s)
                            .copied()
                            .unwrap_or(self.world.op[s as usize].as_ref().unwrap().deployed_at);
                        if self.play_time - last >= p.v("delay") {
                            x = x.mul(p.v("heal_scale_2"));
                        }
                    }
                    _ => {}
                }
            }
            self.small_c_runtime.last_heal.insert(s, self.play_time);
        }
        x
    }
    pub(crate) fn small_c_after_heal(&mut self, s: Option<Uid>, t: Uid, amount: Fp, pre: Fp) {
        if let Some(s) = s {
            for p in self.small_c_plans(s) {
                if p.kind == Kind::Overheal {
                    let extra = (pre + amount - self.world.stats[t as usize].max_hp).max(Fp::ZERO);
                    if extra > Fp::ZERO {
                        self.stack_healing_shield_from(
                            s,
                            t,
                            extra,
                            Fp::from_raw(i64::MAX),
                            Fp::from_raw(i64::MAX) - self.play_time,
                        );
                        self.small_c_runtime.decay.insert((s, t), -p.v("dec_rate"));
                    }
                }
                if p.kind == Kind::HealShare && t != s {
                    self.heal_ex(Some(s), s, amount.mul(p.v("scale")), true);
                }
            }
        }
    }
    pub(crate) fn small_c_element(&mut self, t: Uid, e: u8, v: Fp) -> Fp {
        let mut x = v;
        for p in self.small_c_plans(t) {
            match p.kind {
                Kind::ElementGuard => {
                    if let Some(r) = p.bb.get("damage_resistance") {
                        x = x.mul(Fp::ONE - *r);
                        if e == 4 && v > Fp::ZERO {
                            self.modify_entity_sp(t, p.v("sp"), false, "small_c_element");
                        }
                    } else {
                        x = x.mul(Fp::ONE - p.v("ep_damage_resistance[other]"));
                        if e == 2 {
                            x = x.mul(Fp::ONE - p.v("ep_damage_resistance[water]"));
                        }
                    }
                }
                Kind::ErosionStrike => x = x.mul(p.v("ep_damage_scale")),
                _ => {}
            }
        }
        x
    }
    pub(crate) fn small_c_element_heal_scale(&self, s: Uid, t: Uid) -> Fp {
        let mut x = Fp::ONE;
        for p in self.small_c_plans_ref(s) {
            if p.kind == Kind::GroundElementHeal && self.world.motion[t as usize].mode != 1 {
                x = x.mul(p.v("ep_heal_scale"));
            }
        }
        x
    }
    pub(crate) fn small_c_deploy(&mut self, o: Uid) {
        self.small_c_runtime.energy_toggle.remove(&o);
        self.small_c_runtime.energy_release.remove(&o);
        if self.world.unit_meta[o as usize].actual_character {
            self.small_c_runtime.next_cost = None;
        }
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        let cell = World::cell_of(self.world.pos[o as usize]);
        for p in self.small_c_plans(o) {
            if p.kind == Kind::Redeploy {
                if self
                    .small_c_runtime
                    .last_pos
                    .get(&ti)
                    .is_some_and(|c| (c.row - cell.row).abs().max((c.col - cell.col).abs()) <= 1)
                {
                    self.small_c_timed_mod(
                        o,
                        o,
                        "small_c_redeploy_atk",
                        p.v("atk_duration"),
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    );
                }
                self.small_c_runtime.last_pos.insert(ti, cell);
            }
            if p.kind == Kind::ShadowToken {
                if let Some(plan) = self.passive_token_plan(o) {
                    let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
                    for cell in self.summon_free_cells(o, 1) {
                        self.spawn_crowd_token(o, cell, dir, &plan, None);
                    }
                }
            }
            if p.kind == Kind::NextCost {
                self.small_c_runtime.next_cost = Some(p.v("value").floor_int());
            }
        }
    }
    pub(crate) fn small_c_owner_locate(&mut self, owner: Uid) {
        // The RandomSp talent's original Buff has one ON_OWNER_LOCATE row
        // (Buff.OnOwnerLocate 6d42b0): RandomSetter -> ModifySp -> FinishBuff.
        for plan in self.small_c_plans(owner).into_iter().filter(|plan| plan.kind == Kind::RandomSp) {
            let lo = plan.v("sp_min");
            let hi = plan.v("sp_max");
            // RandomSetter 118e010 draws Range(FP,FP): the wrapper narrows
            // the Sample to float32 before FP multiplication. ModifySp
            // 10ed680 reads the result through Blackboard.GetIntOrDefault.
            self.rng_rolls += 1;
            let fraction = Fp::from_f32(self.rng.next_f64() as f32);
            let value = lo + (hi - lo).mul(fraction);
            let sp = Fp::from_int(value.as_f32().floor() as i64);
            self.modify_entity_sp(owner, sp, false, "small_c_locate");
        }
    }
    pub(crate) fn small_c_skill_start(&mut self, o: Uid) {
        *self.small_c_runtime.casts.entry(o).or_default() += 1;
        if self.small_c_runtime.casts[&o] == 1 {
            for p in self.small_c_plans(o) {
                if p.kind == Kind::FirstPower {
                    self.small_c_runtime
                        .power
                        .insert(o, p.v("power_attack_count").floor_int() as u32);
                }
            }
        }
    }
    pub(crate) fn small_c_skill_end(&mut self, o: Uid, why: &str) {
        if why != "time_up" && why != "duration_end" && why != "depleted" {
            return;
        }
        for p in self.small_c_plans(o) {
            if p.kind == Kind::FirstSkillSp
                && self.small_c_runtime.casts.get(&o) == Some(&1)
                && self.small_c_runtime.once.insert((
                    self.world.op[o as usize].as_ref().unwrap().template as Uid,
                    usize::MAX,
                ))
            {
                self.modify_entity_sp(o, p.v("sp"), false, "small_c_first_skill");
            }
        }
    }
    fn small_c_timed_mod(&mut self, o: Uid, t: Uid, key: &str, life: Fp, mods: Mods) {
        let spec = self
            .buffs
            .register(BuffSpec::simple(key, SourceKind::Talent, Some(life), mods));
        self.add_buff(spec, t, Some(o));
    }
    pub(crate) fn small_c_attack_taken(
        &mut self,
        s: Option<Uid>,
        t: Uid,
        dt: DamageType,
        v: Fp,
        attack: bool,
    ) {
        if v <= Fp::ZERO {
            return;
        }
        if attack {
            for p in self.small_c_plans(t) {
                if p.kind == Kind::Hologram && !self.small_c_runtime.sub.contains_key(&t) {
                    self.small_c_runtime
                        .sub
                        .insert(t, self.play_time + Fp::from_int(20));
                    self.small_a_try_doll(t);
                    self.small_c_runtime.phantom.insert(t);
                    if let Some(s) = s {
                        self.small_c_runtime.dots.remove(&(t, s));
                        let until = self.play_time + p.v("duration");
                        self.small_c_runtime
                            .fragile
                            .insert(s, (p.v("damage_scale"), until));
                        self.small_c_reveal(s, p.v("duration"));
                    }
                }
            }
        }
        if attack {
            self.small_c_runtime.last_attacked.insert(t, self.play_time);
        }
        for p in self.small_c_plans(t) {
            match p.kind {
                Kind::HitSp if attack => {
                    self.modify_entity_sp(t, p.v("sp"), false, "small_c_taken");
                    let list: Vec<_> = self
                        .live_ops
                        .iter()
                        .copied()
                        .filter(|&u| {
                            u != t && self.world.alive[u as usize] && self.small_c_near(t, u, true)
                        })
                        .collect();
                    if !list.is_empty() {
                        let u = list[(self.rng.next_f64() * list.len() as f64) as usize];
                        self.modify_entity_sp(u, p.v("sp"), false, "small_c_taken");
                    }
                }
                Kind::Reflect if attack => {
                    if let Some(s) = s.filter(|&s| s != t && self.world.alive[s as usize]) {
                        let on = if p.text.contains("法术攻击") {
                            dt == DamageType::Magical
                        } else if p.text.contains("屏障") {
                            self.healing_shield_from(t, t)
                        } else {
                            !self.small_c_active(t)
                        };
                        if on {
                            self.deal_damage(
                                t,
                                s,
                                self.world.stats[t as usize].atk.mul(p.v("atk_scale")),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                }
                Kind::AttackerDebuff if attack => {
                    if let Some(s) = s {
                        self.small_c_timed_mod(
                            t,
                            s,
                            "small_c_attacker_atk",
                            p.v("duration"),
                            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                        );
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn small_c_after_damage(
        &mut self,
        s: Option<Uid>,
        t: Uid,
        dt: DamageType,
        v: Fp,
        attack: bool,
    ) {
        if attack {
            if let Some(s) = s {
                for p in self.small_c_plans(s) {
                    if p.kind == Kind::HpSteal {
                        self.small_c_steal_hit(s, t, &p);
                    }
                    if p.kind == Kind::DroneSlow && self.rng.next_f64() < p.v("prob").to_f64() {
                        self.literal_cc_status(s, t, "sluggish", p.v("sluggish"));
                    }
                }
            }
        }
        if v <= Fp::ZERO {
            return;
        }
        for p in self.small_c_plans(t) {
            match p.kind {
                Kind::HitHeal => {
                    let value = if self.small_c_hp(t) < p.v("hp_ratio") {
                        p.v("value2")
                    } else {
                        p.v("value1")
                    };
                    let value = value.mul(if self.small_c_active(t) {
                        p.bb.get("skill_heal_scale").copied().unwrap_or(Fp::ONE)
                    } else {
                        Fp::ONE
                    });
                    self.heal_ex(Some(t), t, value, true);
                }
                _ => {}
            }
        }
        if let Some(s) = s {
            for p in self.small_c_plans(s) {
                if p.kind == Kind::FirstSteal {
                    self.small_c_steal_hit(s, t, &p);
                }
                if p.kind == Kind::DamageSlow {
                    let prob = p.v("prob").mul(if self.small_c_active(s) {
                        p.bb.get("skill_prob_scale").copied().unwrap_or(Fp::ONE)
                    } else {
                        Fp::ONE
                    });
                    if self.rng.next_f64() < prob.to_f64() {
                        self.literal_cc_status(s, t, "sluggish", p.v("sluggish"));
                    }
                }
                if p.kind == Kind::ErosionStrike && dt == DamageType::Physical {
                    self.element_damage(s, t, 2, p.v("ep_damage_ratio[trigger]"));
                    self.world.element[t as usize].until[2] =
                        (self.world.element[t as usize].until[2] - p.v("duration_dec"))
                            .max(self.play_time);
                }
            }
        }
    }
}
// [STUB ProbReplaceNextAtkTalent / BuffToOwnerDuringAbility]
// A spell samples once; native hit Buffs/projectile tags retain that decision in flight.
impl<S: Sink> Battle<S> {
    fn small_c_blockees(&self, o: Uid) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize] && self.world.blocked_by[e as usize] == Some(o)
            })
            .collect()
    }
    fn small_c_due(&mut self, o: Uid, i: usize, interval: Fp) -> bool {
        let born = self.world.op[o as usize].as_ref().unwrap().deployed_at;
        let n = self
            .small_c_runtime
            .next
            .entry((o, i))
            .or_insert(born + interval);
        if self.play_time >= *n {
            *n = self.play_time + interval;
            true
        } else {
            false
        }
    }
    fn small_c_high_side(&self, o: Uid) -> bool {
        let cell = World::cell_of(self.world.pos[o as usize]);
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return false;
        };
        let forward = super::deploy::rotate(0, 1, op.range_dir);
        [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter(|d| *d != forward)
            .any(|(r, c)| {
                let (r, c) = (cell.row + r, cell.col + c);
                r >= 0
                    && c >= 0
                    && r < self.level.height
                    && c < self.level.width
                    && self.level.tiles[(r * self.level.width + c) as usize].height_type > 0
            })
    }
    /// P3 (11-19): a later MultiMeleeAttack spell (`recover_sp` off, in the
    /// cast) still calculates damage, so the ProcAttack talents that roll on
    /// ON_CALCULATE_DAMAGE (`per_damage_calc`) roll again; the other small-C
    /// spell hooks belong to the attack and stay with its first spell.
    /// B1 s4 (PC rule-spec): bpipe S3 1049 / 1052 (proc: 1327.42 = 1.3 x 1113.4
    /// - 120) / 1055 and 2478 / 2481 both procs; the battle random stream
    /// stays in step with the device only with a roll per spell.
    pub(crate) fn small_c_later_spell(
        &mut self,
        o: Uid,
        targets: &mut Vec<Uid>,
        cc: &mut Vec<u32>,
    ) -> (Fp, Option<Fp>) {
        let (mut scale, mut force) = (Fp::ONE, None);
        for p in self.small_c_plans(o) {
            if p.kind == Kind::ProcAttack && p.per_damage_calc {
                self.small_c_proc_roll(o, &p, targets, cc, &mut scale, &mut force);
            }
        }
        (scale, force)
    }
    fn small_c_proc_roll(
        &mut self,
        o: Uid,
        p: &crate::talent_small_c::Plan,
        targets: &mut Vec<Uid>,
        cc: &mut Vec<u32>,
        scale: &mut Fp,
        force: &mut Option<Fp>,
    ) {
        if self.rng.next_f64() < p.v("prob").to_f64() {
            *scale = scale.mul(p.v("atk_scale"));
            if let Some(v) = p.bb.get("stun") {
                let s = self.cc_spec("stun", *v);
                cc.push(s);
            }
            if let Some(v) = p.bb.get("force") {
                *force = Some(*v);
            }
            if p.text.contains("额外攻击一个目标") {
                let n = targets.len() + 1;
                for t in self.select_operator_targets(o, n) {
                    if targets.len() >= n {
                        break;
                    }
                    if !targets.contains(&t) {
                        targets.push(t);
                    }
                }
            }
        }
    }
    pub(crate) fn small_c_spell(
        &mut self,
        o: Uid,
        targets: &mut Vec<Uid>,
        cc: &mut Vec<u32>,
    ) -> (Fp, Option<Fp>) {
        let (mut scale, mut force) = (Fp::ONE, None);
        let plans = self.small_c_plans(o);
        for p in plans {
            match p.kind {
                Kind::ProcAttack => self.small_c_proc_roll(o, &p, targets, cc, &mut scale, &mut force),
                Kind::FirstPower => {
                    if self.small_c_runtime.power.get(&o).copied().unwrap_or(0) > 0 {
                        *self.small_c_runtime.power.get_mut(&o).unwrap() -= 1;
                        scale = scale.mul(p.v("power_attack_scale"));
                    }
                }
                Kind::IdleHide => {
                    if self
                        .small_c_runtime
                        .last_spell
                        .get(&o)
                        .is_none_or(|last| self.play_time - *last >= p.v("delay"))
                    {
                        scale = scale.mul(Fp::ONE + p.v("atk"));
                    }
                }
                _ => {}
            }
        }
        self.small_c_runtime.last_spell.insert(o, self.play_time);
        (scale, force)
    }
    pub(crate) fn small_c_tag_projectile(&mut self, force: Option<Fp>) {
        if let Some(f) = force {
            self.small_c_runtime
                .projectile_force
                .insert(self.proj_seq, f);
        }
    }
    pub(crate) fn small_c_projectile_hit(&mut self, id: u32, s: Uid, t: Uid) {
        if let Some(&f) = self.small_c_runtime.projectile_force.get(&id) {
            self.literal_cc_shift(s, t, f, false);
        }
    }
    pub(crate) fn small_c_card_cost_delta(&self,ti:usize)->i64{
        let mut value=self.small_c_runtime.next_cost.unwrap_or(0);
        if self.ops[ti].profession=="SNIPER"{for &o in &self.live_ops{for p in self.small_c_plans_ref(o){if p.kind==Kind::Elysium{value+=p.v("value").floor_int();}}}}
        value
    }
    pub(crate) fn small_c_cost_rate(&self) -> Fp {
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            for p in self.small_c_plans_ref(o) {
                if p.kind == Kind::CostRegen {
                    scale = scale.mul(p.v("delta_cost_increase_time"));
                }
            }
        }
        scale
    }
    pub(crate) fn small_c_unit_finish(&mut self, t: Uid, by: Option<Uid>, code: u8) {
        // [STUB ToggleableOnlyOncePassiveBuffAbility] Actual departure cancels
        // the live evade window, including retreat (not only death).
        self.small_c_once_endpoint(t, true);
        self.small_c_runtime.saga.remove(&t);
        if let Some(ids) = self.small_c_runtime.hp_lost.remove(&t) {
            for id in ids {
                self.remove_buff(id, "small_c_hp_steal_source_leave");
            }
        }
        let pairs: Vec<_> = self
            .small_c_runtime
            .steals
            .keys()
            .copied()
            .filter(|&(o, e)| o == t || e == t)
            .collect();
        for pair in pairs {
            let (a, z, n) = self.small_c_runtime.steals.remove(&pair).unwrap();
            if let Some(v) = self.small_c_runtime.stolen.get_mut(&pair.0) {
                *v = (*v - n).max(Fp::ZERO);
            }
            self.remove_buff(a, "small_c_steal_finish");
            self.remove_buff(z, "small_c_steal_finish");
        }
        if !crate::world::finish::is_death(code) {
            return;
        }
        for o in self.live_ops.clone() {
            for p in self.small_c_plans(o) {
                if p.kind == Kind::BlockKillHeal && self.world.blocked_by[t as usize] == Some(o) {
                    self.heal_ex(
                        Some(o),
                        o,
                        self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")),
                        true,
                    );
                }
                if p.kind == Kind::NeuralKillAttack
                    && by == Some(o)
                    && self.world.element[t as usize].until[1] > self.play_time
                {
                    self.small_c_runtime.upgraded.insert(o);
                }
            }
        }
    }
    pub(crate) fn small_c_weak_dtype(
        &self,
        s: Option<Uid>,
        t: Uid,
        atk: Fp,
        dt: DamageType,
    ) -> DamageType {
        if matches!(dt, DamageType::Physical | DamageType::Magical)
            && s.is_some_and(|s| {
                self.small_c_plans_ref(s)
                    .iter()
                    .any(|p| p.kind == Kind::WeakAttack)
            })
        {
            // Weak-damage glossary says to change type according to DEF/RES; assume the type with the larger formula result.
            let stats = self.world.stats[t as usize];
            let p = super::damage::calculate_damage_internal(
                atk,
                DamageType::Physical,
                stats.def,
                stats.res,
                Fp::ZERO,
                Fp::ZERO,
            );
            let m = super::damage::calculate_damage_internal(
                atk,
                DamageType::Magical,
                stats.def,
                stats.res,
                Fp::ZERO,
                Fp::ZERO,
            );
            if m > p {
                DamageType::Magical
            } else {
                DamageType::Physical
            }
        } else {
            dt
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod once_evade_window_tests {
    use super::*;

    // TEXT "生命值低于40%时，仅一次获得70%物理闪避…持续15秒".
    // Probability-one/zero controls isolate the physical-only deadline gate;
    // the selected production probability is asserted before either control.
    #[test]
    fn selected_once_evade_uses_strict_hp_type_deadline_and_departure() {
        let data = crate::c10e_tests::data().expect("game data");
        let mut snap: crate::snapshot::Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        )).unwrap();
        snap.squad = vec![serde_json::from_value(serde_json::json!({
            "charId":"char_362_saga", "evolvePhase":2, "level":90,
            "mainSkillLvl":10, "skillIndex":0, "potentialRank":0, "favorPoint":0
        })).unwrap()];
        snap.deploy_script.truncate(1);
        snap.deploy_script[0].char_id = "char_362_saga".into();
        snap.deploy_script[0].tick = 0;
        snap.skill_script.clear();
        let mut b = Battle::new_with(data, &snap, crate::event::NullSink, false,
            crate::battle::BattleOpts::default()).unwrap();
        b.cost = 9999;
        for _ in 0..100 { b.tick(); if !b.live_ops.is_empty() { break; } }
        let o = b.live_ops[0];
        let ti = b.world.op[o as usize].as_ref().unwrap().template as usize;
        let mut plans = b.ops[ti].small_c_talents.to_vec();
        let p = plans.iter_mut().find(|p| p.kind == Kind::OnceEvade).unwrap();
        assert_eq!(p.v("duration"), Fp::from_int(15));
        assert_eq!(p.v("prob"), Fp::from_data(0.7));
        let threshold = b.world.stats[o as usize].max_hp.mul(p.v("hp_ratio"));
        p.bb.insert("prob".into(), Fp::ONE);
        b.ops[ti].small_c_talents = plans.into();
        b.small_c_before_hp(o, threshold);
        assert!(!b.small_c_runtime.saga.contains_key(&o));
        assert!(!b.small_c_evade(o, DamageType::Physical));
        b.small_c_before_hp(o, threshold - Fp::ONE);
        let end = b.small_c_runtime.saga[&o];
        assert_eq!(end - b.play_time, Fp::from_int(15));
        assert!(b.small_c_evade(o, DamageType::Physical));
        assert!(!b.small_c_evade(o, DamageType::Magical));
        assert!(!b.small_c_evade(o, DamageType::True));
        b.ops[ti].small_c_talents.iter_mut().find(|p| p.kind == Kind::OnceEvade)
            .unwrap().bb.insert("prob".into(), Fp::ZERO);
        assert!(!b.small_c_evade(o, DamageType::Physical));
        b.ops[ti].small_c_talents.iter_mut().find(|p| p.kind == Kind::OnceEvade)
            .unwrap().bb.insert("prob".into(), Fp::ONE);
        b.play_time = end - Fp::from_raw(1);
        assert!(b.small_c_evade(o, DamageType::Physical));
        b.play_time = end;
        assert!(!b.small_c_evade(o, DamageType::Physical));
        b.small_c_before_hp(o, Fp::ONE);
        assert_eq!(b.small_c_runtime.saga[&o], end, "cannot trigger twice");
        b.small_c_unit_finish(o, None, crate::world::finish::WITHDRAW);
        assert!(!b.small_c_runtime.saga.contains_key(&o));
    }
}
// [STUB ToggleableOnlyOncePassiveBuffAbility / SetMaxMinusHpRatio / StealAttributeAbility]
impl<S: Sink> Battle<S> {
    fn small_c_once_endpoint(&mut self, o: Uid, cancel: bool) {
        if let Some((binding, mut window, _)) = self.small_c_runtime.once_windows.remove(&o) {
            window.phase = if !cancel && self.play_time >= window.deadline {
                WindowPhase::End
            } else { WindowPhase::Cancel };
            self.evidence_window(o, o, &binding, window);
        }
    }
    fn small_c_grid(&self, o: Uid, pos: (Fp, Fp)) -> bool {
        let c = World::cell_of(pos);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let n = (c.row * self.level.width + c.col) as usize;
        self.world.op[o as usize].as_ref().is_some_and(|c| {
            c.range_bits
                .get(n / 64)
                .is_some_and(|b| b & (1 << (n % 64)) != 0)
        })
    }
    pub(crate) fn small_c_before_hp(&mut self, t: Uid, mut next: Fp) -> Fp {
        let max = self.world.stats[t as usize].max_hp;
        if self.small_c_runtime.phantom.remove(&t) {
            return max;
        }
        // Perf: only these kinds act below; skip the plan snapshot otherwise.
        let acts = self.small_c_plans_ref(t).iter().any(|p| {
            matches!(p.kind, Kind::OnceFloor | Kind::OnceEvade | Kind::Down | Kind::DollHeal)
        });
        for (i, p) in if acts { self.small_c_plans(t) } else { crate::plan_table::View::empty() }.into_iter().enumerate() {
            match p.kind {
                Kind::OnceFloor => {
                    if next < max.mul(p.v("hp_ratio")) && self.small_c_runtime.once.insert((t, i)) {
                        next = (next + max.mul(p.v("huang_t_1[heal].hp_ratio")))
                            .max(max.mul(p.v("huang_t_1[lock].min_hp_ratio")));
                        self.small_c_runtime.floor.insert(
                            t,
                            (
                                self.play_time + p.v("huang_t_1[lock].duration"),
                                max.mul(p.v("huang_t_1[lock].min_hp_ratio")),
                            ),
                        );
                    }
                }
                Kind::OnceEvade => {
                    let below = next < max.mul(p.v("hp_ratio"));
                    // [STUB ToggleableOnlyOncePassiveBuffAbility] Observe the
                    // actual threshold checkpoint, including a known false gate.
                    // An unavailable HP denominator supplies no false evidence.
                    let binding = if self.evidence.is_some() && max > Fp::ZERO {
                            p.source_talent.and_then(|index| {
                                let op = self.world.op[t as usize].as_ref()?;
                                let mut binding = EffectBinding::talent(&self.ops[op.template as usize].char_id,
                                    index, "ToggleableOnlyOncePassiveBuffAbility.OnceEvade");
                                binding.condition = Some(EffectCondition::compare("hp_ratio", next.div(max),
                                    "lt", "hp_ratio", below));
                                binding.attributes.push(AttributeBinding::direct(
                                    Attr::HpRecoveryPerSecByMaxHpRatio, FormulaItem::Addition,
                                    "hp_recovery_per_sec_by_max_hp_ratio"));
                                Some(binding)
                            })
                        } else { None };
                    if let Some(binding) = &binding {
                        self.evidence_effect_state(t, t, binding, below);
                    }
                    if below && self.small_c_runtime.once.insert((t, i)) {
                        self.small_c_runtime
                            .saga
                            .insert(t, self.play_time + p.v("duration"));
                        let mut spec = BuffSpec::simple(
                            "small_c_once_recovery",
                            SourceKind::Talent,
                            Some(p.v("duration")),
                            vec![(
                                Attr::HpRecoveryPerSecByMaxHpRatio,
                                FormulaItem::Addition,
                                p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                            )],
                        );
                        spec.evidence = binding.clone();
                        let spec = self.buffs.register(spec);
                        if let Some(id) = self.add_buff(spec, t, Some(t)) {
                            if let Some(binding) = binding {
                                // [STUB ToggleableOnlyOncePassiveBuffAbility]
                                // The evade consumer and recovery share this
                                // activation's actual deadline, not a sibling timer.
                                let window = EffectWindow { instance: id as u64, clause: "duration".into(),
                                    start: self.play_time, deadline: self.small_c_runtime.saga[&t],
                                    phase: WindowPhase::Start };
                                self.evidence_window(t, t, &binding, window.clone());
                                self.small_c_runtime.once_windows.insert(t, (binding, window, id));
                            }
                        }
                    }
                }
                Kind::Down if next <= Fp::ZERO && !self.small_c_runtime.down.contains(&t) => {
                    self.small_c_runtime.down.insert(t);
                    self.grant_healing_shield(
                        t,
                        t,
                        p.v("dynamic"),
                        p.v("dynamic"),
                        Fp::from_raw(i64::MAX) - self.play_time,
                        None,
                    );
                    next = Fp::ZERO;
                }
                Kind::DollHeal
                    if next <= Fp::ZERO && !self.small_c_runtime.sub.contains_key(&t) =>
                {
                    self.small_c_runtime
                        .sub
                        .insert(t, self.play_time + Fp::from_int(20));
                    self.small_a_try_doll(t);
                    next = max;
                }
                _ => {}
            }
        }
        if let Some(&(end, floor)) = self.small_c_runtime.floor.get(&t) {
            if self.play_time < end {
                next = next.max(floor);
            }
        }
        next
    }
    pub(crate) fn small_c_keep_negative(&self, t: Uid, next: Fp) -> bool {
        (next == Fp::ZERO && self.small_c_runtime.down.contains(&t))
            || self.small_c_plans_ref(t).iter().any(|p| {
                p.kind == Kind::MinusHp
                    && next <= Fp::ZERO
                    && next
                        > -self.world.stats[t as usize]
                            .max_hp
                            .mul(p.v("max_minus_hp_ratio"))
            })
    }
    pub(crate) fn small_c_heal_allowed(&self, s: Option<Uid>, t: Uid) -> bool {
        !self.small_c_runtime.down.contains(&t)
            && !(s != Some(t)
                && self.world.hp[t as usize] <= Fp::ZERO
                && self
                    .small_c_plans_ref(t)
                    .iter()
                    .any(|p| p.kind == Kind::MinusHp))
    }
    pub(crate) fn small_c_no_attack(&self, o: Uid) -> bool {
        self.small_c_runtime.down.contains(&o)
            || self
                .small_c_plans_ref(o)
                .iter()
                .any(|p| p.kind == Kind::Hologram && !self.small_c_runtime.sub.contains_key(&o))
    }
    fn small_c_reveal(&mut self, t: Uid, life: Fp) {
        let mut spec = BuffSpec::simple(
            "small_c_hologram_reveal",
            SourceKind::Talent,
            Some(life),
            vec![],
        );
        spec.abnormal_immune = crate::buff::ABN_INVISIBLE;
        spec.native_abnormal_immune = Ok(1 << 9);
        let id = self.buffs.register(spec);
        self.add_buff(id, t, None);
    }
    // "周围/附近" gives no numeric radius; use the adjoining eight cells (1.5 tiles).
    pub(crate) fn small_c_absorb(&mut self, t: Uid, amount: Fp) -> Fp {
        if amount <= Fp::ZERO {
            return Fp::ZERO;
        }
        for p in self.small_c_plans(t) {
            if p.kind == Kind::Glass
                && self
                    .small_c_runtime
                    .glass
                    .get(&t)
                    .is_none_or(|end| self.play_time >= *end)
            {
                if amount > p.v("value") {
                    self.small_c_runtime
                        .glass
                        .insert(t, self.play_time + p.v("interval"));
                    let targets = self.live_hostiles();
                    for e in targets {
                        if self.world.alive[e as usize]
                            && crate::route::distance(
                                self.world.pos[t as usize],
                                self.world.pos[e as usize],
                            ) <= Fp::from_data(1.5)
                        {
                            self.deal_damage(
                                t,
                                e,
                                self.world.stats[t as usize].atk.mul(p.v("atk_scale")),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                            self.literal_cc_status(t, e, "stun", p.v("stun"));
                        }
                    }
                }
                return amount;
            }
        }
        Fp::ZERO
    }
    fn small_c_steal_hit(&mut self, o: Uid, t: Uid, p: &Plan) {
        if !self.world.alive[t as usize] || self.world.enemy[t as usize].is_none() {
            return;
        }
        if p.kind == Kind::FirstSteal && self.small_c_runtime.seen.insert((o, t)) {
            let used = self
                .small_c_runtime
                .stolen
                .get(&o)
                .copied()
                .unwrap_or(Fp::ZERO);
            let n = p
                .v("steal_atk")
                .min((p.v("steal_atk_max") - used).max(Fp::ZERO));
            self.small_c_runtime.stolen.insert(o, used + n);
            let a = self.buffs.register(BuffSpec::simple(
                format!("small_c_steal_atk:{o}:{t}"),
                SourceKind::Talent,
                None,
                vec![(Attr::Atk, FormulaItem::Addition, n)],
            ));
            let z = self.buffs.register(BuffSpec::simple(
                format!("small_c_stolen_atk:{o}:{t}"),
                SourceKind::Talent,
                None,
                vec![(Attr::Atk, FormulaItem::Addition, -n)],
            ));
            if let (Some(a), Some(z)) = (self.add_buff(a, o, Some(o)), self.add_buff(z, t, Some(o)))
            {
                self.small_c_runtime.steals.insert((o, t), (a, z, n));
            }
            self.literal_cc_status(o, t, "root", p.v("duration"));
        } else if p.kind == Kind::HpSteal {
            let old = self
                .small_c_runtime
                .stolen
                .get(&o)
                .copied()
                .unwrap_or(Fp::ZERO);
            let n = p
                .v("attack@steal_hp")
                .min((p.v("attack@steal_hp_max") - old).max(Fp::ZERO));
            if n > Fp::ZERO {
                self.small_c_runtime.stolen.insert(o, old + n);
                let sp = self.buffs.register(BuffSpec::simple(
                    format!("small_c_hp_take:{}", self.buffs.specs.len()),
                    SourceKind::Talent,
                    None,
                    vec![(Attr::MaxHp, FormulaItem::Addition, n)],
                ));
                self.add_buff(sp, o, Some(o));
                let sp = self.buffs.register(BuffSpec::simple(
                    format!("small_c_hp_lost:{}", self.buffs.specs.len()),
                    SourceKind::Talent,
                    None,
                    vec![(Attr::MaxHp, FormulaItem::Addition, -n)],
                ));
                if let Some(id) = self.add_buff(sp, t, Some(o)) {
                    self.small_c_runtime.hp_lost.entry(o).or_default().push(id);
                }
            }
            self.small_c_runtime.dots.insert(
                (o, t),
                (
                    self.play_time + p.v("dot_duration"),
                    self.play_time + p.v("interval"),
                    p.v("magic_value"),
                ),
            );
        }
    }
    fn small_c_special_tick(&mut self, ops: &[Uid]) {
        let mut dots = std::mem::take(&mut self.small_c_runtime.dots);
        for (&(o, t), (end, next, value)) in &mut dots {
            while self.world.alive[t as usize] && self.play_time >= *next && *next <= *end {
                *next += Fp::ONE;
                self.deal_damage(o, t, *value, DamageType::Magical, Fp::ZERO, Fp::ZERO);
            }
        }
        dots.retain(|&(_, t), (end, _, _)| self.world.alive[t as usize] && self.play_time < *end);
        self.small_c_runtime.dots = dots;
        // The text gives no decay curve: use blackboard dec_rate as the per-second fractional loss.
        let decays: Vec<_> = self
            .small_c_runtime
            .decay
            .iter()
            .map(|(&pair, &rate)| (pair, rate))
            .collect();
        for ((source, target), rate) in decays {
            if !self.scale_healing_shield_from(
                source,
                target,
                (Fp::ONE - rate.mul(self.dt)).max(Fp::ZERO),
            ) {
                self.small_c_runtime.decay.remove(&(source, target));
            }
        }
        if let Some((interval, sp)) = self.small_c_runtime.sui {
            for &o in ops {
                if self.world.unit_meta[o as usize].actual_character
                    && self.small_c_due(o, usize::MAX - 1, interval)
                {
                    self.modify_entity_sp(o, sp, false, "small_c_sui_deck");
                }
            }
        }
    }
    pub(crate) fn small_c_init_deck(&mut self) {
        for p in self
            .ops
            .iter()
            .flat_map(|t| t.small_c_talents.iter())
            .filter(|p| p.kind == Kind::Shu)
            .cloned()
            .collect::<Vec<_>>()
        {
            let n = self
                .ops
                .iter()
                .take(self.n_squad)
                .filter(|t| {
                    p.groups
                        .get(&t.char_id)
                        .is_some_and(|g| g.iter().any(|g| g == "sui"))
                })
                .count();
            if n >= 4 {
                let (atk, interval, sp) = (p.v("atk"), p.v("interval"), p.v("sp"));
                self.small_c_runtime.sui = Some((interval, sp));
                for t in self.ops.iter_mut().take(self.n_squad) {
                    t.atk = t.atk.mul(Fp::ONE + atk);
                }
                break;
            }
        }
    }
    pub(crate) fn small_c_token_created(&mut self, o: Uid, t: Uid) {
        if self
            .small_c_plans_ref(o)
            .iter()
            .any(|p| p.kind == Kind::ShadowToken)
        {
            self.register_ammo_token(o, t, crate::ammo_token::TokenKind::Wisdel);
        }
    }
    pub(crate) fn small_c_redeploy_period(&self, ti: usize, v: Fp) -> Fp {
        if self.ops[ti]
            .small_c_talents
            .iter()
            .any(|p| p.kind == Kind::Redeploy)
        {
            (v - Fp::from_int(15)).max(Fp::ZERO)
        } else {
            v
        }
    }
    pub(crate) fn small_c_tv_energy(&self, o: Uid) -> Option<u32> {
        self.tv_core_energy_count(o)
    }
    /// [STUB FilterBuffToggleChecker] Bind only the branch this ordinary host
    /// actually executes; the complementary stat is not a second active effect.
    pub(crate) fn energy_attribute_binding(&self, o: Uid, transposed: bool) -> Option<crate::evidence::EffectBinding> {
        self.evidence.as_ref()?;
        let p = self.small_c_plans_ref(o).iter().find(|p| p.kind == Kind::Energy)?;
        self.talent_effect_binding(o, &p.original, "FilterBuffToggleChecker").map(|mut b| {
            b.condition = Some(crate::evidence::EffectCondition::flag(
                if transposed { "transposed_attack_energy" } else { "no_transposed_attack_energy" }, if transposed { transposed } else { !transposed }));
            b.attributes.push(crate::evidence::AttributeBinding {
                attribute: if transposed { Attr::Atk } else { Attr::AttackSpeed },
                formula: if transposed { FormulaItem::Multiplier } else { FormulaItem::Addition },
                keys: vec![if transposed { "atk".into() } else { "attack_speed".into() }],
                operation: crate::evidence::AttributeOperation::Gate,
            });
            b
        })
    }
    /// [STUB FilterBuffToggleChecker] Energy storage can be owned by the
    /// selected skill or by the ordinary talent. Resource consumers (including
    /// module ChargeSpeed) must observe the same count in either configuration.
    pub(crate) fn small_c_stored_attack_energy(&self, o: Uid) -> Option<u32> {
        self.small_c_plans_ref(o).iter().any(|p| p.kind == Kind::Energy).then(|| {
            self.small_c_tv_energy(o)
                .unwrap_or_else(|| self.small_c_energy_count(o))
        })
    }
    /// The talent-side stored energy: the mystic host's chargeable-group
    /// count when it hosts the attack, else the literal energy attack's
    /// counter.
    ///
    /// The talent's toggle. With the mystic host (veen) it is the
    /// ToggleablePassiveBuffAbility's FilterBuffToggleChecker on
    /// veen_charge_ball_merged, which the group's ChargeTimeListener
    /// OnTick 100b000 adds / clears when _CheckCondition 100b400 (charges >=
    /// merge_cnt) changes. The checker is attached the frame after
    /// deployment (PC c11-veen: deploy 481, veen_t_1[attack_speed] 482),
    /// CheckInitialToggled fc39d0 there; OnTick fc3b40 resamples the buff
    /// only when its PeriodicTicker(10) (.ctor fc3d10, Reset on attach) is
    /// due. On the device the checker sees the listener's state from the
    /// previous frame, and the listener ticks after the charge action but
    /// before the attack event's release: third charge 786 -> buff 786 ->
    /// veen_t_1[atk] 792; release 871 -> buff cleared 872 -> the 872 sample
    /// still holds it, veen_t_1[attack_speed] returns at 882 (the merged
    /// ball's 875 hit reads 786.42). None before the attach. Otherwise the
    /// literal per-tick count.
    fn small_c_energy_on(&mut self, o: Uid, merge: u32) -> Option<bool> {
        let count = self.small_c_energy_count(o);
        if self.mystic_slot(o).is_none() {
            return Some(count >= merge);
        }
        if self.small_c_age(o) <= Fp::ZERO {
            return None;
        }
        let listener = match self.small_c_runtime.energy_release.get(&o) {
            Some(&(f, before)) if f == self.frame => before >= merge,
            _ => count >= merge,
        };
        let t = self.small_c_runtime.energy_toggle.entry(o).or_insert_with(|| (Default::default(), listener, listener));
        if t.0.tick() {
            t.1 = t.2;
        }
        t.2 = listener;
        Some(t.1)
    }
    /// systems::mystic_charge: the release resets `before` charges this frame.
    pub(crate) fn small_c_note_charge_release(&mut self, o: Uid, before: u32) {
        self.small_c_runtime.energy_release.insert(o, (self.frame, before));
    }
    fn small_c_energy_count(&self, o: Uid) -> u32 {
        if self.mystic_slot(o).is_some() {
            return self.trait_charge_count(o);
        }
        self.small_c_runtime.energy.get(&o).copied().unwrap_or(0)
    }
    pub(crate) fn small_c_energy_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self
            .small_c_plans_ref(o)
            .iter()
            .find(|p| p.kind == Kind::Energy)
            .cloned()
        else {
            return false;
        };
        // P3: veen's selectable group over MultiChargeRangedAttack slots is
        // hosted by mystic_charge.rs (charge actions, merged release); this
        // literal energy attack stays for the modes it does not host.
        if self.mystic_slot(o).is_some() {
            return false;
        }
        if self.small_c_tv_energy(o).is_some() {
            return false;
        }
        if !self.normal_attack_ready(o, false, false) {
            return false;
        }
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        let Some(t) = self.select_operator_targets(o, 1).first().copied() else {
            let n = self.small_c_runtime.energy.entry(o).or_default();
            *n = (*n + 1).min(p.trait_bb["times"].floor_int() as u32);
            return true;
        };
        self.active_attack_deliver(o, t, 1, Fp::ONE, DamageType::Magical, true);
        let mut n = self.small_c_runtime.energy.remove(&o).unwrap_or(0);
        let merge = p.trait_bb["merge_cnt"].floor_int() as u32;
        while n > 0 {
            let used = if n >= merge { merge } else { 1 };
            n -= used;
            if !self.small_c_ammo_energy(o, t, used) {
                self.active_attack_deliver(
                    o,
                    t,
                    1,
                    Fp::from_int(used as i64),
                    DamageType::Magical,
                    false,
                );
            }
        }
        true
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_c_token_can_deploy(&self, o: Uid, c: crate::data::Cell) -> bool {
        if self
            .small_c_plans_ref(o)
            .iter()
            .any(|p| p.kind == Kind::ShieldToken)
        {
            let here = World::cell_of(self.world.pos[o as usize]);
            (here.row - c.row).abs() + (here.col - c.col).abs() == 1
        } else {
            true
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_c_deploy_tile_allowed(&self, ti: usize, c: crate::data::Cell) -> bool {
        if !self.ops[ti].melee
            && self.ops[ti]
                .small_c_talents
                .iter()
                .any(|p| p.kind == Kind::Redeploy)
            && self.level.tile(c).is_some_and(|t| t.buildable == 1)
        {
            self.small_c_runtime
                .last_pos
                .get(&ti)
                .is_some_and(|old| (old.row - c.row).abs().max((old.col - c.col).abs()) <= 1)
        } else {
            true
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_c_owns_glass(&self, o: Uid) -> bool {
        self.small_c_plans_ref(o).iter().any(|p| p.kind == Kind::Glass)
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_c_protected_targets(&self, o: Uid) -> Option<Vec<Uid>> {
        let i = self
            .small_c_plans_ref(o)
            .iter()
            .position(|p| p.kind == Kind::RandomProtect)?;
        Some(
            self.small_c_runtime
                .choices
                .get(&(o, i))
                .cloned()
                .unwrap_or_default(),
        )
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_c_owns_block_speed(&self, o: Uid) -> bool {
        self.small_c_plans_ref(o)
            .iter()
            .any(|p| p.kind == Kind::BlockSpeed)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod p010_attribute_event_tests {
    use super::*;
    use crate::event::NullSink;
    fn field()->(Battle<NullSink>,Uid){
        let data=crate::c10e_tests::data().unwrap();
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-5","rogue_5");
        let b=Battle::new_with(data,&snap,NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        let owner=b.world.unit_meta.iter().position(|m|m.id=="trap_222_rgdysm").unwrap()as Uid;
        (b,owner)
    }
    // TEXT 普通属性增益/减益不禁止目标施放自身能力；共享属性 Buff
    // 创建器声明其真正没有的 Ability 事件，不依赖 buff key 或目标 ID。
    #[test]
    fn attribute_buff_preserves_the_targets_named_ability(){
        let (mut b,owner)=field();
        b.small_c_buff_flags(owner,owner,0,vec![(Attr::Atk,FormulaItem::Addition,Fp::ONE)],0,&mut BTreeSet::new());
        assert!(b.comp_trigger_ability(owner,"Summon"),"{:?}",b.refused);
        assert!(!b.refused.iter().any(|(_,s)|s.contains("unknown/subscribed native Ability events")));
    }
    // TEXT 未声明行为的 Buff 不能伪装成普通属性 Buff；缺失事件元数据
    // 仍拒绝能力施放，不跳过共用校验，也不制造召唤或成功事件。
    #[test]
    fn undeclared_buff_events_still_block_the_cast(){
        let (mut b,owner)=field();
        let spec=b.buffs.register(BuffSpec::simple("unknown_event_contract",SourceKind::Talent,None,vec![]));
        b.add_buff(spec,owner,Some(owner));
        let before=b.common_casts.len();
        assert!(!b.comp_trigger_ability(owner,"Summon"));
        assert_eq!(b.common_casts.len(),before);
        assert!(b.refused.iter().any(|(_,s)|s.contains("unknown_event_contract")&&s.contains("unknown/subscribed")));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod a6_s23_random_one_tests {
    use crate::attributes::Attr;
    use crate::battle::{Battle, BattleOpts};
    use crate::data::Cell;
    use crate::event::NullSink;
    use crate::fp::Fp;
    use crate::snapshot::{Direction, Snapshot};
    use serde_json::json;

    /// A6 S2-3 #4: PassiveOneOfBuffAbility.GetPassiveBuffs fc6410 draws one
    /// index into the prefab `_buffs` array; char_109_fmout/Talents/1 holds
    /// [ATTACK_SPEED +, ATK x, MAX_HP x]. Device S2-3 (seed -1916757959):
    /// index 1 -> ATK 654 -> 712.86, max HP unchanged.
    #[test]
    fn fmout_random_one_indexes_the_native_buff_order() {
        for seed in 1..=9u64 {
            let s: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": "sub_02-03", "levelId": "Obt/Main/level_sub_02-03",
                "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": seed}},
                "squad": [{"charId": "char_109_fmout", "evolvePhase": 1, "level": 41, "mainSkillLvl": 4, "skillIndex": 0, "potentialRank": 5, "favorPoint": 25570}]
            })).unwrap();
            let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
            b.cost = 99;
            let i = b.level.tiles.iter().enumerate().find(|(i, t)| t.buildable & 2 != 0 && b.op_at_cell[*i].is_none()).unwrap().0;
            let u = b.deploy_squad_unit(0, Cell { row: i as i32 / b.level.width, col: i as i32 % b.level.width }, Direction::Right, 0);
            for _ in 0..60 { b.tick(); }
            let (atk, hp, aspd) = (b.ops[0].atk, b.ops[0].max_hp, b.world.attrs[u as usize].get(Attr::AttackSpeed));
            let j = *b.small_c_runtime.one.values().next().expect("one draw");
            let a = &b.world.attrs[u as usize];
            let close = |x: Fp, y: Fp| (x - y).abs() <= Fp::from_data(0.01);
            match j {
                0 => assert!(close(a.get(Attr::Atk), atk) && close(a.get(Attr::MaxHp), hp), "seed {seed}: index 0 is attack speed"),
                1 => assert!(close(a.get(Attr::Atk), atk.mul(Fp::from_data(1.09))) && close(a.get(Attr::MaxHp), hp), "seed {seed}: index 1 is ATK x1.09, got {}", a.get(Attr::Atk).to_f64()),
                2 => assert!(close(a.get(Attr::MaxHp), hp.mul(Fp::from_data(1.14))) && close(a.get(Attr::Atk), atk), "seed {seed}: index 2 is max HP x1.14"),
                _ => panic!("index {j}"),
            }
            let _ = aspd;
            assert!(b.refused.is_empty(), "{:?}", b.refused);
        }
    }
}
