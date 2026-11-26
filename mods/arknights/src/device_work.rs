//! Device work, counter and range effects (fan-content capability "devices").
//!
//! The battle input may place devices (`Snapshot.devices`): each is an
//! ordinary predefined token (`predefines.tokenInsts` shape, appended to the
//! level's list before `predefined::plan`) whose body is an extracted
//! predefined prefab (`body`); the unit reports the device `id`
//! (`UnitMeta.id`, the settlement statistics key). On top of the body the
//! rule data of the input adds, all generic:
//!
//! - **Work SP.** Allied (non-predefined) operators on a tile 4-adjacent to
//!   the footprint are workers; SP rises by `work.spPerSec` per worker
//!   (at most `work.maxWorkers`) per second while the skill is idle.
//! - **Device skill.** At `skill.spCost` the player casts it with the
//!   ordinary skill operation on the device uid (`skillScript`, session
//!   `{"type":"skill","uid":<device>}`): `skill.buffs` go on the units in
//!   range for `skill.duration` seconds.
//! - **Counter.** `counter.initial` / `counter.max`; `rules` change it (or
//!   the SP) on observed events -- an ally / enemy death, an ally withdrawal,
//!   an ally skill start, an ally taking a hostile hit, the device's own
//!   skill, or elapsed time -- filtered by zone (range / work tiles / any)
//!   and by a buff the subject carries, counted every N events, with a
//!   cooldown and a cap. Each change emits `device_counter`; reaching zero
//!   emits `device_release` and, with `release`, replaces the device by the
//!   level enemy `release.enemy` on route `release.route`.
//! - **Range buffs.** `aura` buffs are kept on the units inside the range
//!   (grid distance from the footprint, Chebyshev or Manhattan) and removed
//!   when they leave -- the enter/leave lifecycle of the aura hosts, on the
//!   device's grid range.
//!
//! Buffs are buff_table rows (a key of the data's buff_table, or the row
//! inline), compiled by `buff::spec_from_buff_table`. No vanilla battle
//! carries a device, so no vanilla event or rule changes.
use crate::battle::Battle;
use crate::buff::{BuffUid, SourceKind, SpecId};
use crate::data::{Cell, Level, PredefinedInst};
use crate::event::{Kind, Payload, Side, Sink, UnitRef};
use crate::fp::Fp;
use crate::world::Uid;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

fn one() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    #[default]
    Chebyshev,
    Manhattan,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeRule {
    #[serde(default = "one")]
    pub radius: u32,
    #[serde(default)]
    pub metric: Metric,
}

impl Default for RangeRule {
    fn default() -> Self {
        Self { radius: 1, metric: Metric::Chebyshev }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Targets {
    #[default]
    Allies,
    Enemies,
    All,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// Units inside the device range.
    #[default]
    Range,
    /// Every live unit of the targeted sides.
    Global,
}

/// One buff_table row (`buff`: key or inline row) and who receives it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffRef {
    pub buff: Value,
    #[serde(default)]
    pub targets: Targets,
    #[serde(default)]
    pub scope: Scope,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkRule {
    pub sp_per_sec: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_workers: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSkill {
    pub sp_cost: f64,
    #[serde(default)]
    pub init_sp: f64,
    pub duration: f64,
    #[serde(default)]
    pub buffs: Vec<BuffRef>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    pub initial: i32,
    pub max: i32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum On {
    AllyDeath,
    EnemyDeath,
    AllyRetreat,
    AllySkill,
    AllyHit,
    DeviceSkill,
    Time,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    #[default]
    Range,
    Work,
    Any,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Counter,
    Sp,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub on: On,
    #[serde(default)]
    pub zone: Zone,
    #[serde(default)]
    pub target: Target,
    pub delta: f64,
    /// Apply once per this many matching events.
    #[serde(default = "one")]
    pub every: u32,
    /// `time` rules: seconds between applications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    /// Seconds after an application during which matches are ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<f64>,
    /// At most this many applications per battle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_times: Option<u32>,
    /// The subject must carry an enabled buff of this key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buff: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// Enemy key of the level's `enemyDbRefs`.
    pub enemy: String,
    /// Route index the released enemy walks.
    pub route: usize,
}

/// Snapshot `devices`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInput {
    pub id: String,
    pub body: String,
    /// `[col, row]`, engine grid (row 0 at the bottom).
    pub cell: [i32; 2],
    /// Footprint for range and work tiles (default: `cell`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<[i32; 2]>,
    /// Native `SharedConsts.Direction` (0 UP, 1 RIGHT, 2 DOWN, 3 LEFT).
    #[serde(default)]
    pub direction: i64,
    #[serde(default)]
    pub range: RangeRule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<WorkRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<DeviceSkill>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aura: Vec<BuffRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<Counter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<Release>,
}

/// Snapshot `deviceScript`: a player operation on a device (`op`
/// `"release"`: liberate it now).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceOrder {
    pub tick: u32,
    /// Device id (`DeviceInput.id`).
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
    pub op: String,
}

#[derive(Clone, Debug, Default)]
struct RuleRt {
    seen: u32,
    times: u32,
    last: Option<Fp>,
}

#[derive(Clone, Debug)]
struct DeviceRt {
    input: usize,
    uid: Uid,
    footprint: Vec<Cell>,
    sp: Fp,
    sp_cost: Fp,
    sp_rate: Fp,
    max_workers: usize,
    duration: Fp,
    skill_specs: Vec<(SpecId, Targets, Scope)>,
    aura_specs: Vec<(SpecId, Targets, Scope)>,
    counter_initial: Option<i32>,
    released: bool,
    counter: Option<(i32, i32)>,
    active: Option<(Fp, Vec<BuffUid>)>,
    aura: Vec<(Uid, usize, BuffUid)>,
    rules: Vec<RuleRt>,
    workers: usize,
    gone: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Devices {
    any: bool,
    inputs: Vec<DeviceInput>,
    rt: Vec<DeviceRt>,
    /// Pending rule hits from the observers: (device, rule).
    hits: Vec<(usize, usize)>,
    pub(crate) orders: Vec<DeviceOrder>,
    /// This frame's device orders: (uid, op, result).
    pub(crate) results: Vec<(Uid, String, Result<(), String>)>,
}

fn cell(c: [i32; 2]) -> Cell {
    Cell { col: c[0], row: c[1] }
}

/// Appends the input devices to the level's predefined list (before
/// `predefined::plan`), aliased `device#<n>`.
pub(crate) fn inject(level: &mut Level, devices: &[DeviceInput]) {
    for (n, d) in devices.iter().enumerate() {
        let alias = format!("device#{n}");
        let raw = json!({"position":{"row":d.cell[1],"col":d.cell[0]},"direction":d.direction,"hidden":false,"alias":alias,
            "inst":{"characterKey":d.body,"level":1,"phase":0,"favorPoint":0,"potentialRank":0},"skillIndex":-1,"mainSkillLvl":1});
        level.predefined.push(PredefinedInst {
            alias,
            hidden: false,
            raw,
            key: d.body.clone(),
            cell: cell(d.cell),
            direction: d.direction,
            level: 1,
            phase: 0,
            potential_rank: 0,
            skill_index: -1,
            main_skill_lvl: 1,
            token: true,
            executed: false,
            creation_refusal: None,
        });
    }
}

impl<S: Sink> Battle<S> {
    fn device_spec(&mut self, data: &crate::data::GameData, r: &BuffRef, life: Option<Fp>) -> Result<(SpecId, Targets, Scope), String> {
        let row = match &r.buff {
            Value::String(k) => data.buff_table.get(k).cloned().ok_or_else(|| format!("buff {k}: not in buff_table"))?,
            v @ Value::Object(_) => v.clone(),
            v => return Err(format!("buff {v}: key or buff_table row expected")),
        };
        let spec = crate::buff::spec_from_buff_table(&row, life, SourceKind::Tile)?;
        Ok((self.buffs.register(spec), r.targets, r.scope))
    }

    /// After `spawn_predefined`: bind each input device to its unit.
    pub(crate) fn init_devices(&mut self, data: &crate::data::GameData, snap: &crate::snapshot::Snapshot) {
        if snap.devices.is_empty() {
            return;
        }
        self.devices.inputs = snap.devices.clone();
        self.devices.orders = snap.device_script.clone();
        self.devices.orders.sort_by_key(|o| o.tick);
        for (n, d) in snap.devices.iter().enumerate() {
            let c = cell(d.cell);
            let uid = (c.row >= 0 && c.col >= 0 && c.row < self.level.height && c.col < self.level.width)
                .then(|| self.op_at_cell[(c.row * self.level.width + c.col) as usize])
                .flatten()
                .filter(|&u| self.world.unit_meta[u as usize].predefined);
            let Some(uid) = uid else {
                let why = self.level.predefined.iter().find(|p| p.alias == format!("device#{n}")).and_then(|p| p.creation_refusal.clone());
                self.refuse(crate::backend::Mech::PredefinedToken, format!("device {}: body {} not placed ({})", d.id, d.body, why.unwrap_or_default()));
                continue;
            };
            let built = (|| -> Result<DeviceRt, String> {
                let mut skill_specs = Vec::new();
                let mut aura_specs = Vec::new();
                let (mut sp_cost, mut init, mut duration) = (Fp::ZERO, Fp::ZERO, Fp::ZERO);
                if let Some(s) = &d.skill {
                    duration = Fp::from_data(s.duration);
                    sp_cost = Fp::from_data(s.sp_cost);
                    init = Fp::from_data(s.init_sp).min(sp_cost);
                    for b in &s.buffs {
                        skill_specs.push(self.device_spec(data, b, Some(duration))?);
                    }
                }
                for b in &d.aura {
                    aura_specs.push(self.device_spec(data, b, None)?);
                }
                if let Some(r) = &d.release {
                    if !self.level.enemies.iter().any(|e| e.key == r.enemy) {
                        return Err(format!("release enemy {} not in the level's enemyDbRefs", r.enemy));
                    }
                    if self.level.routes.get(r.route).and_then(Option::as_ref).is_none() {
                        return Err(format!("release route {} missing", r.route));
                    }
                }
                let footprint = if d.cells.is_empty() { vec![c] } else { d.cells.iter().copied().map(cell).collect() };
                Ok(DeviceRt {
                    input: n,
                    uid,
                    footprint,
                    sp: init,
                    sp_cost,
                    sp_rate: d.work.as_ref().map_or(Fp::ZERO, |w| Fp::from_data(w.sp_per_sec)),
                    max_workers: d.work.as_ref().and_then(|w| w.max_workers).map_or(usize::MAX, |m| m as usize),
                    duration,
                    skill_specs,
                    aura_specs,
                    counter_initial: d.counter.as_ref().map(|c| c.initial.clamp(0, c.max)),
                    released: false,
                    counter: d.counter.as_ref().map(|c| (c.initial.clamp(0, c.max), c.max)),
                    active: None,
                    aura: Vec::new(),
                    rules: vec![RuleRt::default(); d.rules.len()],
                    workers: 0,
                    gone: false,
                })
            })();
            match built {
                Ok(rt) => {
                    self.world.unit_meta[uid as usize].id = d.id.clone();
                    self.devices.rt.push(rt);
                }
                Err(why) => self.refuse(crate::backend::Mech::PredefinedToken, format!("device {}: {why}", d.id)),
            }
        }
        self.devices.any = !self.devices.rt.is_empty();
    }

    fn device_of(&self, uid: Uid) -> Option<usize> {
        self.devices.rt.iter().position(|d| d.uid == uid && !d.gone)
    }

    /// The battle input placed devices (summary / state carry device fields).
    pub fn devices_any(&self) -> bool {
        self.devices.any
    }

    /// Footprint of a live input device (battle_stats.rs shares it).
    pub(crate) fn device_footprint(&self, uid: Uid) -> Option<&[Cell]> {
        self.device_of(uid).map(|i| self.devices.rt[i].footprint.as_slice())
    }

    /// Grid distance of `c` from the device footprint.
    fn device_dist(&self, i: usize, c: Cell) -> u32 {
        let metric = self.devices.inputs[self.devices.rt[i].input].range.metric;
        self.devices.rt[i].footprint.iter().map(|f| {
            let (dr, dc) = ((f.row - c.row).unsigned_abs(), (f.col - c.col).unsigned_abs());
            match metric { Metric::Chebyshev => dr.max(dc), Metric::Manhattan => dr + dc }
        }).min().unwrap_or(u32::MAX)
    }

    fn device_in_range(&self, i: usize, u: Uid) -> bool {
        self.device_dist(i, crate::world::World::cell_of(self.world.pos[u as usize])) <= self.devices.inputs[self.devices.rt[i].input].range.radius
    }

    fn device_work_tile(&self, i: usize, u: Uid) -> bool {
        let Some(op) = self.world.op[u as usize].as_ref() else { return false };
        let t = op.tile;
        let fp = &self.devices.rt[i].footprint;
        !fp.contains(&t) && fp.iter().any(|f| (f.row - t.row).abs() + (f.col - t.col).abs() == 1)
    }

    fn device_targets(&self, i: usize, t: Targets, scope: Scope) -> Vec<Uid> {
        let me = self.devices.rt[i].uid;
        let ally = t != Targets::Enemies;
        let enemy = t != Targets::Allies;
        let inside = |u: Uid| scope == Scope::Global || self.device_in_range(i, u);
        let mut out = Vec::new();
        if ally {
            out.extend(self.live_ops.iter().copied().filter(|&u| u != me && self.world.alive[u as usize] && self.device_of(u).is_none() && inside(u)));
        }
        if enemy {
            out.extend(self.live_enemies.iter().copied().filter(|&u| self.world.alive[u as usize] && inside(u)));
        }
        out
    }

    /// Player-input phase: due device orders run once each.
    pub(crate) fn device_orders(&mut self) {
        if !self.devices.any {
            return;
        }
        self.devices.results.clear();
        if self.devices.orders.first().is_none_or(|o| o.tick > self.frame) {
            return;
        }
        let n = self.devices.orders.iter().take_while(|o| o.tick <= self.frame).count();
        for o in self.devices.orders.drain(..n).collect::<Vec<_>>() {
            let i = self.devices.rt.iter().position(|d| !d.gone && o.uid.map_or(self.devices.inputs[d.input].id == o.id, |u| u == d.uid));
            let uid = i.map_or(o.uid.unwrap_or(u32::MAX), |i| self.devices.rt[i].uid);
            let result = match (i, o.op.as_str()) {
                (None, _) => Err("device_not_present".to_string()),
                (Some(i), "release") => {
                    self.device_release(i, "manual");
                    Ok(())
                }
                (Some(_), op) => Err(format!("device_op_unknown:{op}")),
            };
            self.devices.results.push((uid, o.op, result));
        }
    }

    /// The device id bound to `uid`, present or not.
    pub(crate) fn device_id_bound(&self, uid: Uid) -> Option<String> {
        self.devices.rt.iter().find(|d| d.uid == uid).map(|d| self.devices.inputs[d.input].id.clone())
    }

    /// The device a live unit is (session input checks).
    pub(crate) fn device_id_of(&self, uid: Uid) -> Option<String> {
        if !self.devices.any {
            return None;
        }
        self.device_of(uid).map(|i| self.devices.inputs[self.devices.rt[i].input].id.clone())
    }

    /// Ordinary skill order on a device uid (`skill_manual_order`).
    pub(crate) fn device_skill_order(&mut self, uid: Uid) -> Option<Result<(), &'static str>> {
        if !self.devices.any {
            return None;
        }
        let i = self.device_of(uid)?;
        let d = &self.devices.rt[i];
        let r = if self.devices.inputs[d.input].skill.is_none() {
            Err("device_has_no_skill")
        } else if d.active.is_some() {
            Err("device_skill_active")
        } else if d.sp < d.sp_cost {
            Err("device_skill_not_ready")
        } else {
            Ok(())
        };
        if r.is_ok() {
            self.device_skill_start(i);
        }
        Some(r)
    }

    fn device_skill_start(&mut self, i: usize) {
        let (uid, cost, duration) = (self.devices.rt[i].uid, self.devices.rt[i].sp_cost, self.devices.rt[i].duration);
        let sp_pre = self.devices.rt[i].sp;
        self.devices.rt[i].sp = (sp_pre - cost).max(Fp::ZERO);
        let sp_post = self.devices.rt[i].sp;
        let mut buffs = Vec::new();
        for (spec, t, scope) in self.devices.rt[i].skill_specs.clone() {
            for u in self.device_targets(i, t, scope) {
                if let Some(b) = self.add_buff(spec, u, Some(uid)) {
                    buffs.push(b);
                }
            }
        }
        self.devices.rt[i].active = Some((duration, buffs));
        let me = self.world.uref(uid);
        let skill_id = format!("{}:skill", self.devices.inputs[self.devices.rt[i].input].id);
        self.emit(Kind::SkillStart, Some(me), None, || Payload::Skill {
            skill_id, family: "device", trigger: "manual", sp_pre, sp_post, charges: 0, duration, anim: None, cast_ticks: 0,
        });
        self.device_hit(i, On::DeviceSkill);
    }

    fn device_skill_end(&mut self, i: usize, reason: &'static str) {
        let Some((_, buffs)) = self.devices.rt[i].active.take() else { return };
        for b in buffs {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "device_skill_end");
            }
        }
        let me = self.world.uref(self.devices.rt[i].uid);
        let skill_id = format!("{}:skill", self.devices.inputs[self.devices.rt[i].input].id);
        self.emit(Kind::SkillEnd, Some(me), None, || Payload::SkillEnd { skill_id, reason });
    }

    /// Records the rules of device `i` that `on` matches with no subject.
    fn device_hit(&mut self, i: usize, on: On) {
        for (r, rule) in self.devices.inputs[self.devices.rt[i].input].rules.iter().enumerate() {
            if rule.on == on {
                self.devices.hits.push((i, r));
            }
        }
    }

    /// Records the rules an event of `subject` matches, per device.
    fn device_observe(&mut self, on: On, subject: Uid) {
        for i in 0..self.devices.rt.len() {
            if self.devices.rt[i].gone || self.devices.rt[i].uid == subject {
                continue;
            }
            let input = self.devices.rt[i].input;
            for r in 0..self.devices.inputs[input].rules.len() {
                let rule = &self.devices.inputs[input].rules[r];
                if rule.on != on {
                    continue;
                }
                let zone_ok = match rule.zone {
                    Zone::Any => true,
                    Zone::Range => self.device_in_range(i, subject),
                    Zone::Work => self.device_work_tile(i, subject),
                };
                if zone_ok && rule.buff.as_deref().is_none_or(|k| self.buffs.contains_enabled(subject, k, None)) {
                    self.devices.hits.push((i, r));
                }
            }
        }
    }

    fn device_ally(&self, u: Uid) -> bool {
        self.world.op.get(u as usize).is_some_and(Option::is_some) && self.world.side[u as usize] == Side::Ally && !self.world.unit_meta[u as usize].predefined
    }

    /// `Battle::emit` observer.
    #[inline]
    pub(crate) fn device_event(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>) {
        if !self.devices.any {
            return;
        }
        match kind {
            Kind::SkillStart => {
                if let Some(s) = src.filter(|s| self.device_ally(s.uid)) {
                    self.device_observe(On::AllySkill, s.uid);
                }
            }
            Kind::DamageSettle => {
                if let (Some(s), Some(d)) = (src, dst) {
                    if s.side != d.side && self.device_ally(d.uid) {
                        self.device_observe(On::AllyHit, d.uid);
                    }
                }
            }
            _ => {}
        }
    }

    /// `finish_unit_code_inner` observer (after `death`).
    pub(crate) fn device_finish(&mut self, uid: Uid, code: u8) {
        if !self.devices.any {
            return;
        }
        if let Some(i) = self.device_of(uid) {
            self.device_drop(i);
            return;
        }
        let death = crate::world::finish::is_death(code);
        if self.device_ally(uid) {
            if death {
                self.device_observe(On::AllyDeath, uid);
            } else if code == crate::world::finish::WITHDRAW {
                self.device_observe(On::AllyRetreat, uid);
            }
        } else if death && self.world.enemy[uid as usize].is_some() {
            self.device_observe(On::EnemyDeath, uid);
        }
    }

    fn device_drop(&mut self, i: usize) {
        self.device_skill_end(i, "device_gone");
        for (_, _, b) in std::mem::take(&mut self.devices.rt[i].aura) {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "device_gone");
            }
        }
        self.devices.rt[i].gone = true;
    }

    fn device_apply(&mut self, i: usize, r: usize) {
        let rule = self.devices.inputs[self.devices.rt[i].input].rules[r].clone();
        let st = &mut self.devices.rt[i].rules[r];
        st.seen += 1;
        if st.seen % rule.every.max(1) != 0 || rule.max_times.is_some_and(|m| st.times >= m) {
            return;
        }
        if let (Some(cd), Some(last)) = (rule.cooldown, st.last) {
            if self.play_time - last < Fp::from_data(cd) {
                return;
            }
        }
        st.times += 1;
        st.last = Some(self.play_time);
        match rule.target {
            Target::Sp => {
                let d = &mut self.devices.rt[i];
                if d.active.is_none() {
                    d.sp = (d.sp + Fp::from_data(rule.delta)).max(Fp::ZERO).min(d.sp_cost);
                }
            }
            Target::Counter => {
                let Some((pre, max)) = self.devices.rt[i].counter else { return };
                let post = (pre + rule.delta.round() as i32).clamp(0, max);
                if post == pre {
                    return;
                }
                self.devices.rt[i].counter = Some((post, max));
                let me = self.world.uref(self.devices.rt[i].uid);
                let id = self.devices.inputs[self.devices.rt[i].input].id.clone();
                self.emit(Kind::DeviceCounter, Some(me), None, || {
                    let mut logic = Map::new();
                    logic.insert("device".into(), json!(id));
                    logic.insert("rule".into(), json!(r));
                    logic.insert("max".into(), json!(max));
                    let mut a = Map::new();
                    a.insert("counter".into(), json!(pre));
                    let mut b = Map::new();
                    b.insert("counter".into(), json!(post));
                    Payload::Raw { logic, pre: a, post: b }
                });
                self.unit_rule_device(&id, if post > pre { crate::unit_rules::DeviceEvent::Up } else { crate::unit_rules::DeviceEvent::Down });
                if post == 0 {
                    self.device_release(i, "counter");
                }
            }
        }
    }

    /// Counter at zero or a manual release: `device_release`, then the
    /// release enemy (if any) replaces the device.
    fn device_release(&mut self, i: usize, reason: &'static str) {
        if self.devices.rt[i].released {
            return;
        }
        self.devices.rt[i].released = true;
        let uid = self.devices.rt[i].uid;
        let input = self.devices.rt[i].input;
        let release = self.devices.inputs[input].release.clone();
        let me = self.world.uref(uid);
        let id = self.devices.inputs[input].id.clone();
        let enemy = release.as_ref().map(|r| r.enemy.clone());
        self.emit(Kind::DeviceRelease, Some(me), None, || {
            let mut logic = Map::new();
            logic.insert("device".into(), json!(id));
            logic.insert("enemy".into(), json!(enemy));
            logic.insert("reason".into(), json!(reason));
            Payload::Raw { logic, pre: Map::new(), post: Map::new() }
        });
        self.unit_rule_device(&id, crate::unit_rules::DeviceEvent::Release);
        let Some(r) = release else { return };
        self.device_drop(i);
        self.finish_unit_code(uid, None, "device_release", crate::world::finish::OTHER);
        let t = self.level.enemies.iter().position(|e| e.key == r.enemy).expect("checked at init");
        let start = self.level.routes[r.route].as_ref().expect("checked at init").start;
        let before = self.world.len();
        let now = self.play_time;
        self.spawn_at(t, r.route, crate::route::centre(start), 0, now, now, (usize::MAX, usize::MAX, usize::MAX), None);
        if self.world.len() > before {
            self.set_summoned_enemy_managed(before as Uid, true, false);
        } else {
            self.refuse(crate::backend::Mech::Component, format!("device {}: release enemy {} birth failed", self.devices.inputs[input].id, r.enemy));
        }
    }

    /// End of frame: work SP, skill time, range buffs, time rules, rule hits.
    pub(crate) fn devices_frame(&mut self) {
        if !self.devices.any {
            return;
        }
        let dt = self.dt;
        for i in 0..self.devices.rt.len() {
            if self.devices.rt[i].gone {
                continue;
            }
            let uid = self.devices.rt[i].uid;
            if !self.world.alive[uid as usize] {
                self.device_drop(i);
                continue;
            }
            // Work.
            let workers = self.live_ops.iter().filter(|&&u| self.device_ally(u) && self.world.alive[u as usize] && self.device_work_tile(i, u)).count();
            let d = &mut self.devices.rt[i];
            d.workers = workers;
            let n = workers.min(d.max_workers);
            if d.active.is_none() && n > 0 && d.sp < d.sp_cost {
                d.sp = (d.sp + d.sp_rate.mul(Fp::from_int(n as i64)).mul(dt)).min(d.sp_cost);
            }
            // Skill time.
            let ended = match d.active.as_mut() {
                Some((rem, _)) => {
                    *rem = *rem - dt;
                    *rem <= Fp::ZERO
                }
                None => false,
            };
            if ended {
                self.device_skill_end(i, "duration");
            }
            // Range buffs.
            if !self.devices.rt[i].aura_specs.is_empty() {
                let old = std::mem::take(&mut self.devices.rt[i].aura);
                let mut keep = Vec::new();
                for (k, (spec, t, scope)) in self.devices.rt[i].aura_specs.clone().into_iter().enumerate() {
                    let targets = self.device_targets(i, t, scope);
                    self.range_buffs_hold(&old, &mut keep, k, spec, uid, targets);
                }
                self.range_buffs_release(old, &keep, "device_range_leave");
                self.devices.rt[i].aura = keep;
            }
            // Time rules: one application per elapsed interval.
            let input = self.devices.rt[i].input;
            for r in 0..self.devices.inputs[input].rules.len() {
                let rule = &self.devices.inputs[input].rules[r];
                if rule.on != On::Time {
                    continue;
                }
                let Some(iv) = rule.interval.filter(|v| *v > 0.0).map(Fp::from_data) else { continue };
                let n_now = self.play_time.div(iv).floor_int();
                let n_pre = (self.play_time - dt).div(iv).floor_int();
                if n_now > n_pre {
                    self.devices.hits.push((i, r));
                }
            }
        }
        for (i, r) in std::mem::take(&mut self.devices.hits) {
            if !self.devices.rt[i].gone {
                self.device_apply(i, r);
            }
        }
    }

    fn device_json(&self, d: &DeviceRt) -> Value {
        let input = &self.devices.inputs[d.input];
        let skill = input.skill.is_some();
        json!({"uid":d.uid,"id":input.id,"col":input.cell[0],"row":input.cell[1],"cells":d.footprint.iter().map(|c|[c.col,c.row]).collect::<Vec<_>>(),
            "radius":input.range.radius,"sp":d.sp.to_f64(),"sp_cost":skill.then(||d.sp_cost.to_f64()),
            "ready":skill && !d.gone && d.active.is_none() && d.sp >= d.sp_cost,"active":d.active.is_some(),
            "remaining":d.active.as_ref().map(|a|a.0.to_f64()),"counter":d.counter.map(|c|c.0),"counter_max":d.counter.map(|c|c.1),
            "workers":d.workers,"released":d.released,"present":!d.gone})
    }

    /// The device fields of a unit row (`session_units`, `state.units`).
    pub(crate) fn device_row(&self, uid: Uid) -> Option<Value> {
        if !self.devices.any {
            return None;
        }
        Some(self.device_json(&self.devices.rt[self.device_of(uid)?]))
    }

    /// `state.devices`: every bound device, present or not.
    pub(crate) fn device_rows(&self) -> Vec<Value> {
        self.devices.rt.iter().map(|d| self.device_json(d)).collect()
    }

    /// `summary.devices`: `{ <id>: {counter, counterInitial, counterDelta, released} }`.
    pub fn device_summary(&self) -> Value {
        let mut out = Map::new();
        for d in &self.devices.rt {
            let c = d.counter.map(|c| c.0);
            out.insert(self.devices.inputs[d.input].id.clone(), json!({"counter":c,"counterInitial":d.counter_initial,
                "counterDelta":c.zip(d.counter_initial).map(|(c,i)|c-i),"released":d.released}));
        }
        Value::Object(out)
    }

    /// Adds `device` to the rows of device units in a `calib_sample` value.
    pub(crate) fn device_rows_into(&self, sample: &mut Value) {
        if !self.devices.any {
            return;
        }
        for row in sample["units"].as_array_mut().into_iter().flatten() {
            if let Some(d) = row["uid"].as_u64().and_then(|u| self.device_row(u as Uid)) {
                row["device"] = d;
            }
        }
    }

    /// `state.skills` rows of the device skills.
    pub(crate) fn device_skill_rows(&self) -> Vec<Value> {
        if !self.devices.any {
            return Vec::new();
        }
        self.devices.rt.iter().filter(|d| !d.gone && self.devices.inputs[d.input].skill.is_some()).map(|d| {
            json!({"uid":d.uid,"device":true,"ready":d.active.is_none() && d.sp >= d.sp_cost,"sp":d.sp.to_f64(),"sp_cost":d.sp_cost.to_f64(),
                "active":d.active.is_some(),"remaining":d.active.as_ref().map(|a|a.0.to_f64())})
        }).collect()
    }
}
