//! Core entity identifiers, timers, combat/movement components, and generic ECS world.
//!
//! Entities are dense sequential integer ids (`Uid`) indexing parallel component
//! vectors. Ids are never reused within a battle, so id order equals allocation
//! order.

use crate::attributes::{Attr, AttrSet};
use crate::data::{Cell, DamageType};
use crate::event::{Side, UnitRef};
use crate::fp::{Fp, EPSILON};

pub type Uid = u32;

/// Countdown timer that becomes ready at zero and re-arms to `period` via [`Self::next`].
#[derive(Clone, Copy, Debug, Default)]
pub struct PeriodicTimer {
    pub period: Fp,
    pub remaining: Fp,
}

impl PeriodicTimer {
    /// True when `remaining` is within fixed-point [`EPSILON`] of zero.
    pub fn is_ready(&self) -> bool {
        self.remaining.approx_eq(Fp::ZERO)
    }

    /// Reset `remaining` to `period` (if `wait_first`) or zero, keeping `period`.
    pub fn reset(&mut self, wait_first: bool) {
        self.remaining = if wait_first { self.period } else { Fp::ZERO };
    }

    /// Set a new non-negative `period` and reset `remaining`.
    pub fn reset_period(&mut self, period: Fp, wait_first: bool) {
        self.period = period.max(Fp::ZERO);
        self.reset(wait_first);
    }

    /// Change `period` while preserving elapsed time (`self.period - self.remaining`).
    pub fn reset_keep_past(&mut self, period: Fp) {
        self.remaining = (period - (self.period - self.remaining)).max(Fp::ZERO);
        self.period = period;
    }

    /// Subtract `delta`, optionally checking readiness with [`EPSILON`] tolerance.
    pub fn update_with_epsilon(&mut self, delta: Fp, ignore_small_eps: bool) -> bool {
        self.remaining -= delta;
        let done = if ignore_small_eps {
            self.remaining.approx_le(Fp::ZERO)
        } else {
            self.remaining <= Fp::ZERO
        };
        if done {
            self.remaining = Fp::ZERO;
        }
        done
    }

    pub fn new_ready(period: Fp) -> Self {
        Self {
            period: period.max(Fp::ZERO),
            remaining: Fp::ZERO,
        }
    }

    #[inline]
    pub fn update(&mut self, dt: Fp) -> bool {
        self.remaining -= dt;
        if self.remaining <= Fp::ZERO {
            self.remaining = Fp::ZERO;
            true
        } else {
            false
        }
    }

    #[inline]
    pub fn next(&mut self) {
        self.remaining = self.period;
    }
}

/// High-precision periodic timer for natural SP recovery.
///
/// Tracks time remaining in seconds rather than fractional SP accumulation,
/// preserving elapsed seconds across recovery-rate changes.
#[derive(Clone, Copy, Debug)]
pub struct SpRecoveryTimer {
    pub rate: Fp,
    pub period: Fp,
    pub remaining: Fp,
}

impl SpRecoveryTimer {
    pub fn valid(&self) -> bool {
        self.period > EPSILON
    }

    pub fn new(rate: Fp) -> Self {
        if rate > EPSILON {
            let period = Fp::ONE.div(rate);
            Self {
                rate,
                period,
                remaining: period,
            }
        } else {
            Self {
                rate,
                period: -Fp::ONE,
                remaining: -Fp::ONE,
            }
        }
    }

    pub fn reset_keep_past(&mut self, rate: Fp) {
        let period = Fp::ONE.div(rate);
        self.remaining = (period - (self.period - self.remaining)).max(Fp::ZERO);
        self.period = period;
        self.rate = rate;
    }

    /// Advance by `dt` and return how many whole periods fired, retaining overshoot.
    pub fn update_multiple(&mut self, dt: Fp) -> i32 {
        self.remaining -= dt;
        if self.remaining >= EPSILON {
            return 0;
        }
        let floor = (-self.remaining).div(self.period).floor_int() as i32;
        let count = floor.max(0).wrapping_add(1);
        if count > 0 {
            self.remaining += self.period.mul(Fp::from_int(i64::from(count)));
        }
        count
    }
}

/// Cached final values of core combat attributes synced from [`AttrSet`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub max_hp: Fp,
    pub atk: Fp,
    pub def: Fp,
    pub res: Fp,
}

impl Stats {
    pub fn from_attrs(a: &AttrSet) -> Self {
        Stats {
            max_hp: a.get(Attr::MaxHp),
            atk: a.get(Attr::Atk),
            def: a.get(Attr::Def),
            res: a.get(Attr::MagicResistance),
        }
    }
}

/// Runtime skill charge and active-buff state for a deployed unit.
#[derive(Clone, Copy, Debug)]
pub struct SkillState {
    pub def: u16,
    pub sp: Fp,
    pub charges: u32,
    pub active: Option<u32>,
}

/// Basic attack cadence and defense-penetration state.
#[derive(Clone, Copy, Debug)]
pub struct Attack {
    pub timer: PeriodicTimer,
    pub damage_type: DamageType,
    pub penetrate_ratio: Fp,
    pub penetrate_fixed: Fp,
}

/// Route traversal cursor attached to a moving entity.
#[derive(Clone, Copy, Debug)]
pub struct Mover {
    pub plan: u16,
    pub step: u16,
    pub wait_until: Option<Fp>,
    pub speed_per_tick: Fp,
    pub fragment_start: Fp,
    pub wave_start: Fp,
}

/// Ground blocking capacity and current usage.
#[derive(Clone, Copy, Debug)]
pub struct Blocker {
    pub capacity: i64,
    pub used: i64,
}

/// Rounded grid cell of a fixed-point world coordinate (round half up).
#[inline]
pub fn cell_of(pos: (Fp, Fp)) -> Cell {
    let half = Fp::from_raw(1 << 31);
    Cell {
        col: (pos.0 + half).floor_int() as i32,
        row: (pos.1 + half).floor_int() as i32,
    }
}

/// Minimal game-agnostic ECS storage for standalone core simulations.
#[derive(Default)]
pub struct CoreWorld {
    pub registered_units: Vec<Uid>,
    pub ally_units: Vec<Uid>,
    pub enemy_units: Vec<Uid>,
    pub neutral_units: Vec<Uid>,
    pub side: Vec<Side>,
    pub class: Vec<u16>,
    pub alive: Vec<bool>,
    pub pos: Vec<(Fp, Fp)>,
    pub hp: Vec<Fp>,
    pub attrs: Vec<AttrSet>,
    pub stats: Vec<Stats>,
    pub abnormal: Vec<u32>,
}

impl CoreWorld {
    pub fn len(&self) -> usize {
        self.side.len()
    }

    pub fn is_empty(&self) -> bool {
        self.side.is_empty()
    }

    pub fn spawn(&mut self, side: Side, class: u16, pos: (Fp, Fp), attrs: AttrSet) -> Uid {
        let uid = self.side.len() as Uid;
        let stats = Stats::from_attrs(&attrs);
        self.side.push(side);
        self.class.push(class);
        self.alive.push(true);
        self.pos.push(pos);
        self.hp.push(stats.max_hp);
        self.attrs.push(attrs);
        self.stats.push(stats);
        self.abnormal.push(0);
        self.registered_units.push(uid);
        match side {
            Side::Ally => self.ally_units.push(uid),
            Side::Enemy => self.enemy_units.push(uid),
            Side::Neutral => self.neutral_units.push(uid),
        }
        uid
    }

    pub fn register_unit(&mut self, uid: Uid) {
        if self.registered_units.contains(&uid) {
            return;
        }
        self.registered_units.push(uid);
        match self.side[uid as usize] {
            Side::Ally => self.ally_units.push(uid),
            Side::Enemy => self.enemy_units.push(uid),
            Side::Neutral => self.neutral_units.push(uid),
        }
    }

    pub fn unregister_unit(&mut self, uid: Uid) {
        if let Some(index) = self.registered_units.iter().position(|&u| u == uid) {
            self.registered_units.swap_remove(index);
        }
        let bucket = match self.side.get(uid as usize) {
            Some(Side::Ally) => &mut self.ally_units,
            Some(Side::Enemy) => &mut self.enemy_units,
            Some(Side::Neutral) => &mut self.neutral_units,
            None => return,
        };
        if let Some(index) = bucket.iter().position(|&u| u == uid) {
            bucket.swap_remove(index);
        }
    }

    pub fn switch_side(&mut self, uid: Uid, next: Side) -> Result<(), String> {
        let u = uid as usize;
        let previous = *self.side.get(u).ok_or("switch_side invalid UID")?;
        if previous == next {
            return Ok(());
        }
        if self.registered_units.contains(&uid) {
            let old = match previous {
                Side::Ally => &mut self.ally_units,
                Side::Enemy => &mut self.enemy_units,
                Side::Neutral => &mut self.neutral_units,
            };
            let index = old
                .iter()
                .position(|&x| x == uid)
                .ok_or("switch_side registered UID missing from previous side bucket")?;
            old.swap_remove(index);
            let new = match next {
                Side::Ally => &mut self.ally_units,
                Side::Enemy => &mut self.enemy_units,
                Side::Neutral => &mut self.neutral_units,
            };
            new.push(uid);
        }
        self.side[u] = next;
        Ok(())
    }

    pub fn side_units(&self, side: Side) -> &[Uid] {
        match side {
            Side::Ally => &self.ally_units,
            Side::Enemy => &self.enemy_units,
            Side::Neutral => &self.neutral_units,
        }
    }

    #[inline]
    pub fn uref(&self, uid: Uid) -> UnitRef {
        UnitRef {
            uid,
            class: self.class[uid as usize],
            side: self.side[uid as usize],
        }
    }

    #[inline]
    pub fn cell_of(pos: (Fp, Fp)) -> Cell {
        cell_of(pos)
    }
}
