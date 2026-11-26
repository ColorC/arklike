//! Settlement statistics (accumulators only), on request: the snapshot's
//! `battleStats: true`. Off (the default), no hook accumulates and summary
//! carries neither `operators.stats` nor `flawless`.
//!
//! Every counter is observed after the engine has already decided the
//! outcome of the action it describes; nothing here is read back by any
//! battle rule, so events, RNG and settlement stay byte-identical. The
//! numbers appear in `summary.operators.stats` and the battle-wide
//! `summary.flawless`.
//!
//! Hooks (one line each at the existing choke points):
//! - `damage.rs` `apply_damage` after `damage_settle`: HP actually lost.
//! - `combat.rs` heal and `trap_runtime.rs` HP recovery after `heal`.
//! - `finish_unit_code_inner` after `death`: kills and deaths (death codes).
//! - `Battle::emit` for `skill_start` (every skill family emits it once).
//! - `Battle::tick` end of frame: block and device-adjacency frames.
use crate::battle::Battle;
use crate::event::{Kind, Sink, UnitRef};
use crate::fp::Fp;
use crate::world::Uid;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct UnitStats {
    pub kills: u32,
    pub damage_dealt: Fp,
    pub damage_taken: Fp,
    pub healing_done: Fp,
    pub hits_taken: u32,
    pub block_frames: u32,
    pub skill_casts: u32,
    pub deaths: u32,
    /// Frames spent on a tile 4-adjacent to a predefined device (any cell
    /// of an input device's footprint), keyed by the device's template id
    /// (several instances of one id count once).
    pub device_adjacent_frames: BTreeMap<String, u32>,
    /// Kills of ELITE / BOSS enemies (`levelType` 1 / 2), also in `kills`.
    pub elite_kills: u32,
    /// The SP cost of each skill start (the def's `spCost`).
    pub sp_spent: Fp,
    /// DP gained through the unit (cost changes attributed to it).
    pub cost_generated: i64,
    /// Buffs it added to opposite-side units (`buff_add`, source = it).
    pub debuffs_applied: u32,
    /// Force moves it started (pushes, pulls, drags).
    pub displacements: u32,
    /// Units deployed as its tokens (`token_host` = it).
    pub summons: u32,
    /// Ammunition its attacks and skills spent.
    pub ammo_used: u32,
    /// Element bursts its damage set off (`ep_burst`, source = it).
    pub element_bursts: u32,
    /// Frames alive on the field below half its max HP.
    pub low_hp_frames: u32,
    /// Frames its card spent RESPAWNING after this unit left.
    pub redeploy_frames: u32,
    /// Ally operators that died inside its attack range.
    pub ally_downs_in_range: u32,
    /// Frames its manual skill sat ready (SP full, not active).
    pub sp_full_idle_frames: u32,
}

#[derive(Clone, Debug, Default)]
pub struct BattleStats {
    /// Requested by the snapshot (`battleStats`).
    pub(crate) on: bool,
    units: Vec<UnitStats>,
    /// Per-frame scratch: (tile, uid) of the live predefined devices.
    devices: Vec<(crate::data::Cell, Uid)>,
    /// Last unit each deck card put on the field (redeploy frames).
    card_last: Vec<Option<Uid>>,
}

impl BattleStats {
    fn at(&mut self, uid: Uid) -> &mut UnitStats {
        let u = uid as usize;
        if self.units.len() <= u {
            self.units.resize_with(u + 1, UnitStats::default);
        }
        &mut self.units[u]
    }

    pub fn get(&self, uid: Uid) -> Option<&UnitStats> {
        self.units.get(uid as usize)
    }
}

impl UnitStats {
    pub fn to_json(&self) -> Value {
        json!({"kills":self.kills,"damage_dealt":self.damage_dealt.to_f64(),"damage_taken":self.damage_taken.to_f64(),
            "healing_done":self.healing_done.to_f64(),"hits_taken":self.hits_taken,"block_frames":self.block_frames,
            "skill_casts":self.skill_casts,"deaths":self.deaths,"device_adjacent_frames":self.device_adjacent_frames,
            "elite_kills":self.elite_kills,"sp_spent":self.sp_spent.to_f64(),"cost_generated":self.cost_generated,
            "debuffs_applied":self.debuffs_applied,"displacements":self.displacements,"summons":self.summons,
            "ammo_used":self.ammo_used,"element_bursts":self.element_bursts,"low_hp_frames":self.low_hp_frames,
            "redeploy_frames":self.redeploy_frames,"ally_downs_in_range":self.ally_downs_in_range,
            "sp_full_idle_frames":self.sp_full_idle_frames})
    }
}

impl<S: Sink> Battle<S> {
    fn stats_is_op(&self, u: Uid) -> bool {
        self.world.op.get(u as usize).is_some_and(Option::is_some)
    }

    /// `Battle::emit` observer; only kinds whose count needs no payload.
    #[inline]
    pub(crate) fn stats_event(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>) {
        if !self.battle_stats.on {
            return;
        }
        let Some(s) = src.map(|s| s.uid).filter(|&s| (s as usize) < self.world.side.len()) else { return };
        match kind {
            Kind::SkillStart if self.stats_is_op(s) => {
                let cost = self.world.op[s as usize].as_ref().and_then(|o| o.skill).and_then(|k| self.ops[k.def as usize].skill.as_ref().map(|d| d.sp_cost));
                let st = self.battle_stats.at(s);
                st.skill_casts += 1;
                st.sp_spent += cost.unwrap_or(Fp::ZERO);
            }
            Kind::BuffAdd if self.stats_is_op(s) => {
                if dst.is_some_and(|d| d.uid != s && (d.uid as usize) < self.world.side.len() && self.world.side[d.uid as usize] != self.world.side[s as usize]) {
                    self.battle_stats.at(s).debuffs_applied += 1;
                }
            }
            Kind::EpBurst if self.stats_is_op(s) => self.battle_stats.at(s).element_bursts += 1,
            Kind::Deploy => {
                if let Some(h) = self.world.unit_meta[s as usize].token_host.filter(|&h| h != s) {
                    self.battle_stats.at(h).summons += 1;
                }
                if let Some(t) = self.world.op[s as usize].as_ref().map(|o| o.template as usize).filter(|&t| t < self.cards.len()) {
                    let last = &mut self.battle_stats.card_last;
                    if last.len() < self.cards.len() {
                        last.resize(self.cards.len(), None);
                    }
                    last[t] = Some(s);
                }
            }
            _ => {}
        }
    }

    /// DP gained through operator `who` (`emit_cost_change`, post > pre).
    pub(crate) fn stats_cost(&mut self, who: Uid, gained: i64) {
        if self.battle_stats.on && gained > 0 && self.stats_is_op(who) {
            self.battle_stats.at(who).cost_generated += gained;
        }
    }

    /// A force move `source` started on `target`.
    pub(crate) fn stats_displaced(&mut self, source: Uid, target: Uid) {
        if self.battle_stats.on && source != target {
            self.battle_stats.at(source).displacements += 1;
        }
    }

    /// Ammunition `owner` spent.
    pub(crate) fn stats_ammo(&mut self, owner: Uid, n: u32) {
        if self.battle_stats.on {
            self.battle_stats.at(owner).ammo_used += n;
        }
    }

    /// One settled damage packet: `lost` is the HP actually removed.
    pub(crate) fn stats_damage(&mut self, src: Option<Uid>, dst: Uid, lost: Fp) {
        if !self.battle_stats.on {
            return;
        }
        let lost = lost.max(Fp::ZERO);
        if let Some(s) = src {
            self.battle_stats.at(s).damage_dealt += lost;
        }
        let d = self.battle_stats.at(dst);
        d.damage_taken += lost;
        if src.is_some_and(|s| self.world.side[s as usize] != self.world.side[dst as usize]) {
            self.battle_stats.at(dst).hits_taken += 1;
        }
    }

    /// One applied heal: `gained` is the HP actually restored.
    pub(crate) fn stats_heal(&mut self, src: Option<Uid>, gained: Fp) {
        if let Some(s) = src.filter(|_| self.battle_stats.on && gained > Fp::ZERO) {
            self.battle_stats.at(s).healing_done += gained;
        }
    }

    /// A unit finished with `code`; only death codes count.
    pub(crate) fn stats_finish(&mut self, uid: Uid, by: Option<Uid>, code: u8) {
        if !self.battle_stats.on || !crate::world::finish::is_death(code) {
            return;
        }
        self.battle_stats.at(uid).deaths += 1;
        if let Some(k) = by.filter(|&k| self.world.side[k as usize] != self.world.side[uid as usize]) {
            self.battle_stats.at(k).kills += 1;
            let elite = self.world.enemy[uid as usize]
                .and_then(|e| self.level.enemies.get(e.template as usize))
                .is_some_and(|e| matches!(e.level_type, 1 | 2));
            if elite {
                self.battle_stats.at(k).elite_kills += 1;
            }
        }
        // An ally operator down: every other live operator whose own attack
        // range holds its cell saw it.
        if self.world.side[uid as usize] == crate::event::Side::Ally && self.stats_is_op(uid) && !self.world.unit_meta[uid as usize].predefined {
            for i in 0..self.live_ops.len() {
                let u = self.live_ops[i];
                if u != uid && self.world.alive[u as usize] && !self.world.unit_meta[u as usize].predefined && self.op_ordinary_range_contains(u, uid) {
                    self.battle_stats.at(u).ally_downs_in_range += 1;
                }
            }
        }
    }

    /// End of frame: blocking and standing beside a predefined device.
    /// Walks the live ally list only; the device buffer is reused.
    pub(crate) fn stats_frame(&mut self) {
        let mut devices = std::mem::take(&mut self.battle_stats.devices);
        devices.clear();
        for &u in &self.live_ops {
            let meta = &self.world.unit_meta[u as usize];
            if meta.predefined && meta.is_trap() && self.world.alive[u as usize] {
                if let Some(cells) = self.device_footprint(u) {
                    devices.extend(cells.iter().map(|&c| (c, u)));
                } else if let Some(op) = self.world.op[u as usize].as_ref() {
                    devices.push((op.tile, u));
                }
            }
        }
        for i in 0..self.live_ops.len() {
            let u = self.live_ops[i];
            let ui = u as usize;
            if !self.world.alive[ui] || self.world.unit_meta[ui].predefined {
                continue;
            }
            let Some(tile) = self.world.op[ui].as_ref().map(|op| op.tile) else { continue };
            if self.world.blocker[ui].is_some_and(|b| b.used > 0) {
                self.battle_stats.at(u).block_frames += 1;
            }
            if self.world.hp[ui] < self.world.stats[ui].max_hp.mul(Fp::from_data(0.5)) {
                self.battle_stats.at(u).low_hp_frames += 1;
            }
            let idle = self.world.op[ui].as_ref().and_then(|o| o.skill).is_some_and(|k| {
                k.active.is_none()
                    && self.ops[k.def as usize].skill.as_ref().is_some_and(|d| {
                        d.skill_type == crate::skill::SkillType::Manual && d.sp_cost > Fp::ZERO && k.sp >= d.sp_cost
                    })
            });
            if idle {
                self.battle_stats.at(u).sp_full_idle_frames += 1;
            }
            if devices.is_empty() {
                continue;
            }
            let mut near: Vec<String> = Vec::new();
            for &(c, d) in &devices {
                let id = &self.world.unit_meta[d as usize].id;
                if (c.row - tile.row).abs() + (c.col - tile.col).abs() == 1 && !near.contains(id) {
                    near.push(id.clone());
                }
            }
            for id in near {
                *self.battle_stats.at(u).device_adjacent_frames.entry(id).or_default() += 1;
            }
        }
        self.battle_stats.devices = devices;
        // Cards RESPAWNING (native state 3) after their unit left.
        for t in 0..self.battle_stats.card_last.len().min(self.cards.len()) {
            let card = &self.cards[t];
            if card.on_field.is_none() && card.native.is_some_and(|n| n.state == 3) {
                if let Some(u) = self.battle_stats.card_last[t] {
                    self.battle_stats.at(u).redeploy_frames += 1;
                }
            }
        }
    }

    /// No leak and no deployed (non-predefined) ally unit died.
    pub fn stats_flawless(&self) -> bool {
        self.escaped == 0
            && !self.world.op.iter().enumerate().any(|(u, op)| {
                op.is_some()
                    && !self.world.unit_meta[u].predefined
                    && self.world.side[u] == crate::event::Side::Ally
                    && self.battle_stats.get(u as Uid).is_some_and(|s| s.deaths > 0)
            })
    }

    /// Shield left on `u` at settlement: the dynamic pools of its live
    /// BlockDamage buffs (`shield_all`, `rogue_3_bornShield[via_MaxHp]`;
    /// enemy_casting_sui Plan::Shield with the `dynamic` slot), summed. A
    /// pool on a buff still waiting behind an override counts too.
    pub fn stats_shield_left(&self, u: Uid) -> Fp {
        let Some(ids) = self.buffs.by_owner.get(u as usize) else { return Fp::ZERO };
        let mut left = Fp::ZERO;
        for &b in ids {
            let i = &self.buffs.insts[b as usize];
            if i.finished {
                continue;
            }
            let Some(g) = self.buffs.spec_of(b).graph.as_ref() else { continue };
            let slot = g.events.iter().flat_map(|(_, ops)| ops.iter()).find_map(|op| match op {
                crate::nodes::Op::CastingSui(p) => match &**p {
                    crate::enemy_casting_sui::Plan::Shield { slot: Some(s), .. } => Some(*s),
                    _ => None,
                },
                _ => None,
            });
            if let Some(v) = slot.and_then(|s| self.bb_get(b, crate::nodes::BbRef::Rt(s))) {
                left += Fp::from_f32(v).max(Fp::ZERO);
            }
        }
        left
    }
}
