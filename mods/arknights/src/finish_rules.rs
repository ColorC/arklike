//! Data finish conditions (fan-content capability "finishRules").
//!
//! Snapshot `finishRules: [rule]`, each a level counter in the device-rule
//! shape (`on` / filters / `delta` / `target`) or a battle-time finish:
//!
//!   on (alias event) event kind name (`death`, `damage_settle`, `ep_burst`,
//!                     `escape`,...) that moves the counter by `delta`
//!                     (default 1);
//!   src / dst the event's units by key (an enemy key of the level
//!                     or an operator charId); srcSide / dstSide by side
//!                     (`ally`, `enemy`, `neutral`). For `death` src is the
//!                     unit that finished and dst the killer; for
//!                     `damage_settle` src is the attacker; for `ep_burst`
//!                     dst is the bursting unit;
//!   element `ep_burst` only: the element name (`neural`,...);
//!   killed `death` only: count only death codes (not reaching the
//!                     exit, retreat or removal);
//!   dstAlive count at the end of the frame, only if dst is still
//!                     alive (one count per dst per frame);
//!   once each src unit counts once (a revived unit that falls
//!                     again does not count again);
//!   target (alias count, default 1) the counter reaching it ends the
//!                     battle with `result` (`win` / `lose`); without
//!                     `result` the rule is a level counter only (it never
//!                     ends the battle; unit rules `when: count` read it);
//!   seconds with `on`: battle time reached before the target ends
//!                     the battle with `timeout` (default: the opposite of
//!                     `result`); without `on`: the battle ends with `result`
//!                     at that time.
//!
//! Rules are checked in input order in the late update after the life point
//! check, before the ordinary all-cleared win, so running out of life still
//! loses first. `state.finishRules` and `summary.finishRules` carry
//! `[{count, target, seconds}]` per rule; `summary.finishRule` names the
//! rule that ended the battle (its index). Vanilla input has no rules:
//! nothing changes.
//!
//! Native counterparts: the FinishGame node (`_gameResult` WIN / LOSE) of
//! authored passive-attachment graphs
//! (enemy_passive_attachment_appearance_hosts.rs), bound to enemy prefabs;
//! hold levels (the win after the last wave, whose lingering enemies are
//! `notCountInTotal` / not managed by the scheduler); the timed finishes of
//! game modes (Duel / Deify remaining time, the casting finish time). Here
//! the same finish is reached from data.
use crate::battle::{Battle, Outcome};
use crate::event::{Kind, Sink, Side, UnitRef};
use crate::fp::Fp;
use crate::world::Uid;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn one() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FinishResult {
    Win,
    Lose,
}

impl FinishResult {
    fn outcome(self) -> Outcome {
        match self {
            FinishResult::Win => Outcome::Win,
            FinishResult::Lose => Outcome::Lose,
        }
    }
    fn opposite(self) -> Self {
        match self {
            FinishResult::Win => FinishResult::Lose,
            FinishResult::Lose => FinishResult::Win,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinishRule {
    #[serde(default, alias = "on", skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub killed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dst_alive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    #[serde(default = "one")]
    pub delta: u32,
    #[serde(default = "one", alias = "target")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<FinishResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<FinishResult>,
}

#[derive(Clone, Debug, Default)]
pub struct FinishRules {
    pub(crate) any: bool,
    rules: Vec<FinishRule>,
    counts: Vec<u32>,
    /// `once` rules: units already counted.
    seen: Vec<BTreeSet<Uid>>,
    /// `dstAlive` rules: (rule, dst) waiting for the end of the frame.
    pending: Vec<(usize, Uid)>,
    /// Element index of the `ep_burst` being emitted (systems/element.rs).
    pub(crate) burst_element: Option<usize>,
    /// The rule that ended the battle.
    pub hit: Option<usize>,
}

fn side_is(name: &Option<String>, side: Side) -> bool {
    match name.as_deref() {
        None => true,
        Some("ally") => side == Side::Ally,
        Some("enemy") => side == Side::Enemy,
        Some("neutral") => side == Side::Neutral,
        Some(_) => false,
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn init_finish_rules(&mut self, snap: &crate::snapshot::Snapshot) {
        if snap.finish_rules.is_empty() {
            return;
        }
        for (i, r) in snap.finish_rules.iter().enumerate() {
            if r.event.is_none() && r.seconds.is_none() {
                self.refuse(crate::backend::Mech::Component, format!("finish rule #{i}: needs on or seconds"));
            }
            for side in [&r.src_side, &r.dst_side].into_iter().flatten() {
                if !matches!(side.as_str(), "ally" | "enemy" | "neutral") {
                    self.refuse(crate::backend::Mech::Component, format!("finish rule #{i}: side {side}"));
                }
            }
            if let Some(e) = &r.element {
                if !crate::systems::element::ELEMENT_NAMES.contains(&e.as_str()) {
                    self.refuse(crate::backend::Mech::Component, format!("finish rule #{i}: element {e}"));
                }
            }
        }
        self.finish_rules.rules = snap.finish_rules.clone();
        self.finish_rules.counts = vec![0; snap.finish_rules.len()];
        self.finish_rules.seen = vec![BTreeSet::new(); snap.finish_rules.len()];
        self.finish_rules.any = true;
    }

    /// Enemy key or operator charId of a unit.
    fn finish_unit_key(&self, uid: Uid) -> Option<&str> {
        let u = uid as usize;
        if let Some(e) = self.world.enemy.get(u).and_then(Option::as_ref) {
            return self.level.enemies.get(e.template as usize).map(|t| t.key.as_str());
        }
        let op = self.world.op.get(u).and_then(Option::as_ref)?;
        self.ops.get(op.template as usize).map(|t| t.char_id.as_str())
    }

    fn finish_unit_matches(&self, key: &Option<String>, side: &Option<String>, r: Option<UnitRef>) -> bool {
        if key.is_none() && side.is_none() {
            return true;
        }
        let Some(r) = r else { return false };
        side_is(side, r.side) && key.as_deref().is_none_or(|k| self.finish_unit_key(r.uid) == Some(k))
    }

    fn finish_add(&mut self, i: usize) {
        let r = &self.finish_rules.rules[i];
        self.finish_rules.counts[i] = self.finish_rules.counts[i].saturating_add(r.delta).min(r.count);
    }

    /// `Battle::emit` observer: count matching events.
    #[inline]
    pub(crate) fn finish_rule_event(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>) {
        if !self.finish_rules.any || self.outcome.is_some() {
            return;
        }
        let name = kind.name();
        for i in 0..self.finish_rules.rules.len() {
            let r = &self.finish_rules.rules[i];
            if r.event.as_deref() != Some(name) || self.finish_rules.counts[i] >= r.count {
                continue;
            }
            if !self.finish_unit_matches(&r.src, &r.src_side, src) || !self.finish_unit_matches(&r.dst, &r.dst_side, dst) {
                continue;
            }
            if let Some(e) = &r.element {
                if self.finish_rules.burst_element.map(|x| crate::systems::element::ELEMENT_NAMES[x]) != Some(e.as_str()) {
                    continue;
                }
            }
            if r.killed && src.is_none_or(|s| !crate::world::finish::is_death(self.world.finish_reason[s.uid as usize])) {
                continue;
            }
            if r.once {
                let Some(s) = src else { continue };
                if !self.finish_rules.seen[i].insert(s.uid) {
                    continue;
                }
            }
            if r.dst_alive {
                if let Some(d) = dst {
                    if !self.finish_rules.pending.contains(&(i, d.uid)) {
                        self.finish_rules.pending.push((i, d.uid));
                    }
                }
                continue;
            }
            self.finish_add(i);
        }
    }

    /// Late update: settle the frame's `dstAlive` counts, then the first
    /// rule that is met (in order) ends the battle.
    pub(crate) fn finish_rule_outcome(&mut self) -> Option<Outcome> {
        if !self.finish_rules.any {
            return None;
        }
        for (i, d) in std::mem::take(&mut self.finish_rules.pending) {
            if self.world.alive[d as usize] {
                self.finish_add(i);
            }
        }
        let t = self.play_time;
        let found = self.finish_rules.rules.iter().enumerate().find_map(|(i, r)| {
            let late = r.seconds.is_some_and(|s| t >= Fp::from_data(s));
            match &r.event {
                Some(_) if self.finish_rules.counts[i] >= r.count => r.result.map(|x| (i, x)),
                Some(_) if late => r.timeout.or(r.result.map(FinishResult::opposite)).map(|x| (i, x)),
                None if late => r.result.map(|x| (i, x)),
                _ => None,
            }
        });
        let (i, res) = found?;
        self.finish_rules.hit = Some(i);
        Some(res.outcome())
    }

    /// `summary.finishRule`: index of the rule that ended the battle.
    pub fn finish_rule_hit(&self) -> Option<usize> {
        self.finish_rules.hit
    }

    /// Progress per rule (count so far) for `state`.
    pub fn finish_rule_counts(&self) -> Vec<u32> {
        self.finish_rules.counts.clone()
    }

    /// `state.finishRules` / `summary.finishRules`: per rule
    /// `{count, target, seconds}` (`count` null for a time-only rule).
    pub fn finish_rule_rows(&self) -> Value {
        json!(self.finish_rules.rules.iter().zip(&self.finish_rules.counts).map(|(r, &c)| json!({
            "count": r.event.as_ref().map(|_| c), "target": r.event.as_ref().map(|_| r.count), "seconds": r.seconds
        })).collect::<Vec<_>>())
    }
}
