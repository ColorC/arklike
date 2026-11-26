//! Additional skill slots (fan-content capability "extraSkills").
//!
//! A squad member may carry further skills from the ordinary skill table
//! (snapshot `extraSkills: [{charId, skillId, level, uses, spCostScale}]`;
//! the entries of one charId are its slots 1, 2,... in order). Each slot
//! sits beside the main skill with its own SP, use count and activation;
//! the main skill's SP, duration and active state are never touched.
//! Activation and stop are player operations only (`extraSkillScript`
//! rows / session `skill` + `skill_stop` with `slot`).
//!
//! What a slot runs is the selected level compiled by the ordinary skill
//! compiler (`skill::compile_level`, the operator's own prefab binding).
//! Hosted shape: the prefab's owner buffs -- `BuffDuringSkill` and
//! `ActiveBuffAbility` buffs, added at the start and removed exactly at the
//! end (the main skill's list, systems/skills.rs `register_skill_specs`),
//! the attack modifier of the level's attack blackboard, `BuffAfterAffecting`
//! buffs at the end, and the skill-mode switch when the operator template
//! already hosts that mode (`comp_switch_mode`, the UnitMode path the main
//! skill uses). Every other prefab behaviour stays the main skill host's;
//! such a slot is reported unhosted with the field name and cannot start.
//! Data fields beside the skill (fan_content values): `duration` overrides
//! the level's duration; `cooldown` (s) blocks a new start after the slot
//! ends, per card; `maxHpRefill` raises HP by the whole max-HP gain of the
//! slot's buffs at the start (otherwise the native max-HP change keeps the
//! HP ratio); without `skillId` the slot is bare: only its `buffs` rows,
//! no SP, ended by `duration` or a stop.
//! No vanilla battle carries a slot, so no vanilla event or rule changes.
use crate::battle::Battle;
use crate::buff::{BuffSpec, BuffUid, Effect, SourceKind, SpecId};
use crate::event::{Kind, Payload, Sink, UnitRef};
use crate::fp::Fp;
use crate::world::Uid;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn one() -> usize {
    1
}

/// Snapshot `extraSkills`: one slot of the squad member `char_id`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraSkill {
    pub char_id: String,
    /// Empty: a bare slot (only `buffs`).
    #[serde(default)]
    pub skill_id: String,
    #[serde(default = "one")]
    pub level: usize,
    /// Uses per battle for this card (across deployments); None: unlimited.
    #[serde(default)]
    pub uses: Option<u32>,
    /// Multiplier on the level's spCost (None: 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sp_cost_scale: Option<f64>,
    /// Extra buff_table rows (or buff_table keys) held while the slot is
    /// active, e.g. a row with `ignoreTargetSide` (C3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buffs: Vec<serde_json::Value>,
    /// Seconds active; overrides the level's duration (<= 0: until stopped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Seconds after the slot ends before it can start again (per card).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<f64>,
    /// At the start HP rises by the whole max-HP gain of the slot's buffs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub max_hp_refill: bool,
    /// Name of a bare slot in events and rows (default `extra_slot`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Snapshot `extraSkillScript`: one start or stop attempt at `tick`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtraSkillOrder {
    pub tick: u32,
    pub char_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
    pub slot: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SlotDef {
    skill_id: String,
    uses: Option<u32>,
    sp_cost: Fp,
    init_sp: Fp,
    sp_type: i64,
    increment: Fp,
    /// None: until stopped or the owner leaves (level duration <= 0).
    duration: Option<Fp>,
    specs: Vec<SpecId>,
    after: Vec<SpecId>,
    mode: Option<u8>,
    unhosted: Option<String>,
    /// Frames between the end and the next start.
    cooldown: u32,
    refill: bool,
}

#[derive(Clone, Debug)]
struct Active {
    remaining: Option<Fp>,
    buffs: Vec<BuffUid>,
    /// Mode to return to when this slot switched the owner's mode.
    restore_mode: Option<u8>,
}

#[derive(Clone, Debug)]
struct SlotRt {
    sp: Fp,
    active: Option<Active>,
    /// Natural recovery timer (spType bit 1), as the main skill's.
    timer: Option<crate::world::SpRecoveryTimer>,
}

#[derive(Clone, Debug, Default)]
pub struct ExtraSkills {
    pub(crate) any: bool,
    /// Per squad template, per slot (slot n = index n-1).
    defs: Vec<Vec<SlotDef>>,
    used: BTreeMap<(usize, u32), u32>,
    /// First frame a slot that ended may start again, per card.
    ready_at: BTreeMap<(usize, u32), u32>,
    rt: BTreeMap<Uid, Vec<SlotRt>>,
    pub(crate) orders: Vec<ExtraSkillOrder>,
    /// This frame's attempts: (uid, slot, stop, result).
    pub(crate) results: Vec<(Uid, u32, bool, Result<(), String>)>,
}

fn unhosted(def: &crate::skill::SkillDef, template_mode: Option<u8>) -> Option<String> {
    if let Some(r) = &def.refusal {
        return Some(format!("refused:{r}"));
    }
    if !matches!(def.family, crate::skill::Family::Prefab { .. }) {
        return Some(format!("family:{}", def.family.label()));
    }
    let Some(p) = def.prefab.as_ref() else { return Some("no_prefab".into()) };
    if def.range_id.is_some() {
        return Some("range_change".into());
    }
    if let Some((m, _)) = &p.mode {
        if template_mode != Some(*m) {
            return Some("mode_not_hosted_by_template".into());
        }
    }
    let checks: [(&str, bool); 43] = [
        ("operator_attack_cast", p.operator_attack_cast.is_some()),
        ("native_burst", p.native_burst.is_some()),
        ("sub_talents", !p.sub_talent_comps.is_empty()),
        ("predefined_summon", p.predefined_summon.is_some()),
        ("literal_general_modes", p.literal_general_modes.is_some() || p.literal_general_token_mode.is_some()),
        ("relic_device", p.relic_device_born.is_some() || p.relic_toolgun.is_some()),
        ("no_level", p.no_level.is_some()),
        ("next_attack_range", p.next_attack_range.is_some()),
        ("next_attack_extra", p.next_attack_extra.is_some()),
        ("replacement_remaining", p.replacement_remaining.is_some()),
        ("other_modes", p.other_modes_remaining.is_some()),
        ("other_dependencies", p.other_dependencies.is_some()),
        ("other_remaining", p.other_remaining.is_some()),
        ("other_lz", p.other_lz.is_some() || p.other_lz_tokens.is_some() || p.other_lz_attacks.is_some()),
        ("other_ak", p.other_ak.is_some()),
        ("ranged_extra", p.ranged_extra.is_some()),
        ("passive", p.passive.is_some()),
        ("instant_damage", p.instant_damage.is_some()),
        ("talent_probability_cost", p.talent_probability_cost.is_some()),
        ("multi_target", p.multi_target.is_some()),
        ("area_lifetime", p.area_lifetime.is_some()),
        ("area_defense", p.area_defense.is_some()),
        ("area_trap", p.area_trap.is_some()),
        ("area_support", p.area_support.is_some()),
        ("active_buff_text", p.active_buff_text.is_some()),
        ("tv", p.tv_core.is_some() || p.tv_attack.is_some() || p.tv_support.is_some() || p.tv_tokens.is_some()),
        ("area_mode", p.area_mode.is_some()),
        ("area_funnel", p.area_funnel.is_some()),
        ("crowd", p.crowd.is_some()),
        ("displacement", p.displacement.is_some()),
        ("summons", p.summons.is_some()),
        ("special_cc", p.special_cc.is_some()),
        ("healing", p.healing.is_some()),
        ("ammo", p.ammo.is_some()),
        ("ready_abilities", !p.ready_abilities.is_empty()),
        ("target_cast", p.target_text.is_some() || p.target_cast.is_some()),
        ("ability_group", p.ability_group.is_some()),
        ("around_target", p.around_target.is_some()),
        ("group_cast", p.group_cast.is_some()),
        ("required_cost", p.required_cost.is_some()),
        ("wrapped_abilities", !p.wrapped_indices.is_empty() || !p.during.is_empty()),
        ("hit_effects", !p.hit_buffs.is_empty() || !p.hit_cc.on_hit.is_empty() || !def.hit_cc.on_hit.is_empty()),
        ("cast_or_discard", p.cast.is_some() || p.discard.is_some() || p.mode_buff_targets.len() > 0),
    ];
    checks.iter().find(|(_, on)| *on).map(|(name, _)| (*name).to_string())
}

impl<S: Sink> Battle<S> {
    /// Battle construction, after the main skill specs are registered.
    pub(crate) fn init_extra_skills(&mut self, data: &crate::data::GameData, snap: &crate::snapshot::Snapshot) {
        let mut defs: Vec<Vec<SlotDef>> = vec![Vec::new(); snap.squad.len()];
        for es in &snap.extra_skills {
            // Entries naming no squad member have no card to sit on.
            let Some(ti) = snap.squad.iter().position(|c| c.char_id == es.char_id) else { continue };
            let slot = self.compile_extra_skill(ti, &es.char_id, es, data);
            defs[ti].push(slot);
        }
        self.extra_skills.any = defs.iter().any(|d| !d.is_empty());
        self.extra_skills.defs = defs;
        self.extra_skills.orders = snap.extra_skill_script.clone();
        self.extra_skills.orders.sort_by_key(|o| o.tick);
        self.has_programs = !self.programs.is_empty();
    }

    fn compile_extra_skill(&mut self, ti: usize, char_id: &str, es: &ExtraSkill, data: &crate::data::GameData) -> SlotDef {
        let mut slot = SlotDef {
            skill_id: es.skill_id.clone(), uses: es.uses, sp_cost: Fp::ZERO, init_sp: Fp::ZERO, sp_type: 0, increment: Fp::ZERO,
            duration: None, specs: Vec::new(), after: Vec::new(), mode: None, unhosted: None,
            cooldown: es.cooldown.map_or(0, |c| (c.max(0.0) / self.dt.to_f64()).round() as u32), refill: es.max_hp_refill,
        };
        let override_duration = |d: f64| (d > 0.0).then(|| Fp::from_data(d));
        if es.skill_id.is_empty() {
            slot.skill_id = es.name.clone().unwrap_or_else(|| "extra_slot".into());
            slot.duration = es.duration.and_then(override_duration);
            self.extra_slot_rows(&mut slot, es, data);
            return slot;
        }
        let lv = &data.skill_table[&es.skill_id]["levels"][es.level.saturating_sub(1)];
        let Some(def) = crate::skill::compile_level(&es.skill_id, lv, Some(char_id)) else {
            slot.unhosted = Some("unknown_skill_or_level".into());
            return slot;
        };
        let template_mode = self.ops.get(ti).and_then(|t| t.skill_switch.as_ref()).map(|(m, _)| *m);
        slot.unhosted = unhosted(&def, template_mode);
        let scale = Fp::from_data(es.sp_cost_scale.unwrap_or(1.0));
        slot.sp_cost = def.sp_cost.mul(scale);
        slot.init_sp = def.init_sp.min(slot.sp_cost);
        slot.sp_type = def.sp_type;
        slot.increment = def.increment;
        if slot.unhosted.is_some() {
            return slot;
        }
        let p = def.prefab.clone().expect("hosted prefab");
        // [STUB BasicSkill] the level's own authored use limit also bounds the slot.
        if let Some((max, _)) = p.trigger_limit {
            slot.uses = Some(slot.uses.map_or(max, |n| n.min(max)));
        }
        slot.duration = (!p.infinite && def.duration > Fp::ZERO).then_some(def.duration);
        if let Some(d) = es.duration {
            slot.duration = override_duration(d);
        }
        slot.mode = p.mode.as_ref().map(|(m, _)| *m);
        for b in p.skill_start.iter().chain(p.buffs.iter()) {
            let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
            let id = self.buffs.register(s);
            if !b.peek.is_empty() {
                self.spec_peek.insert(id, b.peek.clone());
            }
            slot.specs.push(id);
        }
        if let Some(am) = p.attack {
            let mut s = BuffSpec::simple(format!("extra_skill:{}", def.skill_id), SourceKind::Skill, None, vec![]);
            s.effect = Effect::AttackModifier(am);
            slot.specs.push(self.buffs.register(s));
        }
        if !self.extra_slot_rows(&mut slot, es, data) {
            return slot;
        }
        for b in &p.after {
            let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
            let id = self.buffs.register(s);
            if !b.peek.is_empty() {
                self.spec_peek.insert(id, b.peek.clone());
            }
            slot.after.push(id);
        }
        slot
    }

    /// The slot's `buffs` rows; false (and `unhosted`) on a bad row.
    fn extra_slot_rows(&mut self, slot: &mut SlotDef, es: &ExtraSkill, data: &crate::data::GameData) -> bool {
        for row in &es.buffs {
            let row = match row {
                serde_json::Value::String(k) => match data.buff_table.get(k) { Some(r) => r.clone(), None => { slot.unhosted = Some(format!("buff:{k}:not_in_buff_table")); return false; } },
                r => r.clone(),
            };
            match self.fan_row_spec(&row, None, SourceKind::Skill, false) {
                Ok(s) => slot.specs.push(self.buffs.register(s)),
                Err(e) => { slot.unhosted = Some(format!("buff:{e}")); return false; }
            }
        }
        true
    }

    fn extra_template(&self, uid: Uid) -> Option<usize> {
        let u = uid as usize;
        let op = self.world.op.get(u)?.as_ref()?;
        (self.world.alive[u] && !self.world.unit_meta[u].predefined).then_some(op.template as usize)
    }

    fn extra_rt(&mut self, uid: Uid, ti: usize) -> &mut Vec<SlotRt> {
        let defs = &self.extra_skills.defs[ti];
        self.extra_skills.rt.entry(uid).or_insert_with(|| defs.iter().map(|d| SlotRt { sp: d.init_sp, active: None, timer: None }).collect())
    }

    /// Why `slot` of `uid` cannot start (or stop) now; no side effects.
    pub(crate) fn extra_skill_check(&self, uid: Uid, slot: u32, stop: bool) -> Result<(), String> {
        let ti = self.extra_template(uid).ok_or("unit_not_alive")?;
        let def = slot.checked_sub(1).and_then(|i| self.extra_skills.defs.get(ti)?.get(i as usize)).ok_or("extra_skill_unknown_slot")?;
        let rt = self.extra_skills.rt.get(&uid).and_then(|v| v.get(slot as usize - 1));
        let active = rt.is_some_and(|r| r.active.is_some());
        if stop {
            return if active { Ok(()) } else { Err("extra_skill_not_active".into()) };
        }
        if let Some(why) = &def.unhosted {
            return Err(format!("extra_skill_unhosted:{why}"));
        }
        if active {
            return Err("extra_skill_active".into());
        }
        if def.uses.is_some_and(|n| self.extra_skills.used.get(&(ti, slot)).copied().unwrap_or(0) >= n) {
            return Err("extra_skill_no_uses".into());
        }
        if self.extra_skills.ready_at.get(&(ti, slot)).is_some_and(|&f| self.frame < f) {
            return Err("extra_skill_cooling".into());
        }
        if rt.map_or(def.init_sp, |r| r.sp) < def.sp_cost {
            return Err("extra_skill_not_ready".into());
        }
        let abn = self.world.abnormal[uid as usize];
        if abn & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0 {
            return Err("skill_locked".into());
        }
        if abn & crate::buff::ABN_STUNNED != 0 {
            return Err("unit_stunned".into());
        }
        Ok(())
    }

    /// Player-input phase: due orders run once each, in order.
    pub(crate) fn extra_skill_orders(&mut self) {
        self.extra_skills.results.clear();
        if self.extra_skills.orders.first().is_none_or(|o| o.tick > self.frame) {
            return;
        }
        let due: Vec<_> = {
            let n = self.extra_skills.orders.iter().take_while(|o| o.tick <= self.frame).count();
            self.extra_skills.orders.drain(..n).collect()
        };
        for o in due {
            let uid = o.uid.or_else(|| {
                (0..self.world.op.len()).find(|&u| {
                    self.world.alive[u] && self.world.op[u].as_ref().is_some_and(|op| self.ops[op.template as usize].char_id == o.char_id)
                }).map(|u| u as Uid)
            });
            let result = match uid {
                None => Err("unit_not_alive".to_string()),
                Some(uid) => self.extra_skill_check(uid, o.slot, o.stop).map(|()| {
                    if o.stop { self.extra_skill_stop(uid, o.slot, "manual") } else { self.extra_skill_start(uid, o.slot) }
                }),
            };
            self.extra_skills.results.push((uid.unwrap_or(u32::MAX), o.slot, o.stop, result));
        }
    }

    fn extra_skill_start(&mut self, uid: Uid, slot: u32) {
        let ti = self.extra_template(uid).expect("checked");
        let i = slot as usize - 1;
        let def = self.extra_skills.defs[ti][i].clone();
        let rt = &mut self.extra_rt(uid, ti)[i];
        let sp_pre = rt.sp;
        rt.sp = (rt.sp - def.sp_cost).max(Fp::ZERO);
        let sp_post = rt.sp;
        *self.extra_skills.used.entry((ti, slot)).or_default() += 1;
        let (hp0, max0) = (self.world.hp[uid as usize], self.world.stats[uid as usize].max_hp);
        let mut buffs = Vec::new();
        for &spec in &def.specs {
            if let Some(b) = self.add_buff(spec, uid, Some(uid)) {
                buffs.push(b);
            }
        }
        let max1 = self.world.stats[uid as usize].max_hp;
        if def.refill && max1 > max0 && self.world.alive[uid as usize] {
            self.world.hp[uid as usize] = (hp0 + (max1 - max0)).min(max1);
        }
        let current = self.world.comp[uid as usize].as_ref().map(|c| c.mode);
        let restore_mode = match (def.mode, current) {
            (Some(m), Some(c)) if m != c => {
                self.comp_switch_mode(uid, m, "extra_skill");
                Some(c)
            }
            _ => None,
        };
        self.extra_rt(uid, ti)[i].active = Some(Active { remaining: def.duration, buffs, restore_mode });
        let me = self.world.uref(uid);
        let (skill_id, duration) = (def.skill_id.clone(), def.duration.unwrap_or(Fp::ZERO));
        self.emit(Kind::SkillStart, Some(me), None, || Payload::Skill {
            skill_id, family: "extra_skill", trigger: "manual", sp_pre, sp_post, charges: 0, duration, anim: None, cast_ticks: 0,
        });
    }

    fn extra_skill_stop(&mut self, uid: Uid, slot: u32, reason: &'static str) {
        let Some(ti) = self.world.op.get(uid as usize).and_then(Option::as_ref).map(|o| o.template as usize) else { return };
        let i = slot as usize - 1;
        let Some(active) = self.extra_skills.rt.get_mut(&uid).and_then(|v| v[i].active.take()) else { return };
        let def = self.extra_skills.defs[ti][i].clone();
        if def.cooldown > 0 {
            self.extra_skills.ready_at.insert((ti, slot), self.frame + def.cooldown);
        }
        for b in active.buffs {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "extra_skill_end");
            }
        }
        if self.world.alive[uid as usize] {
            if let Some(m) = active.restore_mode.filter(|_| self.world.comp[uid as usize].as_ref().map(|c| c.mode) == def.mode) {
                self.comp_switch_mode(uid, m, "extra_skill_end");
            }
            for &spec in &def.after {
                self.add_buff(spec, uid, Some(uid));
            }
        }
        let me = self.world.uref(uid);
        let skill_id = def.skill_id.clone();
        self.emit(Kind::SkillEnd, Some(me), None, || Payload::SkillEnd { skill_id, reason });
    }

    /// End of frame: durations count down; slots of units that left the
    /// field are dropped (their buffs went with the unit). SP comes from
    /// the main skill's own paths (`extra_sp_natural`, `extra_sp_gain`).
    pub(crate) fn extra_skills_frame(&mut self) {
        if !self.extra_skills.any {
            return;
        }
        let uids: Vec<Uid> = (0..self.world.op.len() as Uid).filter(|&u| self.extra_template(u).is_some_and(|ti| !self.extra_skills.defs[ti].is_empty())).collect();
        self.extra_skills.rt.retain(|u, _| uids.contains(u));
        for uid in uids {
            let ti = self.extra_template(uid).expect("live");
            let n = self.extra_skills.defs[ti].len();
            for i in 0..n {
                let dt = self.dt;
                let rt = &mut self.extra_rt(uid, ti)[i];
                let expired = rt.active.as_mut().is_some_and(|a| {
                    a.remaining.as_mut().is_some_and(|r| {
                        *r = *r - dt;
                        *r <= Fp::ZERO
                    })
                });
                if expired {
                    self.extra_skill_stop(uid, i as u32 + 1, "duration");
                }
            }
        }
    }

    /// SP of the inactive extra slots, through the main skill's own SP
    /// paths (review item 1). Natural recovery (spType bit 1): called by
    /// `tick_sp_recovery` after its gates, a per-slot timer with the same
    /// rate (SpRecoveryPerSec x SpRecoverRatio), period rule and stop gates
    /// as the main skill's (`recover_sp_timer_tick`): one SP per completed
    /// period. Offensive / defensive (bit 2 / 4): called by `gain_sp` at
    /// the main skill's own attack and hit call sites (after cancelled /
    /// `ignore_for_sp` packets were dropped there), with its support and
    /// stun gates, `increment` per call.
    pub(crate) fn extra_sp_natural(&mut self, uid: Uid) {
        let Some(ti) = self.extra_template(uid) else { return };
        if self.extra_skills.defs[ti].is_empty() {
            return;
        }
        let blocked = self.ak_tokens_sp_blocked(uid) || self.world.abnormal[uid as usize] & crate::buff::ABN_SP_RECOVER_STOPPED != 0;
        let rate = self.entity_sp_recovery_rate(uid);
        let dt = self.dt;
        let n = self.extra_skills.defs[ti].len();
        for i in 0..n {
            let (cost, auto) = {
                let d = &self.extra_skills.defs[ti][i];
                (d.sp_cost, d.sp_type & 1 != 0)
            };
            let rt = &mut self.extra_rt(uid, ti)[i];
            if !auto || rt.active.is_some() {
                continue;
            }
            // UpdateSpRecoveryPerSec: a new rate settles the old timer at
            // OnTick(0) and keeps the elapsed time (or restarts when invalid).
            let mut timer = match rt.timer {
                None => crate::world::SpRecoveryTimer::new(rate),
                Some(old) if old.rate == rate => old,
                Some(mut old) if old.valid() => {
                    if !blocked && rt.sp < cost {
                        let c = old.update_multiple(Fp::ZERO);
                        rt.sp = (rt.sp + Fp::from_int(i64::from(c.max(0)))).min(cost);
                    }
                    if rate > Fp::from_raw(42_950) {
                        old.reset_keep_past(rate);
                        old
                    } else {
                        crate::world::SpRecoveryTimer::new(rate)
                    }
                }
                Some(_) => crate::world::SpRecoveryTimer::new(rate),
            };
            if timer.valid() && !blocked && rt.sp < cost {
                let c = timer.update_multiple(dt);
                rt.sp = (rt.sp + Fp::from_int(i64::from(c.max(0)))).min(cost);
            }
            rt.timer = Some(timer);
        }
    }

    /// `gain_sp` kind 2 (attack) / 4 (hit taken) for the extra slots.
    pub(crate) fn extra_sp_gain(&mut self, uid: Uid, kind: i64) {
        let Some(ti) = self.extra_template(uid) else { return };
        if self.extra_skills.defs[ti].is_empty() || !self.support_sp_allowed(uid) || self.world.abnormal[uid as usize] & crate::buff::ABN_STUNNED != 0 {
            return;
        }
        let gains: Vec<(usize, Fp, Fp)> = self.extra_skills.defs[ti].iter().enumerate()
            .filter(|(_, d)| d.sp_type == kind).map(|(i, d)| (i, d.increment, d.sp_cost)).collect();
        for (i, inc, cost) in gains {
            let rt = &mut self.extra_rt(uid, ti)[i];
            if rt.active.is_none() && rt.sp < cost {
                rt.sp = (rt.sp + inc).min(cost);
            }
        }
    }

    /// `state.skills` rows of the extra slots.
    pub(crate) fn extra_skill_rows(&self) -> Vec<Value> {
        let mut rows = Vec::new();
        if !self.extra_skills.any {
            return rows;
        }
        for u in 0..self.world.op.len() as Uid {
            let Some(ti) = self.extra_template(u) else { continue };
            for (i, def) in self.extra_skills.defs[ti].iter().enumerate() {
                let slot = i as u32 + 1;
                let rt = self.extra_skills.rt.get(&u).and_then(|v| v.get(i));
                let active = rt.and_then(|r| r.active.as_ref());
                let check = self.extra_skill_check(u, slot, false);
                rows.push(json!({"uid":u,"slot":slot,"skill_id":def.skill_id,"ready":check.is_ok(),"reason":check.err(),
                    "uses_left":def.uses.map(|n|n.saturating_sub(self.extra_skills.used.get(&(ti,slot)).copied().unwrap_or(0))),
                    "active":active.is_some(),"remaining":active.and_then(|a|a.remaining).map(|r|r.to_f64()),
                    "sp":rt.map_or(def.init_sp,|r|r.sp).to_f64(),"sp_cost":def.sp_cost.to_f64(),
                    "cooldown_left":self.extra_skills.ready_at.get(&(ti,slot)).filter(|&&f|f>self.frame).map(|&f|Fp::from_int((f-self.frame) as i64).mul(self.dt).to_f64())}));
            }
        }
        rows
    }
}
