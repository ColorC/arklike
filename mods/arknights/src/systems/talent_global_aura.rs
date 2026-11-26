//! [STUB GlobalAuraAbility] Whole-map selection and ordinary buff lifecycle.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::{DamageType, GameData},
    event::Sink,
    fp::Fp,
    talent_global_aura::{Kind, Plan},
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
type Mods = Vec<(Attr, FormulaItem, Fp)>;
#[derive(Default)]
pub(crate) struct Runtime {
    tags: BTreeMap<String, Vec<String>>,
    held: BTreeMap<(Uid, usize, Uid), (u32, Mods)>,
    stacks: BTreeMap<(Uid, Kind), u32>,
    timers: BTreeMap<(Uid, usize, Uid), Fp>,
    first: BTreeSet<usize>,
    ranged: BTreeSet<Uid>,
    notes: Vec<Note>,
    note_counts: BTreeMap<Uid, usize>,
    dragons: BTreeMap<Uid, Uid>,
}
struct Note {
    source: Uid,
    target: Uid,
    pos: (Fp, Fp),
    scale: Fp,
    dtype: DamageType,
    outside: Option<Fp>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn global_talent_stack_count(&self,o:Uid,kind:Kind)->u32{self.global_talent_runtime.stacks.get(&(o,kind)).copied().unwrap_or(0)}
    pub(crate) fn init_global_talents(&mut self, d: &GameData) {
        for (id, c) in d.character_table.as_object().into_iter().flatten() {
            self.global_talent_runtime.tags.insert(
                id.clone(),
                ["nationId", "groupId", "teamId"]
                    .iter()
                    .filter_map(|k| c[*k].as_str().map(str::to_string))
                    .collect(),
            );
        }
    }
    fn global_plans(&self, o: Uid) -> Vec<Plan> {
        if !self.world.alive[o as usize] || self.world.disappeared[o as usize] || self.reborning(o)
        {
            return Vec::new();
        }
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |c| {
                self.ops[c.template as usize]
                    .global_talents
                    .iter()
                    .filter(|p| p.enabled)
                    .cloned()
                    .map(|mut p| {
                        if self.skill_state(o).is_some_and(|s| s.active.is_some()) {
                            if let Some(scale) = p.bb.get("skill@talent_scale").copied() {
                                let keys: &[&str] = match p.kind {
                                    Kind::SleepAura => &["damage_atk_scale", "extra_atk_scale"],
                                    Kind::KillStats => &["max_hp", "atk"],
                                    _ => &[],
                                };
                                for key in keys {
                                    if let Some(v) = p.bb.get_mut(*key) {
                                        *v = v.mul(scale);
                                    }
                                }
                            }
                        }
                        p
                    })
                    .collect()
            })
    }
    fn global_tag(&self, t: Uid, tags: &[String]) -> bool {
        tags.is_empty()
            || self
                .global_talent_runtime
                .tags
                .get(&self.world.unit_meta[t as usize].id)
                .is_some_and(|have| tags.iter().any(|x| have.contains(x)))
    }
    fn global_target(&self, o: Uid, t: Uid, p: &Plan) -> bool {
        let u = t as usize;
        if p.text.contains("自身医疗效果提高") && t != o {
            return false;
        }
        if !self.world.alive[u]
            || self.world.disappeared[u]
            || self.world.side[u] != self.world.side[o as usize]
            || self.reborning(t)
        {
            return false;
        }
        if !(matches!(p.kind, Kind::Reflect | Kind::KillStats) && t == o)
            && !self.global_tag(t, &p.tags)
        {
            return false;
        }
        let tpl = self.world.op[u]
            .as_ref()
            .map(|c| &self.ops[c.template as usize]);
        if !p.profession.is_empty() && !tpl.is_some_and(|t| t.profession == p.profession) {
            return false;
        }
        if p.melee && !tpl.is_some_and(|t| t.melee) {
            return false;
        }
        match p.kind {
            Kind::Flying => self.ammo_takeoff_active(t) || self.world.motion[u].mode == 1,
            Kind::MeleeBlock => {
                tpl.is_some_and(|x| x.melee)
                    && self.world.attrs[u].get(Attr::BlockCnt) >= Fp::from_int(3)
            }
            Kind::LowHpToken | Kind::Inspire => {
                t == o && p.kind == Kind::LowHpToken
                    || self.world.unit_meta[u].token_host == Some(o)
            }
            Kind::SeaSpeed
            | Kind::SlowStacks
            | Kind::Dagda
            | Kind::TokenFinish
            | Kind::Robot
            | Kind::Relay => t == o,
            Kind::AmmoAttack => tpl.is_some_and(|t| {
                t.skill
                    .as_ref()
                    .and_then(|s| s.prefab.as_ref())
                    .is_some_and(|p| p.ammo.is_some())
            }),
            Kind::FirstDragon => self.world.unit_meta[u].token_host == Some(o),
            _ => true,
        }
    }
    pub(crate) fn refresh_global_talents(&mut self) {
        let mut desired: BTreeMap<(Uid, usize, Uid), Mods> = BTreeMap::new();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || self.world.disappeared[o as usize]
                || self.reborning(o)
            {
                continue;
            }
            for (i, p) in self.global_plans(o).iter().enumerate() {
                let elapsed =
                    self.play_time - self.world.op[o as usize].as_ref().unwrap().deployed_at;
                for t in self.live_ops.clone() {
                    if !self.global_target(o, t, p) {
                        continue;
                    }
                    let mut mods = if matches!(
                        p.kind,
                        Kind::GroupStats
                            | Kind::Healthy
                            | Kind::Flying
                            | Kind::SeaSpeed
                            | Kind::MeleeBlock
                            | Kind::Inspire
                            | Kind::FeverHurt
                            | Kind::FeverTime
                            | Kind::AmmoAttack
                    ) {
                        p.mods.clone()
                    } else {
                        vec![]
                    };
                    match p.kind {
                        Kind::SourceRegen => {
                            mods = vec![(
                                Attr::HpRecoveryPerSec,
                                FormulaItem::Addition,
                                self.world.stats[o as usize]
                                    .atk
                                    .mul(p.v("atk_to_hp_recovery_ratio")),
                            )]
                        }
                        Kind::Healthy => {
                            let ratio =
                                p.bb.get("hp_ratio")
                                    .or_else(|| p.bb.get("peak_performance.hp_ratio"))
                                    .copied()
                                    .unwrap();
                            if self.world.hp[t as usize]
                                <= self.world.stats[t as usize].max_hp.mul(ratio)
                            {
                                continue;
                            }
                            if let Some(&n) = p.bb.get("peak_performance.atk") {
                                mods.push((Attr::Atk, FormulaItem::Multiplier, n));
                            }
                        }
                        Kind::GroupGuard => mods.push((
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            FormulaItem::Addition,
                            p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                        )),
                        Kind::Flying => {
                            if self.world.blocker[t as usize]
                                .as_ref()
                                .is_some_and(|b| b.used > 0)
                            {
                                mods.push((
                                    Attr::HpRecoveryPerSecByMaxHpRatio,
                                    FormulaItem::Addition,
                                    p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                                ));
                            }
                        }
                        Kind::SeaSpeed => {
                            if self.live_hostiles().iter().any(|&e| {
                                self.world.alive[e as usize]
                                    && self.world.unit_meta[e as usize]
                                        .filter_tags
                                        .iter()
                                        .any(|x| x == "seamonster")
                            }) {
                                for m in &mut mods {
                                    m.2 = m.2.mul(Fp::from_int(2));
                                }
                            }
                        }
                        Kind::Reflect => {
                            mods = if t == o {
                                vec![(Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level"))]
                            } else {
                                vec![]
                            };
                        }
                        Kind::SlowStacks | Kind::TokenFinish => {
                            let n = self
                                .global_talent_runtime
                                .stacks
                                .get(&(o, p.kind))
                                .copied()
                                .unwrap_or(0);
                            mods = p
                                .mods
                                .iter()
                                .map(|&(a, f, v)| (a, f, v.mul(Fp::from_int(n as i64))))
                                .collect();
                        }
                        Kind::AmmoAttack => {
                            if self.global_tag(t, &["laterano".into()]) {
                                for m in &mut mods {
                                    m.2 = m.2.mul(p.v("mult"));
                                }
                            }
                        }
                        Kind::KillStats => {
                            let n = self
                                .global_talent_runtime
                                .stacks
                                .get(&(o, p.kind))
                                .copied()
                                .unwrap_or(0);
                            let f = Fp::from_int(n as i64).mul(if t == o {
                                Fp::ONE
                            } else {
                                Fp::from_data(0.5)
                            });
                            mods = vec![
                                (Attr::MaxHp, FormulaItem::Addition, p.v("max_hp").mul(f)),
                                (Attr::Atk, FormulaItem::Addition, p.v("atk").mul(f)),
                            ];
                        }
                        Kind::Robot => {
                            let n = self
                                .live_ops
                                .iter()
                                .filter(|&&t| {
                                    self.world.alive[t as usize]
                                        && self.world.op[t as usize].as_ref().is_some_and(|c| {
                                            self.ops[c.template as usize].stars == 1
                                        })
                                })
                                .count();
                            mods = vec![
                                (
                                    Attr::Atk,
                                    FormulaItem::Multiplier,
                                    p.v("atk").mul(Fp::from_int(n as i64)),
                                ),
                                (
                                    Attr::Def,
                                    FormulaItem::Multiplier,
                                    p.v("def").mul(Fp::from_int(n as i64)),
                                ),
                            ];
                        }
                        Kind::Relay => {
                            if self.live_ops.iter().any(|&t| {
                                self.world.alive[t as usize]
                                    && self.world.unit_meta[t as usize].token_host == Some(o)
                            }) {
                                mods = vec![(
                                    Attr::Atk,
                                    FormulaItem::Multiplier,
                                    p.bb.get("atk").copied().unwrap_or(Fp::ZERO),
                                )];
                            }
                        }
                        Kind::Notes => {
                            let n = self
                                .global_note_count(o)
                                .min(p.v("max_cnt").floor_int() as usize);
                            self.global_talent_runtime.note_counts.insert(o, n);
                            mods = vec![(
                                Attr::DefPenetrate,
                                FormulaItem::Addition,
                                p.v("def_penetrate_ratio").mul(Fp::from_int(n as i64)),
                            )];
                        }
                        Kind::FirstDragon => {
                            if self.global_talent_runtime.dragons.get(&o) == Some(&t) {
                                mods = vec![
                                    (Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")),
                                    (Attr::Atk, FormulaItem::Multiplier, p.v("atk")),
                                    (Attr::Def, FormulaItem::Multiplier, p.v("def")),
                                    (
                                        Attr::MagicResistance,
                                        FormulaItem::Addition,
                                        p.v("magic_resistance"),
                                    ),
                                    (
                                        Attr::BaseAttackTime,
                                        FormulaItem::Addition,
                                        p.v("base_attack_time"),
                                    ),
                                    (Attr::BlockCnt, FormulaItem::Addition, p.v("block_cnt")),
                                ];
                            }
                        }
                        Kind::Inspire => {
                            mods = p
                                .mods
                                .iter()
                                .map(|&(a, _, v)| {
                                    (
                                        a,
                                        FormulaItem::FinalAddition,
                                        self.world.attrs[t as usize].raw[a.idx()].mul(v),
                                    )
                                })
                                .collect();
                        }
                        _ => {}
                    }
                    if !mods.is_empty() {
                        desired.insert((o, i, t), mods);
                    }
                }
            }
        }
        for o in self.live_ops.clone() {
            let bonus = self.global_talent_ammo_bonus(o);
            self.global_talent_sync_ammo(o, bonus);
        }
        let old = std::mem::take(&mut self.global_talent_runtime.held);
        for (key, (b, mods)) in old {
            if desired.get(&key) == Some(&mods) && !self.buffs.insts[b as usize].finished {
                self.global_talent_runtime.held.insert(key, (b, mods));
            } else {
                self.remove_buff(b, "global_talent_detach");
            }
        }
        for (key, mods) in desired {
            if self.global_talent_runtime.held.contains_key(&key) {
                continue;
            }
            let prefix = if self
                .global_plans(key.0)
                .get(key.1)
                .is_some_and(|p| p.kind == Kind::Healthy)
            {
                "peak_performance:global"
            } else {
                "global_talent"
            };
            let spec = self.buffs.register(BuffSpec::simple(
                format!("{prefix}:{}:{}", key.0, key.1),
                SourceKind::Talent,
                None,
                mods.clone(),
            ));
            if let Some(b) = self.add_independent_buff(spec, key.2, Some(key.0)) {
                self.global_talent_runtime.held.insert(key, (b, mods));
            }
        }
    }
    pub(crate) fn tick_global_talents(&mut self) {
        self.refresh_global_talents();
        self.global_talent_periodic();
        self.tick_global_notes();
    }
    pub(crate) fn global_talent_scale(&self, src: Option<Uid>, dst: Uid, dtype: DamageType) -> Fp {
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            if !self.world.alive[o as usize]
                || self.world.disappeared[o as usize]
                || self.reborning(o)
            {
                continue;
            }
            for p in self.global_plans(o) {
                match p.kind {
                    Kind::GroupGuard
                        if self.global_target(o, dst, &p)
                            && matches!(dtype, DamageType::Physical | DamageType::Magical)
                            && src.is_some_and(|s| {
                                self.world.unit_meta[s as usize]
                                    .filter_tags
                                    .iter()
                                    .any(|x| x == "seamonster")
                            }) =>
                    {
                        scale = scale.mul(Fp::ONE - p.v("damage_resistance"))
                    }
                    Kind::MechanicalToken
                        if src.is_some_and(|s| {
                            s == o || self.world.unit_meta[s as usize].token_host == Some(o)
                        }) && self.world.unit_meta[dst as usize]
                            .filter_tags
                            .iter()
                            .any(|x| x == "machine") =>
                    {
                        scale = scale.mul(p.v("damage_scale"))
                    }
                    Kind::FeverControl
                        if src.is_some_and(|s| self.global_target(o, s, &p))
                            && (self
                                .buffs
                                .contains_enabled(dst, "sluggish", None)
                                || self.world.abnormal[dst as usize] & crate::buff::ABN_FEARED
                                    != 0) =>
                    {
                        scale = scale.mul(p.v("damage_scale"))
                    }
                    Kind::RangedProtect
                        if matches!(dtype, DamageType::Physical | DamageType::Magical)
                            && (dst == o
                                || self.global_talent_runtime.ranged.contains(&o)
                                    && self.world.op[dst as usize]
                                        .as_ref()
                                        .is_some_and(|c| !self.ops[c.template as usize].melee)) =>
                    {
                        scale = scale.mul(
                            Fp::ONE
                                - p.v(if self.global_talent_runtime.ranged.contains(&o) {
                                    "nasti_t2[res_plus].damage_resistance"
                                } else {
                                    "nasti_t2[res].damage_resistance"
                                }),
                        );
                    }
                    Kind::SarkazGuard
                        if self.global_target(o, dst, &p)
                            && src.is_some_and(|s| {
                                self.world.unit_meta[s as usize]
                                    .filter_tags
                                    .iter()
                                    .any(|x| x == "sarkaz")
                            }) =>
                    {
                        scale = scale.mul(Fp::ONE - p.v("damage_resistance"))
                    }
                    _ => {}
                }
            }
        }
        scale
    }
    pub(crate) fn global_talent_atk(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        mut atk: Fp,
        attack: bool,
    ) -> Fp {
        let Some(src) = src.filter(|_| attack) else {
            return atk;
        };
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || self.world.disappeared[o as usize]
                || self.reborning(o)
            {
                continue;
            }
            for p in self.global_plans(o) {
                if !self.global_target(o, src, &p) {
                    continue;
                }
                let scale = match p.kind {
                    Kind::RelativeHp
                        if self.world.hp[dst as usize]
                            .div(self.world.stats[dst as usize].max_hp)
                            <= self.world.hp[src as usize]
                                .div(self.world.stats[src as usize].max_hp) =>
                    {
                        p.v("talent_atk_scale")
                    }
                    Kind::LowHpToken
                        if self.world.hp[dst as usize]
                            < self.world.stats[dst as usize].max_hp.mul(p.v("hp_ratio")) =>
                    {
                        p.v("damage_scale")
                    }
                    Kind::Dagda if !self.active_talent_double_proc_running(o) => {
                        self.global_talent_proc_scale(o, p.v("prob"))
                    }
                    _ => Fp::ONE,
                };
                atk = atk.mul(scale);
            }
        }
        atk
    }
    pub(crate) fn global_talent_evade(&mut self, t: Uid, dtype: DamageType) -> bool {
        if dtype != DamageType::Physical {
            return false;
        }
        let mut prob = Fp::ZERO;
        for &o in &self.live_ops {
            if !self.world.alive[o as usize]
                || self.world.disappeared[o as usize]
                || self.reborning(o)
            {
                continue;
            }
            for p in self.global_plans(o) {
                if p.kind == Kind::GroupEvade && self.global_target(o, t, &p) {
                    prob = prob.max(p.v("prob"));
                }
            }
        }
        prob > Fp::ZERO && self.roll(prob)
    }
    pub(crate) fn global_talent_heal_scale(&self, src: Option<Uid>) -> Fp {
        let Some(t) = src else {
            return Fp::ONE;
        };
        self.live_ops
            .iter()
            .copied()
            .filter(|&o| self.world.alive[o as usize])
            .flat_map(|o| {
                self.global_plans(o)
                    .into_iter()
                    .filter(move |p| p.kind == Kind::HealScale && self.global_target(o, t, p))
            })
            .map(|p| p.v("heal_scale"))
            .max()
            .unwrap_or(Fp::ONE)
    }

    pub(crate) fn global_talent_after_damage(&mut self, src: Option<Uid>, dst: Uid, normal: bool) {
        if self.world.alive[dst as usize] {
            for p in self.global_plans(dst) {
                if p.kind == Kind::FeverHurt {
                    self.aura_gain_fever(p.v("cnt"));
                }
            }
        }
        if normal {
            if let Some(o) = src {
                for p in self.global_plans(o) {
                    if p.kind == Kind::SleepAura
                        && self.world.side[dst as usize] != self.world.side[o as usize]
                        && !self.enemy_is_moving_by_self(dst)
                    {
                        self.deal_damage(
                            o,
                            dst,
                            self.world.stats[o as usize].atk.mul(p.v("extra_atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        let Some(src) = src.filter(|&s| s != dst && normal) else {
            return;
        };
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                if p.kind == Kind::Reflect && self.global_target(o, dst, &p) {
                    self.deal_damage(
                        o,
                        src,
                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                        DamageType::True,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
        }
    }
    fn global_due(&mut self, o: Uid, i: usize, t: Uid, interval: Fp) -> bool {
        let born = self.world.op[o as usize].as_ref().unwrap().deployed_at;
        let next = self
            .global_talent_runtime
            .timers
            .entry((o, i, t))
            .or_insert(born + interval);
        if self.play_time < *next {
            return false;
        }
        *next += interval;
        true
    }
    fn global_talent_periodic(&mut self) {
        for o in self.live_ops.clone() {
            for (i, p) in self.global_plans(o).into_iter().enumerate() {
                match p.kind {
                    Kind::PeriodicAttackSp => {
                        for t in self.live_ops.clone() {
                            if self.world.alive[t as usize]
                                && self.world.op[t as usize].as_ref().is_some_and(|c| {
                                    self.ops[c.template as usize].profession == "SNIPER"
                                })
                                && self.skill_state(t).is_some_and(|s| {
                                    self.ops[s.def as usize]
                                        .skill
                                        .as_ref()
                                        .is_some_and(|s| s.sp_type == 2)
                                })
                                && self.global_due(o, i, t, p.v("interval"))
                            {
                                self.node_modify_sp(t, p.v("sp"), false);
                            }
                        }
                    }
                    Kind::FeverTime => {
                        if self.global_due(o, i, o, p.v("interval")) {
                            self.aura_gain_fever(p.v("cnt"));
                        }
                    }
                    Kind::RangedProtect => {
                        if self.live_hostiles().iter().any(|&e| {
                            self.world.alive[e as usize]
                                && self.world.enemy[e as usize].is_some_and(|e| e.apply_way == 2)
                        }) {
                            self.global_talent_runtime.ranged.insert(o);
                        }
                        if self.global_talent_runtime.ranged.contains(&o) {
                            for t in self.live_ops.clone() {
                                self.global_talent_runtime
                                    .timers
                                    .entry((o, i, t))
                                    .or_insert(self.play_time + p.v("nasti_t2[add_sp].interval"));
                                if self.world.alive[t as usize]
                                    && (t == o
                                        || self.world.op[t as usize]
                                            .as_ref()
                                            .is_some_and(|c| !self.ops[c.template as usize].melee))
                                    && self.global_due(o, i, t, p.v("nasti_t2[add_sp].interval"))
                                {
                                    self.node_modify_sp(t, Fp::ONE, false);
                                }
                            }
                        }
                    }
                    Kind::SleepAura => {
                        if self.global_due(o, i, o, Fp::ONE) {
                            for t in self.live_hostiles() {
                                if self.world.alive[t as usize]
                                    && self.world.abnormal[t as usize] & crate::buff::ABN_SLEEP != 0
                                {
                                    self.global_damage(
                                        o,
                                        t,
                                        self.world.stats[o as usize]
                                            .atk
                                            .mul(p.v("damage_atk_scale")),
                                        DamageType::Magical,
                                        true,
                                    );
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    fn global_damage(&mut self, o: Uid, t: Uid, atk: Fp, dtype: DamageType, sleep: bool) {
        self.node_damage(crate::systems::damage::NodePacket {
            src: Some(o),
            at: t,
            dst: t,
            atk,
            dtype,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: !sleep,
            ignore_for_sp: false,
        });
    }
    /// [STUB GlobalAuraAbility] Supply the same authored Fever host even when
    /// the squad contains only these three contributors.
    pub(crate) fn global_fever_config(&self) -> Option<(Fp, Fp, BTreeSet<String>)> {
        let (need, duration) = self
            .live_ops
            .iter()
            .flat_map(|&o| self.global_plans(o))
            .find_map(|p| p.fever)?;
        let members = self
            .global_talent_runtime
            .tags
            .iter()
            .filter(|(_, tags)| tags.iter().any(|t| t == "mujica"))
            .map(|(id, _)| id.clone())
            .collect();
        Some((need, duration, members))
    }
    pub fn global_fever(&self) -> Fp {
        self.aura_fever_value()
    }
    pub(crate) fn global_talent_status(&mut self, o: Uid, t: Uid, key: &str) {
        if self.world.side[o as usize] == self.world.side[t as usize] {
            return;
        }
        for p in self.global_plans(o) {
            match p.kind {
                Kind::SlowStacks if key == "sluggish" => {
                    let n = self
                        .global_talent_runtime
                        .stacks
                        .entry((o, p.kind))
                        .or_default();
                    *n = (*n + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                }
                Kind::FeverControl if key == "sluggish" || key == "fear" => {
                    self.aura_gain_fever(p.v("cnt"))
                }
                _ => {}
            }
        }
    }
    pub(crate) fn global_talent_spell(&mut self, t: Uid) {
        if self.skill_state(t).is_none_or(|s| {
            self.ops[s.def as usize]
                .skill
                .as_ref()
                .is_none_or(|s| s.sp_type != 4)
        }) {
            return;
        }
        let n = self
            .live_ops
            .iter()
            .copied()
            .filter(|&o| self.world.alive[o as usize])
            .flat_map(|o| self.global_plans(o))
            .filter(|p| p.kind == Kind::AttackSp)
            .map(|p| p.v("sp"))
            .max();
        if let Some(n) = n {
            self.node_modify_sp(t, n, false);
        }
    }
    pub(crate) fn global_talent_skill(&mut self, t: Uid) {
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                if p.kind == Kind::RangeSkillSp && self.multi_target_in_range(o, t) {
                    self.node_modify_sp(o, p.v("sp"), false);
                    let spec = self.buffs.register(BuffSpec::simple(
                        "global_talent_skill_notice",
                        SourceKind::Talent,
                        Some(p.v("duration")),
                        vec![(
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.v("attack_speed"),
                        )],
                    ));
                    self.add_buff(spec, o, Some(o));
                }
            }
        }
    }
    pub(crate) fn global_talent_deploy(&mut self, t: Uid) {
        let Some(ti) = self.world.op[t as usize]
            .as_ref()
            .map(|c| c.template as usize)
        else {
            return;
        };
        for p in self.global_plans(t) {
            if p.kind == Kind::CasterDeploy {
                if self.global_talent_runtime.first.insert(ti) {
                    self.node_modify_sp(t, p.v("lava2_t_1[self].sp"), false);
                }
                // Serialized _selfOption=2 excludes the owner from the allied caster grant.
                for o in self.live_ops.clone() {
                    if o != t
                        && self.world.alive[o as usize]
                        && self.world.op[o as usize]
                            .as_ref()
                            .is_some_and(|c| self.ops[c.template as usize].profession == "CASTER")
                    {
                        self.node_modify_sp(o, p.v("lava2_t_1[ally].sp"), false);
                    }
                }
            }
        }
        if self.ops[ti].profession == "CASTER" {
            for o in self.live_ops.clone() {
                if o == t {
                    continue;
                }
                for p in self.global_plans(o) {
                    if p.kind == Kind::CasterDeploy {
                        self.node_modify_sp(t, p.v("lava2_t_1[ally].sp"), false);
                    }
                }
            }
        }
    }
    pub(crate) fn global_talent_unit_finish(&mut self, t: Uid, by: Option<Uid>, code: u8) {
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                match p.kind {
                    Kind::TokenFinish if self.world.unit_meta[t as usize].token_host == Some(o) => {
                        let n = self
                            .global_talent_runtime
                            .stacks
                            .entry((o, p.kind))
                            .or_default();
                        *n = (*n + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                        self.node_modify_sp(o, p.v("sp"), false);
                    }
                    Kind::TokenBurst
                        if self.world.unit_meta[t as usize].token_host == Some(o)
                            && crate::world::finish::is_death(code) =>
                    {
                        let pos = crate::world::World::cell_of(self.world.pos[t as usize]);
                        for e in self.live_hostiles() {
                            let d = crate::world::World::cell_of(self.world.pos[e as usize]);
                            if self.world.alive[e as usize]
                                && (d.row - pos.row).abs() <= 1
                                && (d.col - pos.col).abs() <= 1
                            {
                                self.deal_damage(
                                    o,
                                    e,
                                    p.v("value"),
                                    DamageType::True,
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                                self.literal_cc_status(o, e, "stun", p.v("stun"));
                            }
                        }
                    }
                    Kind::KillStats
                        if by == Some(o)
                            && self.world.side[t as usize] != self.world.side[o as usize]
                            && crate::world::finish::is_death(code) =>
                    {
                        let n = self
                            .global_talent_runtime
                            .stacks
                            .entry((o, p.kind))
                            .or_default();
                        *n = (*n + 1).min(p.v("max_stack_cnt").floor_int() as u32);
                    }
                    Kind::Dagda
                        if self.world.side[t as usize] != self.world.side[o as usize]
                            && crate::world::finish::is_death(code) =>
                    {
                        // Text does not distinguish the centre tile; include it with the four adjacent tiles.
                        let near = self.live_ops.iter().any(|&a| {
                            self.world.alive[a as usize]
                                && self.global_tag(a, &["glasgow".into()])
                                && {
                                    let p =
                                        crate::world::World::cell_of(self.world.pos[a as usize]);
                                    let q =
                                        crate::world::World::cell_of(self.world.pos[t as usize]);
                                    (p.row - q.row).abs() + (p.col - q.col).abs() <= 1
                                }
                        });
                        if near {
                            *self
                                .global_talent_runtime
                                .stacks
                                .entry((o, p.kind))
                                .or_default() += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    pub(crate) fn global_talent_element_burst(&mut self, t: Uid, e: usize) {
        if e != 3 || self.world.enemy[t as usize].is_none() {
            return;
        }
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                if p.kind == Kind::EnemyBurst {
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("ep_damage_scale")),
                        DamageType::Elemental,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.heal(
                        o,
                        o,
                        self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")),
                    );
                }
            }
        }
    }
    pub(crate) fn global_talent_palsy(&mut self, t: Uid) -> bool {
        let mut keep = Fp::ZERO;
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                if p.kind == Kind::Palsy && self.world.enemy[t as usize].is_some() {
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Elemental,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    keep = keep.max(p.v("prob"));
                }
            }
        }
        keep > Fp::ZERO && self.roll(keep)
    }
    pub(crate) fn global_talent_ammo_bonus(&self, o: Uid) -> u32 {
        self.global_plans(o)
            .iter()
            .filter(|p| p.kind == Kind::AmmoCount)
            .map(|p| {
                let n = self
                    .live_ops
                    .iter()
                    .filter(|&&t| self.world.alive[t as usize] && self.global_tag(t, &p.tags))
                    .count();
                p.v("add_count")
                    .mul(Fp::from_int(n as i64))
                    .min(p.v("add_count_max_stack"))
                    .floor_int() as u32
            })
            .sum()
    }
    pub(crate) fn global_talent_spare_ammo(&mut self, t: Uid) -> bool {
        if !self.ammo_active(t) {
            return false;
        }
        let mut prob = self.equipment_talent_spare_ammo_prob(t);
        for o in self.live_ops.clone() {
            for p in self.global_plans(o) {
                if p.kind == Kind::SpareAmmo {
                    if o == t {
                        prob = prob.max(p.v("spareshot_chen.prob"));
                    } else if self.world.op[t as usize]
                        .as_ref()
                        .is_some_and(|c| self.ops[c.template as usize].profession == "SNIPER")
                    {
                        prob = prob.max(p.v("prob"));
                    }
                }
            }
        }
        prob > Fp::ZERO && self.roll(prob)
    }
    pub(crate) fn global_talent_respawn_period(&self, ti: usize, period: Fp) -> Fp {
        if self.ops[ti].stars != 1 {
            return period;
        }
        let scale = self
            .live_ops
            .iter()
            .copied()
            .flat_map(|o| self.global_plans(o))
            .filter(|p| p.kind == Kind::Robot)
            .map(|p| p.v("respawn_time"))
            .min()
            .unwrap_or(Fp::ONE);
        period.mul(scale).max(Fp::ZERO)
    }
    pub(crate) fn global_talent_can_sleep(&self, o: Uid) -> bool {
        self.global_plans(o)
            .iter()
            .any(|p| p.kind == Kind::SleepAura)
    }
    pub(crate) fn global_sleep_target(&self, o: Uid) -> Option<Uid> {
        if !self.global_talent_can_sleep(o) {
            return None;
        }
        self.live_hostiles().iter().copied().find(|&t| {
            self.world.alive[t as usize]
                && self.world.abnormal[t as usize] & crate::buff::ABN_SLEEP != 0
                && self.multi_target_in_range(o, t)
        })
    }
    pub fn global_note_count(&self, o: Uid) -> usize {
        self.global_talent_runtime
            .notes
            .iter()
            .filter(|n| n.source == o)
            .count()
            + self.remaining_tracking_note_count(o)
    }
    pub(crate) fn global_note_deliver(
        &mut self,
        o: Uid,
        t: Uid,
        times: u32,
        scale: Fp,
        dtype: DamageType,
    ) -> bool {
        if !self.global_plans(o).iter().any(|p| p.kind == Kind::Notes) {
            return false;
        }
        let scale=scale.mul(self.equipment_wave48_c_note_scale(o,t));
        for _ in 0..times {
            self.global_talent_runtime.notes.push(Note {
                source: o,
                target: t,
                pos: self.world.pos[o as usize],
                scale,
                dtype,
                outside: None,
            });
        }
        true
    }
    pub(crate) fn global_talent_attack(&mut self, o: Uid) -> bool {
        if !self.global_plans(o).iter().any(|p| p.kind == Kind::Notes) {
            return false;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let Some(t) = self.select_operator_targets(o, 1).first().copied() else {
            return true;
        };
        self.global_note_deliver(o, t, 1, Fp::ONE, DamageType::Magical);
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        self.gain_sp(o, 2);
        true
    }
    fn tick_global_notes(&mut self) {
        let notes = std::mem::take(&mut self.global_talent_runtime.notes);
        for mut n in notes {
            if !self.world.alive[n.source as usize] || !self.world.alive[n.target as usize] {
                continue;
            }
            // Text leaves flight speed unspecified; assume two tiles per second.
            let step = self.dt.mul(Fp::from_int(2));
            let dest = self.world.pos[n.target as usize];
            let d = crate::route::distance(n.pos, dest);
            if d <= step {
                self.deal_normal_damage_ex(
                    n.source,
                    n.target,
                    self.world.stats[n.source as usize].atk.mul(n.scale),
                    n.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                    false,
                );
                continue;
            }
            n.pos = (
                n.pos.0 + (dest.0 - n.pos.0).div(d).mul(step),
                n.pos.1 + (dest.1 - n.pos.1).div(d).mul(step),
            );
            let c = crate::world::World::cell_of(n.pos);
            let op = self.world.op[n.source as usize].as_ref().unwrap();
            let inside = c.row >= 0
                && c.col >= 0
                && c.row < self.level.height
                && c.col < self.level.width
                && op
                    .range_bits
                    .get((c.row * self.level.width + c.col) as usize / 64)
                    .is_some_and(|b| b & (1 << ((c.row * self.level.width + c.col) % 64)) != 0);
            if inside {
                n.outside = None;
            } else if n.outside.is_none() {
                n.outside = Some(self.play_time);
            }
            let delay = self
                .global_plans(n.source)
                .into_iter()
                .find(|p| p.kind == Kind::Notes)
                .unwrap()
                .v("delay");
            if n.outside
                .is_some_and(|start| self.play_time - start >= delay)
            {
                continue;
            }
            self.global_talent_runtime.notes.push(n);
        }
    }
    pub(crate) fn global_talent_buff_added(&mut self, spec: u32, t: Uid, source: Option<Uid>) {
        let Some(o) = source else {
            return;
        };
        let s = &self.buffs.specs[spec as usize];
        let fear = s.abnormal & crate::buff::ABN_FEARED != 0;
        let slow = s.key == "sluggish"
            || s.mods.iter().any(|&(a, f, v)| {
                a == Attr::MoveSpeed && matches!(f, FormulaItem::FinalScaler) && v < Fp::ONE
            });
        if slow || fear {
            self.global_talent_status(o, t, if fear { "fear" } else { "sluggish" });
        }
    }
    pub(crate) fn global_talent_element_taken(&mut self, t: Uid) {
        if !self.world.alive[t as usize] {
            return;
        }
        for p in self.global_plans(t) {
            if p.kind == Kind::FeverHurt {
                self.aura_gain_fever(p.v("cnt"));
            }
        }
    }
    pub(crate) fn global_talent_token_created(&mut self, o: Uid, t: Uid) -> bool {
        let mut dragon = false;
        for p in self.global_plans(o) {
            if p.kind == Kind::FirstDragon && !self.global_talent_runtime.dragons.contains_key(&o) {
                self.global_talent_runtime.dragons.insert(o, t);
                dragon = true;
            }
        }
        self.global_talent_token_upgraded(o, t);
        dragon
    }
    pub(crate) fn global_talent_token_upgraded(&mut self, o: Uid, t: Uid) {
        for p in self.global_plans(o) {
            if p.kind == Kind::TokenSpawnBurst {
                let pos = self.world.pos[t as usize];
                for e in self.live_hostiles() {
                    if self.world.alive[e as usize]
                        && crate::route::distance(pos, self.world.pos[e as usize])
                            <= p.v("range_radius")
                    {
                        self.deal_damage(
                            o,
                            e,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
    }
    pub(crate) fn global_talent_res_ratio(&self, t: Uid) -> Fp {
        let mut ratio = Fp::ZERO;
        for &o in &self.live_ops {
            for p in self.global_plans(o) {
                if p.kind == Kind::Notes && self.global_target(o, t, &p) {
                    let n = self
                        .global_talent_runtime
                        .note_counts
                        .get(&o)
                        .copied()
                        .unwrap_or(0);
                    ratio += p
                        .v("magic_resist_penetrate_ratio")
                        .mul(Fp::from_int(n as i64));
                }
            }
        }
        ratio.min(Fp::ONE)
    }
    pub(crate) fn global_device_plan(&self, o: Uid) -> Option<crate::prefab_active_extra::Plan> {
        self.global_plans(o)
            .into_iter()
            .find(|p| p.kind == Kind::DevicePen)
            .map(|p| crate::prefab_active_extra::Plan {
                kind: crate::prefab_active_extra::Kind::Devices,
                values: BTreeMap::new(),
                talents: vec![p.bb],
            })
    }
    pub(crate) fn global_device_life(&self, o: Uid) -> Fp {
        self.global_plans(o)
            .iter()
            .find(|p| p.kind == Kind::DevicePen)
            .map_or(Fp::from_int(30), |p| {
                p.v("duration") + p.bb.get("skill@extend_time").copied().unwrap_or(Fp::ZERO)
            })
    }
    pub(crate) fn global_device_mods(&self, o: Uid) -> Mods {
        self.global_plans(o)
            .iter()
            .find(|p| p.kind == Kind::DevicePen)
            .and_then(|p| {
                p.bb.get("skill@extend_time")
                    .and_then(|_| p.bb.get("skill@attack_speed"))
            })
            .map_or_else(Vec::new, |&v| {
                vec![(Attr::AttackSpeed, FormulaItem::Addition, v)]
            })
    }
    pub(crate) fn global_relay_target(&self, o: Uid) -> Option<Uid> {
        if !self.global_plans(o).iter().any(|p| p.kind == Kind::Relay) {
            return None;
        }
        let owner = self.world.op[o as usize].as_ref()?;
        let base = self.ops[owner.template as usize]
            .range
            .iter()
            .map(|(_, c)| *c)
            .max()
            .unwrap_or(0)
            + 2;
        for &token in &self.live_ops {
            if !self.world.alive[token as usize]
                || self.world.unit_meta[token as usize].token_host != Some(o)
                || !self.multi_target_in_range(o, token)
            {
                continue;
            }
            let tc = self.world.op[token as usize].as_ref()?;
            let (dr, dc) = crate::systems::deploy::rotate(0, 1, tc.range_dir);
            for &e in &self.live_hostiles() {
                if !self.world.alive[e as usize]
                    || self.world.abnormal[e as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
                {
                    continue;
                }
                let cell = crate::world::World::cell_of(self.world.pos[e as usize]);
                let row = cell.row - tc.tile.row;
                let col = cell.col - tc.tile.col;
                let forward = row * dr + col * dc;
                let lateral = row * dc - col * dr;
                // Text leaves overlap/width unspecified; assume a one-tile turning ray.
                if forward > 0 && forward <= base && lateral == 0 {
                    return Some(e);
                }
            }
        }
        None
    }
    pub(crate) fn global_talent_depart(&mut self, o: Uid) {
        let keys = self
            .global_talent_runtime
            .held
            .keys()
            .copied()
            .filter(|&(s, _, t)| s == o || t == o)
            .collect::<Vec<_>>();
        for k in keys {
            if let Some((b, _)) = self.global_talent_runtime.held.remove(&k) {
                self.remove_buff(b, "global_talent_departure");
            }
        }
    }
    pub(crate) fn global_talent_proc_scale(&mut self, o: Uid, prob: Fp) -> Fp {
        let Some(p) = self
            .global_plans(o)
            .into_iter()
            .find(|p| p.kind == Kind::Dagda)
        else {
            return Fp::ONE;
        };
        if !self.roll(prob) {
            return Fp::ONE;
        }
        let n = self
            .global_talent_runtime
            .stacks
            .get(&(o, Kind::Dagda))
            .copied()
            .unwrap_or(0);
        (p.v("atk_scale") + p.v("atk_up_each_time").mul(Fp::from_int(n as i64)))
            .min(p.v("atk_up_max_value"))
    }
    /// [STUB peak_performance] Same-attribute vigor grants take the highest value.
    /// Different attributes coexist; the ordinary override queue handles removal/re-entry.
    pub(crate) fn global_talent_prepare_buff(&mut self, id: u32) {
        let s = &mut self.buffs.specs[id as usize];
        if !s.key.starts_with("peak_performance") {
            return;
        }
        if let Some(&(a, _, v)) = s.mods.iter().find(|(a, f, _)| {
            matches!(
                (a, f),
                (Attr::Atk, FormulaItem::Multiplier) | (Attr::AttackSpeed, FormulaItem::Addition)
            )
        }) {
            s.override_key = format!("peak_performance:{}", a.bb_key());
            s.priority = v.raw().max(0);
            s.override_type = crate::buff::OverrideType::Default;
            s.independent_source = false;
        }
    }
}
