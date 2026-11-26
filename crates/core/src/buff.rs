//! Generic buff, status-flag, override-group, stacking, lifetime, and
//! attribute-modifier folding store.
//!
//! [`BuffStore`] is parameterized over any spec type implementing
//! [`BuffSpecView`]. Standalone simulations can use [`CoreBuffSpec`] directly,
//! while rule packs can attach richer effect graphs or trigger payloads without
//! duplicating override, priority, stacking, or modifier-folding logic.

use crate::attributes::{process_final_scaler, Attr, FormulaItem};
use crate::buff_iteration::{OwnedIteratorGuard, OwnerEventState};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::world::Uid;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub type BuffUid = u32;
pub type SpecId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideType {
    Default,
    Stack,
    Unique,
    Extend,
    ExtendTime,
}

impl OverrideType {
    pub fn from_native(v: i64) -> Self {
        match v {
            1 => OverrideType::Stack,
            2 => OverrideType::Unique,
            3 => OverrideType::Extend,
            4 => OverrideType::ExtendTime,
            _ => OverrideType::Default,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OverrideType::Default => "DEFAULT",
            OverrideType::Stack => "STACK",
            OverrideType::Unique => "UNIQUE",
            OverrideType::Extend => "EXTEND",
            OverrideType::ExtendTime => "EXTEND_TIME",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Skill,
    Talent,
    EnemyTalent,
    Relic,
    Outer,
    Extra,
    Tile,
    Rune,
    Abnormal,
    LevelGlobal,
}

impl SourceKind {
    pub fn name(self) -> &'static str {
        match self {
            SourceKind::Skill => "skill",
            SourceKind::Talent => "talent",
            SourceKind::EnemyTalent => "enemy_talent",
            SourceKind::Relic => "relic",
            SourceKind::Outer => "outer",
            SourceKind::Extra => "extra",
            SourceKind::Tile => "tile",
            SourceKind::Rune => "rune",
            SourceKind::Abnormal => "abnormal",
            SourceKind::LevelGlobal => "level_global",
        }
    }
}

// Status flag bitmask constants.
pub const ABN_STUNNED: u32 = 1;
pub const ABN_FROZEN: u32 = 2;
pub const ABN_UNBALANCE_IMMUNE: u32 = 4;
pub const ABN_INVINCIBLE: u32 = 8;
pub const ABN_UNMOVABLE: u32 = 16;
pub const ABN_BLOCK_FREE: u32 = 32;
pub const ABN_DISARMED: u32 = 64;
pub const ABN_UNMOVABLE_PRIVATE: u32 = 128;
pub const ABN_UNMOVABLE_ANY: u32 = ABN_UNMOVABLE | ABN_UNMOVABLE_PRIVATE;
pub const ABN_TARGET_FREE: u32 = 256;
pub const ABN_INVISIBLE: u32 = 512;
pub const ABN_ALLY_TARGET_FREE: u32 = 1024;
pub const ABN_PALSY: u32 = 2048;
pub const ABN_HEAL_FREE: u32 = 4096;
pub const ABN_FORCE_DISARMED: u32 = 8192;
pub const ABN_DISABLE_COMBAT: u32 = 16384;
pub const ABN_UNDEADABLE: u32 = 32768;
pub const ABN_HIDDEN: u32 = 65536;
pub const ABN_SP_RECOVER_STOPPED: u32 = 1 << 17;
pub const ABN_SP_MODIFY_STOPPED: u32 = 1 << 18;
pub const ABN_SKILL_NOT_ACTIVATABLE: u32 = 1 << 19;
pub const ABN_ELEMENT_FREE_ALL: u32 = 1 << 20;
pub const ABN_LEVITATE: u32 = 1 << 25;
pub const ABN_COLD: u32 = 1 << 26;
pub const ABN_DISARMED_COMBAT: u32 = 1 << 27;
pub const ABN_SILENCED: u32 = 1 << 28;
pub const ABN_SLEEP: u32 = 1 << 29;
pub const ABN_FEARED: u32 = 1 << 30;
pub const ABN_CAMOUFLAGE: u32 = 1 << 31;

pub const ABN_DISARMED_ANY: u32 = ABN_DISARMED | ABN_FORCE_DISARMED;
pub const ABN_TARGET_FREE_SET: u32 = ABN_TARGET_FREE | ABN_INVINCIBLE | ABN_INVISIBLE;
pub const ABN_SELECTION_ONLY: u32 = ABN_TARGET_FREE | ABN_INVISIBLE | ABN_ALLY_TARGET_FREE;

/// Attack override parameters carried by buff effects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackMod {
    pub scale: Fp,
    pub times: u32,
    pub max_target: u32,
    pub dtype: Option<DamageType>,
}

impl AttackMod {
    pub const NORMAL: AttackMod = AttackMod {
        scale: Fp::ONE,
        times: 1,
        max_target: 1,
        dtype: None,
    };
}

/// Read-only interface that [`BuffStore`] requires from any buff specification type.
pub trait BuffSpecView: Clone {
    fn key(&self) -> &str;
    fn override_key(&self) -> &str;
    fn override_type(&self) -> OverrideType;
    fn max_stack(&self) -> i32;
    fn refresh_when_stack_max(&self) -> bool;
    fn clear_all_when_time_up(&self) -> bool;
    fn max_valid_stack(&self) -> i32;
    fn independent_source(&self) -> bool;
    fn mods(&self) -> &[(Attr, FormulaItem, Fp)];
    fn abnormal(&self) -> u32;
    fn abnormal_immune(&self) -> u32;
    fn effective_priority(&self) -> i64;
    fn on_event_priority(&self) -> i32;
    fn life(&self) -> Option<Fp>;
    fn status_resistable(&self) -> bool;
    fn trigger_count(&self) -> Option<i32> {
        Some(0)
    }
    fn side_any(&self) -> bool {
        false
    }
    fn has_damage_scale(&self) -> bool {
        false
    }
    fn forbids_retreat(&self) -> bool {
        false
    }
}

/// Self-contained core buff specification with no external rule-pack payloads.
#[derive(Clone, Debug)]
pub struct CoreBuffSpec {
    pub key: String,
    pub override_key: String,
    pub override_type: OverrideType,
    pub max_stack: i32,
    pub refresh_when_stack_max: bool,
    pub clear_all_when_time_up: bool,
    pub max_valid_stack: i32,
    pub independent_source: bool,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub abnormal: u32,
    pub abnormal_immune: u32,
    pub priority: i64,
    pub on_event_priority: i32,
    pub life: Option<Fp>,
    pub source_kind: SourceKind,
    pub status_resistable: bool,
}

impl CoreBuffSpec {
    pub fn simple(
        key: impl Into<String>,
        source_kind: SourceKind,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Self {
        let key = key.into();
        Self {
            override_key: key.clone(),
            key,
            override_type: OverrideType::Default,
            max_stack: 1,
            refresh_when_stack_max: false,
            clear_all_when_time_up: false,
            max_valid_stack: -1,
            independent_source: false,
            mods,
            abnormal: 0,
            abnormal_immune: 0,
            priority: -1,
            on_event_priority: 0,
            life,
            source_kind,
            status_resistable: false,
        }
    }

    pub fn effective_priority(&self) -> i64 {
        if self.priority >= 0 {
            return self.priority;
        }
        let sum: f64 = self.mods.iter().map(|m| m.2.to_f64()).sum();
        (sum * 1000.0).round() as i64
    }
}

impl BuffSpecView for CoreBuffSpec {
    fn key(&self) -> &str {
        &self.key
    }
    fn override_key(&self) -> &str {
        &self.override_key
    }
    fn override_type(&self) -> OverrideType {
        self.override_type
    }
    fn max_stack(&self) -> i32 {
        self.max_stack
    }
    fn refresh_when_stack_max(&self) -> bool {
        self.refresh_when_stack_max
    }
    fn clear_all_when_time_up(&self) -> bool {
        self.clear_all_when_time_up
    }
    fn max_valid_stack(&self) -> i32 {
        self.max_valid_stack
    }
    fn independent_source(&self) -> bool {
        self.independent_source
    }
    fn mods(&self) -> &[(Attr, FormulaItem, Fp)] {
        &self.mods
    }
    fn abnormal(&self) -> u32 {
        self.abnormal
    }
    fn abnormal_immune(&self) -> u32 {
        self.abnormal_immune
    }
    fn effective_priority(&self) -> i64 {
        CoreBuffSpec::effective_priority(self)
    }
    fn on_event_priority(&self) -> i32 {
        self.on_event_priority
    }
    fn life(&self) -> Option<Fp> {
        self.life
    }
    fn status_resistable(&self) -> bool {
        self.status_resistable
    }
}

/// Live buff instance attached to an owner entity.
#[derive(Clone, Copy, Debug)]
pub struct BuffInst {
    pub existing_time: Fp,
    pub trigger_count: Option<i32>,
    pub triggerable: bool,
    pub uid: BuffUid,
    pub spec: SpecId,
    pub owner: Uid,
    pub source: Option<Uid>,
    pub stack: i32,
    pub remaining: Option<Fp>,
    /// Instance-local lifetime override set by runtime duration rewrites.
    pub life_override: Option<Fp>,
    pub enabled: bool,
    pub override_registered: bool,
    pub finished: bool,
    pub priority: i64,
    pub on_event_priority: i32,
    pub max_stack: i32,
}

#[derive(Clone, Debug)]
pub enum AddOutcome {
    New {
        uid: BuffUid,
        enabled: bool,
        suppressed: Vec<BuffUid>,
    },
    Stacked {
        uid: BuffUid,
        pre: i32,
        post: i32,
    },
    Refreshed {
        uid: BuffUid,
        pre: Option<Fp>,
        post: Option<Fp>,
    },
    Dropped {
        incumbent: BuffUid,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum TickOutcome {
    StackDecayed {
        uid: BuffUid,
        pre: i32,
        post: i32,
    },
    Finished {
        uid: BuffUid,
        promoted: Option<BuffUid>,
    },
}

/// Override-group, stacking, lifetime, and modifier-folding store.
pub struct BuffStore<S: BuffSpecView = CoreBuffSpec> {
    /// Active primary-buff stack for reentrant event callbacks.
    pub main_buff_stack: Vec<BuffUid>,
    pub pending_starts: BTreeSet<BuffUid>,
    pub status_disabled: BTreeSet<BuffUid>,
    pub native_event_iteration: bool,
    event_states: RefCell<Vec<Rc<RefCell<OwnerEventState>>>>,
    pub specs: Vec<S>,
    pub insts: Vec<BuffInst>,
    pub channel_overrides: BTreeMap<BuffUid, Vec<(Attr, [Fp; 4])>>,
    pub by_owner: Vec<Vec<BuffUid>>,
    event_by_owner: Vec<Vec<BuffUid>>,
    pub pending_finishes: BTreeMap<BuffUid, &'static str>,
    pub side_any: bool,
    pub fan_scales: bool,
    pub forbid_retreat: bool,
}

impl<S: BuffSpecView> Default for BuffStore<S> {
    fn default() -> Self {
        Self {
            main_buff_stack: Vec::new(),
            pending_starts: BTreeSet::new(),
            status_disabled: BTreeSet::new(),
            native_event_iteration: false,
            event_states: RefCell::new(Vec::new()),
            specs: Vec::new(),
            insts: Vec::new(),
            channel_overrides: BTreeMap::new(),
            by_owner: Vec::new(),
            event_by_owner: Vec::new(),
            pending_finishes: BTreeMap::new(),
            side_any: false,
            fan_scales: false,
            forbid_retreat: false,
        }
    }
}

impl<S: BuffSpecView> BuffStore<S> {
    pub fn holds_side_any(&self, owner: Uid) -> bool {
        self.by_owner.get(owner as usize).is_some_and(|l| {
            l.iter().any(|&b| {
                let i = &self.insts[b as usize];
                !i.finished && i.enabled && self.specs[i.spec as usize].side_any()
            })
        })
    }

    pub fn owner_event_iter(&self, owner: Uid) -> OwnedIteratorGuard {
        let owners = if self.native_event_iteration {
            &self.event_by_owner
        } else {
            &self.by_owner
        };
        let live = owners.get(owner as usize).map(Vec::as_slice).unwrap_or(&[]);
        let state = if self.native_event_iteration {
            let mut states = self.event_states.borrow_mut();
            let count = (owner as usize + 1).max(states.len());
            states.resize_with(count, Default::default);
            Some(states[owner as usize].clone())
        } else {
            None
        };
        OwnedIteratorGuard::new(state, live)
    }

    pub fn owner_event_iter_reversed(&self, owner: Uid) -> OwnedIteratorGuard {
        let guard = self.owner_event_iter(owner);
        if self.native_event_iteration {
            guard.reversed()
        } else {
            guard
        }
    }

    pub fn remove_owner_entry(&mut self, owner: Uid, uid: BuffUid) {
        self.by_owner[owner as usize].retain(|&b| b != uid);
        self.event_by_owner[owner as usize].retain(|&b| b != uid);
    }

    pub fn register(&mut self, spec: S) -> SpecId {
        self.side_any |= spec.side_any();
        self.fan_scales |= spec.has_damage_scale();
        self.forbid_retreat |= spec.forbids_retreat();
        self.specs.push(spec);
        (self.specs.len() - 1) as SpecId
    }

    pub fn ensure_owner(&mut self, owner: Uid) {
        if self.by_owner.len() <= owner as usize {
            self.by_owner.resize(owner as usize + 1, Vec::new());
            self.event_by_owner.resize(owner as usize + 1, Vec::new());
        }
    }

    pub fn spec_of(&self, uid: BuffUid) -> &S {
        &self.specs[self.insts[uid as usize].spec as usize]
    }

    pub fn life_of(&self, uid: BuffUid) -> Option<Fp> {
        self.insts[uid as usize]
            .life_override
            .or_else(|| self.spec_of(uid).life())
    }

    pub fn main_buff(&self) -> Option<BuffUid> {
        self.main_buff_stack.last().copied()
    }

    fn group_members(
        &self,
        owner: Uid,
        key: &str,
        source: Option<Uid>,
        independent: bool,
    ) -> Vec<BuffUid> {
        self.by_owner[owner as usize]
            .iter()
            .copied()
            .filter(|&b| {
                let i = &self.insts[b as usize];
                let s = &self.specs[i.spec as usize];
                !i.finished
                    && i.override_registered
                    && s.override_key() == key
                    && (!independent || i.source == source)
            })
            .collect()
    }

    pub fn add(&mut self, spec_id: SpecId, owner: Uid, source: Option<Uid>) -> AddOutcome {
        self.add_with_start_order(spec_id, owner, source, false)
    }

    pub fn add_with_start_order(
        &mut self,
        spec_id: SpecId,
        owner: Uid,
        source: Option<Uid>,
        start_before_override: bool,
    ) -> AddOutcome {
        self.ensure_owner(owner);
        let spec = self.specs[spec_id as usize].clone();
        let incoming_life = spec.life();
        let default_group = if start_before_override {
            Vec::new()
        } else {
            self.incoming_group(&spec, owner, source)
        };
        if let Some(&first) = default_group.first() {
            if let Some(outcome) = self.merge_incoming(first, incoming_life, incoming_life, false) {
                return outcome;
            }
        }
        let uid = self.insts.len() as BuffUid;
        let priority = spec.effective_priority();
        let mut enabled = true;
        let mut suppressed = Vec::new();
        if !default_group.is_empty() {
            let top = default_group
                .iter()
                .map(|&m| self.insts[m as usize].priority)
                .max()
                .unwrap();
            if priority > top {
                for &m in &default_group {
                    let i = &mut self.insts[m as usize];
                    if i.enabled {
                        i.enabled = false;
                        suppressed.push(m);
                    }
                }
            } else {
                enabled = false;
            }
        }
        let trig = spec.trigger_count();
        self.insts.push(BuffInst {
            existing_time: Fp::ZERO,
            trigger_count: trig,
            triggerable: trig.is_some_and(|n| n > 0),
            uid,
            spec: spec_id,
            owner,
            source,
            stack: 1,
            remaining: incoming_life,
            life_override: None,
            enabled,
            override_registered: !start_before_override,
            finished: false,
            priority,
            on_event_priority: spec.on_event_priority(),
            max_stack: spec.max_stack(),
        });
        self.by_owner[owner as usize].push(uid);
        let list = &mut self.event_by_owner[owner as usize];
        let at = list
            .iter()
            .rposition(|&b| self.insts[b as usize].on_event_priority >= spec.on_event_priority())
            .map_or(0, |p| p + 1);
        list.insert(at, uid);
        AddOutcome::New {
            uid,
            enabled,
            suppressed,
        }
    }

    pub fn merge_started(&mut self, uid: BuffUid) -> Option<AddOutcome> {
        let i = self.insts[uid as usize];
        let first = *self.incoming_group(self.spec_of(uid), i.owner, i.source).first()?;
        self.merge_incoming(first, self.life_of(uid), i.remaining, i.life_override.is_some())
    }

    fn incoming_group(&self, spec: &S, owner: Uid, source: Option<Uid>) -> Vec<BuffUid> {
        if spec.override_key().is_empty() {
            Vec::new()
        } else {
            self.group_members(owner, spec.override_key(), source, spec.independent_source())
        }
    }

    fn merge_incoming(
        &mut self,
        first: BuffUid,
        incoming_life: Option<Fp>,
        incoming_remaining: Option<Fp>,
        rewritten: bool,
    ) -> Option<AddOutcome> {
        let incumbent_life = self.life_of(first);
        let inst = &mut self.insts[first as usize];
        let spec = &self.specs[inst.spec as usize];
        let pre = inst.remaining;
        match spec.override_type() {
            OverrideType::Stack => {
                if inst.max_stack < 0 || inst.stack < inst.max_stack {
                    let pre = inst.stack;
                    inst.stack += 1;
                    inst.remaining = max_life(inst.remaining, incoming_remaining);
                    return Some(AddOutcome::Stacked {
                        uid: first,
                        pre,
                        post: inst.stack,
                    });
                }
                if spec.refresh_when_stack_max() {
                    inst.remaining = max_life(inst.remaining, incoming_remaining);
                }
            }
            OverrideType::Unique => return Some(AddOutcome::Dropped { incumbent: first }),
            OverrideType::Extend => {
                inst.remaining = match (inst.remaining, incoming_life) {
                    (_, None) | (None, _) => None,
                    (Some(a), Some(b)) => Some(if b < Fp::ZERO { b } else { a.max(b) }),
                };
            }
            OverrideType::ExtendTime => {
                if let (Some(a), Some(b)) = (inst.remaining, incoming_life) {
                    if b >= Fp::ZERO {
                        inst.remaining = Some(a + b);
                        if rewritten || inst.life_override.is_some() {
                            inst.life_override = incumbent_life.map(|life| life + b);
                        }
                    }
                }
            }
            OverrideType::Default => return None,
        }
        Some(AddOutcome::Refreshed {
            uid: first,
            pre,
            post: inst.remaining,
        })
    }

    pub fn defer_new_enable(&mut self, uid: BuffUid, suppressed: &[BuffUid]) {
        self.insts[uid as usize].enabled = false;
        self.insts[uid as usize].override_registered = false;
        for &b in suppressed {
            self.insts[b as usize].enabled = true;
        }
    }

    pub fn register_deferred(&mut self, uid: BuffUid) -> (bool, Vec<BuffUid>) {
        let i = self.insts[uid as usize];
        if i.finished {
            return (false, Vec::new());
        }
        let s = &self.specs[i.spec as usize];
        let members = if s.override_key().is_empty() {
            Vec::new()
        } else {
            self.group_members(i.owner, s.override_key(), i.source, s.independent_source())
        };
        let enabled = members.is_empty()
            || i.priority
                > members
                    .iter()
                    .map(|&b| self.insts[b as usize].priority)
                    .max()
                    .unwrap();
        let suppressed = if enabled {
            members
                .into_iter()
                .filter(|&b| self.insts[b as usize].enabled)
                .collect()
        } else {
            Vec::new()
        };
        self.insts[uid as usize].override_registered = true;
        (enabled, suppressed)
    }

    pub fn mark_finished_disabled(&mut self, uid: BuffUid, reason: &'static str) {
        self.insts[uid as usize].enabled = false;
        self.insts[uid as usize].finished = true;
        self.pending_finishes.insert(uid, reason);
    }

    pub fn promotion_after_finish(&self, uid: BuffUid) -> Option<BuffUid> {
        let i = self.insts[uid as usize];
        let s = &self.specs[i.spec as usize];
        if !i.override_registered
            || s.override_key().is_empty()
            || s.override_type() != OverrideType::Default
        {
            return None;
        }
        let members =
            self.group_members(i.owner, s.override_key(), i.source, s.independent_source());
        if members.iter().any(|&b| self.insts[b as usize].enabled) {
            return None;
        }
        members
            .into_iter()
            .max_by_key(|&b| (self.insts[b as usize].priority, std::cmp::Reverse(b)))
    }

    pub fn finish(&mut self, uid: BuffUid) -> Option<BuffUid> {
        let inst = self.insts[uid as usize];
        if inst.finished {
            return None;
        }
        self.insts[uid as usize].finished = true;
        self.insts[uid as usize].enabled = false;
        let owner = inst.owner;
        self.remove_owner_entry(owner, uid);
        let spec = &self.specs[inst.spec as usize];
        if !inst.enabled
            || spec.override_key().is_empty()
            || spec.override_type() != OverrideType::Default
        {
            return None;
        }
        let key = spec.override_key().to_string();
        let independent = spec.independent_source();
        let members = self.group_members(owner, &key, inst.source, independent);
        if members.iter().any(|&m| self.insts[m as usize].enabled) {
            return None;
        }
        let next = members
            .into_iter()
            .max_by_key(|&m| (self.insts[m as usize].priority, std::cmp::Reverse(m)))?;
        self.insts[next as usize].enabled = true;
        Some(next)
    }

    pub fn contains_enabled(&self, owner: Uid, key: &str, source: Option<Uid>) -> bool {
        self.contains_enabled_where(owner, key, |actual| source.is_none_or(|s| actual == Some(s)))
    }

    pub fn contains_enabled_from(&self, owner: Uid, key: &str, source: Option<Uid>) -> bool {
        self.contains_enabled_where(owner, key, |actual| actual == source)
    }

    fn contains_enabled_where(
        &self,
        owner: Uid,
        key: &str,
        matches_source: impl Fn(Option<Uid>) -> bool,
    ) -> bool {
        self.owner_event_iter(owner).iter().any(|b| {
            let i = &self.insts[b as usize];
            !i.finished
                && i.enabled
                && self.specs[i.spec as usize].key() == key
                && matches_source(i.source)
        })
    }

    pub fn tick_owner(&mut self, owner: Uid, dt: Fp, out: &mut Vec<TickOutcome>) {
        self.tick_owner_res(owner, dt, dt, out)
    }

    pub fn tick_owner_res(&mut self, owner: Uid, dt: Fp, res_dt: Fp, out: &mut Vec<TickOutcome>) {
        if owner as usize >= self.by_owner.len() {
            return;
        }
        let list = self.by_owner[owner as usize].clone();
        for uid in list {
            let inst = &mut self.insts[uid as usize];
            if inst.finished {
                continue;
            }
            let accepted_dt = if self.specs[inst.spec as usize].status_resistable() {
                res_dt
            } else {
                dt
            };
            inst.existing_time += accepted_dt;
            let Some(rem) = inst.remaining else {
                continue;
            };
            let rem = rem - accepted_dt;
            if rem > Fp::ZERO {
                inst.remaining = Some(rem);
                continue;
            }
            let spec = &self.specs[inst.spec as usize];
            if spec.override_type() == OverrideType::Stack
                && !spec.clear_all_when_time_up()
                && inst.stack > 1
            {
                let pre = inst.stack;
                inst.stack -= 1;
                inst.remaining = inst.life_override.or_else(|| spec.life());
                out.push(TickOutcome::StackDecayed {
                    uid,
                    pre,
                    post: inst.stack,
                });
            } else {
                inst.remaining = Some(Fp::ZERO);
                let promoted = self.finish(uid);
                out.push(TickOutcome::Finished { uid, promoted });
            }
        }
    }

    pub fn owner_mods(&self, owner: Uid) -> std::vec::IntoIter<(Attr, FormulaItem, Fp)> {
        self.owner_mod_entries(owner)
            .into_iter()
            .map(|(_, a, f, v)| (a, f, v))
            .collect::<Vec<_>>()
            .into_iter()
    }

    pub fn owner_mod_entries(&self, owner: Uid) -> Vec<(BuffUid, Attr, FormulaItem, Fp)> {
        let list: &[BuffUid] = self
            .by_owner
            .get(owner as usize)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let mut out = Vec::new();
        let mut used: Vec<(&str, i32)> = Vec::new();
        for &b in list {
            let inst = &self.insts[b as usize];
            if !inst.enabled {
                continue;
            }
            let spec = &self.specs[inst.spec as usize];
            let mut n = inst.stack.max(1);
            if spec.max_valid_stack() >= 0 {
                let slot = match used.iter().position(|(k, _)| *k == spec.key()) {
                    Some(i) => i,
                    None => {
                        used.push((spec.key(), 0));
                        used.len() - 1
                    }
                };
                n = n.min(spec.max_valid_stack() - used[slot].1).max(0);
                used[slot].1 += n;
                if n == 0 {
                    continue;
                }
            }
            let stack = Fp::from_int(n as i64);
            let overrides = self.channel_overrides.get(&b);
            for &(a, item, v) in spec.mods() {
                if overrides.is_some_and(|v| v.iter().any(|(at, _)| *at == a)) {
                    continue;
                }
                let v = v.mul(stack);
                let v = if item == FormulaItem::FinalScaler {
                    process_final_scaler(v)
                } else {
                    v
                };
                out.push((b, a, item, v));
            }
            for &(a, c) in overrides.into_iter().flatten() {
                out.extend([
                    (b, a, FormulaItem::Addition, c[0]),
                    (b, a, FormulaItem::Multiplier, c[1]),
                    (b, a, FormulaItem::FinalAddition, c[2]),
                    (b, a, FormulaItem::FinalScaler, c[3]),
                ]);
            }
        }
        out
    }

    pub fn owner_abnormal(&self, owner: Uid) -> u32 {
        self.owner_abnormal_with_extra(owner, 0)
    }

    pub fn owner_abnormal_with_extra(&self, owner: Uid, extra: u32) -> u32 {
        let list: &[BuffUid] = self
            .by_owner
            .get(owner as usize)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let on = list
            .iter()
            .filter(|&&b| self.insts[b as usize].enabled)
            .map(|&b| &self.specs[self.insts[b as usize].spec as usize]);
        let (flags, immune) = on.fold((extra, 0), |(f, i), s| {
            (f | s.abnormal(), i | s.abnormal_immune())
        });
        flags & !immune
    }

    pub fn owner_immune(&self, owner: Uid) -> u32 {
        let list: &[BuffUid] = self
            .by_owner
            .get(owner as usize)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        list.iter()
            .filter(|&&b| self.insts[b as usize].enabled)
            .fold(0, |i, &b| {
                i | self.specs[self.insts[b as usize].spec as usize].abnormal_immune()
            })
    }

    pub fn find_spec(&self, owner: Uid, pred: impl Fn(&S) -> bool) -> Option<BuffUid> {
        let list = self.by_owner.get(owner as usize)?;
        list.iter().copied().find(|&b| {
            let i = &self.insts[b as usize];
            i.enabled && pred(&self.specs[i.spec as usize])
        })
    }

    pub fn find_from(&self, owner: Uid, spec: SpecId, source: Option<Uid>) -> Option<BuffUid> {
        let list = self.by_owner.get(owner as usize)?;
        list.iter().copied().find(|&b| {
            let i = &self.insts[b as usize];
            i.spec == spec && i.source == source && !i.finished
        })
    }
}

fn max_life(a: Option<Fp>, b: Option<Fp>) -> Option<Fp> {
    match (a, b) {
        (None, _) | (_, None) => None,
        (Some(x), Some(y)) => Some(x.max(y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atk(key: &str, ot: OverrideType, v: f64, life: Option<i64>) -> CoreBuffSpec {
        let mut s = CoreBuffSpec::simple(
            key,
            SourceKind::Skill,
            life.map(Fp::from_int),
            vec![(Attr::Atk, FormulaItem::Multiplier, Fp::from_data(v))],
        );
        s.override_type = ot;
        s
    }

    #[test]
    fn default_group_keeps_incumbent_on_equal_priority_and_promotes_on_finish() {
        let mut st = BuffStore::default();
        let a = st.register(atk("k", OverrideType::Default, 0.2, Some(5)));
        let b = st.register(atk("k", OverrideType::Default, 0.2, Some(10)));
        let AddOutcome::New {
            uid: u1,
            enabled: true,
            ..
        } = st.add(a, 0, None)
        else {
            panic!()
        };
        let AddOutcome::New {
            uid: u2,
            enabled: false,
            ..
        } = st.add(b, 0, Some(3))
        else {
            panic!()
        };
        assert_eq!(st.owner_mods(0).count(), 1);
        assert!(st.contains_enabled_from(0, "k", None));
        assert!(!st.contains_enabled_from(0, "k", Some(3)));
        assert_eq!(st.finish(u1), Some(u2));
        assert!(st.insts[u2 as usize].enabled);
        assert!(st.contains_enabled(0, "k", None));
        assert!(!st.contains_enabled_from(0, "k", None));
        assert!(st.contains_enabled_from(0, "k", Some(3)));
    }

    #[test]
    fn default_group_higher_priority_takes_over() {
        let mut st = BuffStore::default();
        let a = st.register(atk("k", OverrideType::Default, 0.1, None));
        let b = st.register(atk("k", OverrideType::Default, 0.3, None));
        let AddOutcome::New { uid: u1, .. } = st.add(a, 0, None) else {
            panic!()
        };
        let AddOutcome::New {
            enabled,
            suppressed,
            ..
        } = st.add(b, 0, None)
        else {
            panic!()
        };
        assert!(enabled);
        assert_eq!(suppressed, vec![u1]);
        let v: Vec<_> = st.owner_mods(0).collect();
        assert_eq!(v.len(), 1);
        assert!((v[0].2.to_f64() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn stack_caps_and_refresh_rules() {
        let mut st = BuffStore::default();
        let mut s = atk("st", OverrideType::Stack, 0.1, Some(4));
        s.max_stack = 2;
        let id = st.register(s);
        st.add(id, 0, None);
        let AddOutcome::Stacked {
            pre: 1, post: 2, ..
        } = st.add(id, 0, None)
        else {
            panic!()
        };
        st.insts[0].remaining = Some(Fp::from_int(1));
        let AddOutcome::Refreshed { post, .. } = st.add(id, 0, None) else {
            panic!()
        };
        assert_eq!(post, Some(Fp::from_int(1)));
        let v: Vec<_> = st.owner_mods(0).collect();
        assert!((v[0].2.to_f64() - 0.2).abs() < 1e-6);
        let mut out = Vec::new();
        st.tick_owner(0, Fp::from_int(2), &mut out);
        assert!(matches!(
            out[0],
            TickOutcome::StackDecayed {
                pre: 2,
                post: 1,
                ..
            }
        ));
        assert_eq!(st.insts[0].remaining, Some(Fp::from_int(4)));
        out.clear();
        st.tick_owner(0, Fp::from_int(5), &mut out);
        assert!(matches!(out[0], TickOutcome::Finished { .. }));
        assert_eq!(st.owner_mods(0).count(), 0);
    }

    #[test]
    fn unique_extend_and_extend_time() {
        let mut st = BuffStore::default();
        let u = st.register(atk("u", OverrideType::Unique, 0.1, Some(3)));
        st.add(u, 0, None);
        assert!(matches!(st.add(u, 0, None), AddOutcome::Dropped { .. }));
        let e = st.register(atk("e", OverrideType::Extend, 0.1, Some(3)));
        let AddOutcome::New { uid, .. } = st.add(e, 0, None) else {
            panic!()
        };
        st.insts[uid as usize].remaining = Some(Fp::from_int(1));
        let AddOutcome::Refreshed { post, .. } = st.add(e, 0, None) else {
            panic!()
        };
        assert_eq!(post, Some(Fp::from_int(3)));
        let t = st.register(atk("t", OverrideType::ExtendTime, 0.1, Some(3)));
        st.add(t, 0, None);
        let AddOutcome::Refreshed { post, .. } = st.add(t, 0, None) else {
            panic!()
        };
        assert_eq!(post, Some(Fp::from_int(6)));
    }
}
