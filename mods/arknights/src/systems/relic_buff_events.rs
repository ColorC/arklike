//! [STUB BuffTemplateNodes] Literal handlers for the relic event family.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, BuffUid, SourceKind},
    event::Sink,
    fp::Fp,
    nodes::Ev,
    relic::Bb,
    world::Uid,
};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub template: String,
    pub started: Fp,
    pub last_hit: Fp,
    pub count: i64,
    pub shield: Fp,
    pub mark: Fp,
    pub done: bool,
    pub children: Vec<BuffUid>,
    pub element_resistance: Fp,
}
#[derive(Default)]
pub(crate) struct Runtime {
    pub states: BTreeMap<BuffUid, State>,
    pub counters: BTreeMap<String, i64>,
    pub meta: serde_json::Map<String, serde_json::Value>,
    pub shield: i64,
    pub input_shield: Option<i64>,
    pub tags: BTreeMap<String, Vec<String>>,
    pub boards: BTreeMap<String, Bb>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn init_relic_buff_event_input(
        &mut self,
        data: &crate::data::GameData,
        snap: &crate::snapshot::Snapshot,
    ) {
        self.relic_dynamic.max_life = snap.roguelike_input.max_hp;
        self.relic_dynamic.relics = snap.roguelike_input.relic_buffs.iter().filter_map(|r|r["id"].as_str().or_else(||r["relicData"]["id"].as_str()).map(str::to_string)).collect();
        self.relic_buff_event_runtime.meta = snap.roguelike_input.meta.rest.clone();
        self.relic_buff_event_runtime.shield = snap.roguelike_input.shield.unwrap_or(0);
        for (id, c) in data.character_table.as_object().into_iter().flatten() {
            self.relic_buff_event_runtime.tags.insert(
                id.clone(),
                ["nationId", "groupId", "teamId"]
                    .into_iter()
                    .filter_map(|k| c[k].as_str().map(str::to_string))
                    .collect(),
            );
        }
        let ri = &snap.roguelike_input;
        let (rows, _) = crate::relic::rows(&ri.relic_buffs, &ri.outer_buffs, &ri.extra_buffs);
        for row in rows {
            if !crate::relic_global_remaining_conditions::matches(&row,ri).unwrap_or(false){continue;}
            if let Some(key) = row.bb.text("key").map(str::to_string) {
                if key.eq_ignore_ascii_case("rogue_2_relic_mark[king_suit]"){self.relic_dynamic.king_suit+=1;}
                self.relic_buff_event_runtime
                    .boards
                    .insert(key.to_ascii_lowercase(), row.bb);
            }
        }
    }
    pub(crate) fn relic_literal_attr(&mut self, b: BuffUid, a: Attr, mul: bool, v: Fp) {
        let mut channels = [Fp::ZERO, Fp::ZERO, Fp::ZERO, Fp::ONE];
        channels[if mul { 1 } else { 0 }] = v;
        self.node_set_attribute_channels(b, a, channels);
    }
    pub(crate) fn relic_literal_child(
        &mut self,
        b: BuffUid,
        target: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        flags: u32,
        life: Option<Fp>,
    ) -> Option<BuffUid> {
        let owner = self.buffs.insts[b as usize].owner;
        let mut spec =
            BuffSpec::simple(format!("literal:{b}:{key}"), SourceKind::Relic, life, mods);
        spec.abnormal = flags;
        spec.native_abnormal_flags = match crate::relic_buff_events::native_status_mask(flags) {
            Ok(mask) => Ok(mask),
            Err(why) => {
                self.refuse(crate::backend::Mech::RelicRowRefused, why);
                return None;
            }
        };
        spec.override_key = spec.key.clone();
        let id = self.buffs.register(spec);
        let kid = self.add_buff(id, target, Some(owner));
        if let Some(kid) = kid {
            self.relic_buff_event_runtime
                .states
                .entry(b)
                .or_default()
                .children
                .push(kid);
        }
        kid
    }
    pub(crate) fn relic_literal_clear(&mut self, b: BuffUid) {
        let list = self
            .relic_buff_event_runtime
            .states
            .entry(b)
            .or_default()
            .children
            .drain(..)
            .collect::<Vec<_>>();
        for x in list {
            self.remove_buff(x, "relic_condition_end");
        }
    }
    pub(crate) fn relic_literal_mods(bb: &Bb) -> Vec<(Attr, FormulaItem, Fp)> {
        [
            ("atk", Attr::Atk, true),
            ("max_hp", Attr::MaxHp, true),
            ("def", Attr::Def, true),
            ("attack_speed", Attr::AttackSpeed, false),
            ("magic_resistance", Attr::MagicResistance, false),
            ("block_cnt", Attr::BlockCnt, false),
            (
                "one_minus_status_resistance",
                Attr::OneMinusStatusResistance,
                true,
            ),
        ]
        .into_iter()
        .filter_map(|(k, a, m)| {
            bb.num(k).map(|v| {
                (
                    a,
                    if m {
                        FormulaItem::Multiplier
                    } else {
                        FormulaItem::Addition
                    },
                    Fp::from_data(v),
                )
            })
        })
        .collect()
    }
    pub(crate) fn relic_element_scale(&self, target: Uid) -> Fp {
        self.relic_buff_event_runtime
            .states
            .iter()
            .filter(|(&b, _)| {
                let i = &self.buffs.insts[b as usize];
                i.owner == target && i.enabled && !i.finished
            })
            .fold(Fp::ONE, |scale, (_, s)| {
                scale.mul(Fp::ONE - s.element_resistance)
            })
    }
    fn relic_ammo_refill(&mut self, b: BuffUid, owner: Uid, bb: &Bb) {
        if self
            .relic_buff_event_runtime
            .states
            .get(&b)
            .is_none_or(|s| s.done)
        {
            return;
        }
        let (Some(left), Some(capacity)) = (self.ammo_remaining(owner), self.ammo_capacity(owner))
        else {
            return;
        };
        let (Some(threshold), Some(ratio)) = (bb.num("ammo_max_ratio"), bb.num("ammo_add_ratio"))
        else {
            return;
        };
        if Fp::from_int(left as i64) <= Fp::from_int(capacity as i64).mul(Fp::from_data(threshold))
        {
            // The text leaves fractional bullets unspecified: round to nearest bullet.
            self.refill_active_ammo(owner, (capacity as f64 * ratio).round() as u32);
            self.relic_buff_event_runtime
                .states
                .get_mut(&b)
                .unwrap()
                .done = true;
        }
    }
    /// [STUB AddRemainingAmmoByMaxRatio] Check immediately after ordinary ammo
    /// consumption too, so a multi-round attack cannot skip the first threshold.
    pub(crate) fn relic_ammo_consumed(&mut self, owner: Uid) {
        let list = self
            .buffs
            .by_owner
            .get(owner as usize)
            .cloned()
            .unwrap_or_default();
        for b in list {
            let i = &self.buffs.insts[b as usize];
            if !i.enabled || i.finished {
                continue;
            }
            let bb = self.buffs.spec_of(b).graph.as_ref().and_then(|g| {
                g.events
                    .iter()
                    .flat_map(|(_, ops)| ops.iter())
                    .find_map(|op| match op {
                        crate::nodes::Op::RelicEvent { key, bb, .. }
                            if key == "add_remaining_ammo_by_max_ratio" =>
                        {
                            Some(bb.clone())
                        }
                        _ => None,
                    })
            });
            if let Some(bb) = bb {
                self.relic_ammo_refill(b, owner, &bb);
            }
        }
    }
    pub(crate) fn run_relic_literal(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &crate::systems::nodes::Ctx,
    ) -> bool {
        if let Some(result)=self.run_remaining_device_event(b,key,bb,ev){return result;}
        if crate::relic_buff_lifecycle::supports(key) {return self.run_relic_lifecycle(b,key,bb,ev,cx);}
        let owner = self.buffs.insts[b as usize].owner;
        let u = owner as usize;
        let now = self.play_time;
        if ev == Ev::BuffStart {
            self.relic_buff_event_runtime.states.insert(
                b,
                State {
                    template: key.into(),
                    started: now,
                    last_hit: now,
                    mark: Fp::ONE,
                    ..Default::default()
                },
            );
        }
        if ev == Ev::BuffFinish {
            self.relic_literal_clear(b);
            self.relic_buff_event_runtime.states.remove(&b);
            return true;
        }
        if crate::relic_buff_damage::supports(key) {
            return self.run_relic_damage(b,key,bb,ev,cx);
        }
        if let Some(result) = self.run_relic_remaining(b, key, bb, ev, cx) { return result; }
        if let Some(result) = self.run_relic_context(b, key, bb, ev, cx) {
            return result;
        }
        let n = |k: &str| bb.num(k).unwrap_or(0.0);
        let v = |k: &str| Fp::from_data(n(k));
        let active = self.skill_state(owner).is_some_and(|s| s.active.is_some())
            || self.ammo_remaining(owner).is_some();
        let start = ev == Ev::BuffStart;
        let tick = ev == Ev::BuffTrigger;
        let skill_start = ev == Ev::SkillStart;
        let skill_end = ev == Ev::SkillFinish;
        let hp_ratio = self.world.hp[u].div(self.world.stats[u].max_hp.max(Fp::ONE));
        match key {
            "rogue_2_hp_ratio_to_attr_add[atk]" | "rogue_2_hp_ratio_to_attr_add[attack_speed]"
                if tick =>
            {
                let (at, field, mul) = if key.ends_with("[atk]") {
                    (Attr::Atk, "atk", true)
                } else {
                    (Attr::AttackSpeed, "attack_speed", false)
                };
                let low = v("min_hp_ratio");
                let high = v("max_hp_ratio");
                let factor = (hp_ratio - low)
                    .div((high - low).max(Fp::from_data(0.00001)))
                    .clamp(Fp::ZERO, Fp::ONE);
                let from = v(&format!("min_{field}"));
                let to = v(&format!("max_{field}"));
                self.relic_literal_attr(b, at, mul, from + (to - from).mul(factor));
            }
            "rogue_3_bornShield[via_MaxHp]"
            | "rogue_6_char_shield_locate"
            | "rogue_6_char_first_shield" => {
                if start {
                    let permitted = if key == "rogue_6_char_first_shield" {
                        let count = self
                            .relic_buff_event_runtime
                            .counters
                            .entry(key.into())
                            .or_default();
                        *count += 1;
                        *count == 1
                    } else {
                        true
                    };
                    if permitted {
                        self.relic_buff_event_runtime
                            .states
                            .get_mut(&b)
                            .unwrap()
                            .shield =
                            self.world.stats[u]
                                .max_hp
                                .mul(if key.starts_with("rogue_3") {
                                    v("born_hp_ratio")
                                } else {
                                    v("scale")
                                });
                    }
                }
                if ev == Ev::TakeDamage
                    && cx.modk.is_some_and(|p| {
                        p.damage
                            && (key.starts_with("rogue_3")
                                || matches!(
                                    p.dtype,
                                    crate::data::DamageType::Physical
                                        | crate::data::DamageType::Magical
                                ))
                    })
                {
                    if let Some(packet) = self.packet_value.as_mut() {
                        let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                        let blocked = s.shield.min(*packet).max(Fp::ZERO);
                        s.shield -= blocked;
                        *packet -= blocked;
                        if blocked>Fp::ZERO {self.relic_damage_avoided(owner);}
                    }
                }
                if key == "rogue_6_char_first_shield"
                    && ev == Ev::AfterOutputDamage
                    && self.relic_buff_event_runtime.states[&b].shield > Fp::ZERO
                    && cx.modk.is_some_and(|p| {
                        p.attack_type == Some(crate::damage_context::SourceAttackType::NORMAL)
                    })
                {
                    if let Some((_, target)) = cx.modifier {
                        self.deal_buff_damage(
                            owner,
                            target,
                            self.world.stats[u].atk.mul(v("atk_scale")),
                            crate::data::DamageType::Magical,
                        );
                    }
                }
            }
            "rogue_3_damage_block[stack]" => {
                if ev == Ev::TakeDamage && cx.modk.is_some_and(|p| p.damage) {
                    if let Some(packet) = self.packet_value.as_mut() {
                        *packet = Fp::ZERO;
                        self.relic_damage_avoided(owner);
                        self.dec_stack_or_finish(b, 1, "relic_shield_consumed");
                    }
                }
            }
            "rogue_6_char_shield_no_damage" => {
                if ev == Ev::TakeDamage && cx.modk.is_some_and(|p| p.damage && p.value > Fp::ZERO) {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .last_hit = now;
                }
                if tick {
                    let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                    if now - s.last_hit >= v("interval") {
                        s.shield = self.world.stats[u].max_hp.mul(v("scale"));
                        s.last_hit = now;
                    }
                }
                if ev == Ev::TakeDamage {
                    if let Some(packet) = self.packet_value.as_mut() {
                        let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                        let blocked = s.shield.min(*packet).max(Fp::ZERO);
                        s.shield -= blocked;
                        *packet -= blocked;
                        if blocked>Fp::ZERO {self.relic_damage_avoided(owner);}
                    }
                }
            }
            "rogue_2_camouflage" if tick => {
                let blocked = self.world.blocker[u].as_ref().is_some_and(|x| x.used > 0);
                if blocked {
                    self.relic_literal_clear(b);
                } else if self.relic_buff_event_runtime.states[&b].children.is_empty() {
                    self.relic_literal_child(
                        b,
                        owner,
                        "camouflage",
                        vec![],
                        crate::buff::ABN_CAMOUFLAGE,
                        None,
                    );
                }
            }
            "rogue_2_ensure_block" if start => {
                let stalker = self.world.op[u]
                    .as_ref()
                    .is_some_and(|o| self.ops[o.template as usize].sub_profession == "stalker");
                let current = self.world.attrs[u].get(Attr::BlockCnt);
                if !stalker && current < Fp::ONE {
                    self.relic_literal_attr(b, Attr::BlockCnt, false, Fp::ONE - current);
                }
            }
            "rogue_1_attack_up_after_skill"
            | "rogue_5_attack_speed_up_not_in_skill"
            | "rogue_4_special_hand[time]" => {
                if skill_end && key != "rogue_4_special_hand[time]" {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .count = 0;
                }
                if tick && (!active || key == "rogue_4_special_hand[time]") {
                    let cap=if key=="rogue_4_special_hand[time]"{self.relic_remaining.stack_caps.get(&owner).copied().unwrap_or(n("max_stack_cnt") as i64)}else{n("max_stack_cnt") as i64};
                    let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                    s.count = (s.count + 1).min(cap);
                }
                if tick || skill_end {
                    let count = Fp::from_int(self.relic_buff_event_runtime.states[&b].count);
                    let (at, field, mul) = if key == "rogue_5_attack_speed_up_not_in_skill" {
                        (Attr::AttackSpeed, "attack_speed", false)
                    } else {
                        (Attr::Atk, "atk", true)
                    };
                    self.relic_literal_attr(b, at, mul, count.mul(v(field)));
                }
            }
            "rogue_2_atk_up_on_output_damage" => {
                if ev == Ev::AfterOutputDamage
                    && cx.modk.is_some_and(|p| p.damage && p.value > Fp::ZERO)
                {
                    let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                    s.count = (s.count + 1).min(n("max_stack_cnt") as i64);
                    s.last_hit = now;
                }
                if tick && now - self.relic_buff_event_runtime.states[&b].last_hit >= v("duration")
                {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .count = 0;
                }
                if tick || ev == Ev::AfterOutputDamage {
                    self.relic_literal_attr(
                        b,
                        Attr::Atk,
                        true,
                        v("atk").mul(Fp::from_int(self.relic_buff_event_runtime.states[&b].count)),
                    );
                }
            }
            "rogue_3_lossHP" if tick => {
                self.no_source_damage(owner, v("value"), true);
            }
            "rogue_3_relic_fight_27" if tick => {
                if !self.relic_buff_event_runtime.states[&b].done {
                    self.relic_literal_attr(
                        b,
                        Attr::BlockCnt,
                        false,
                        v("block_cnt").mul(Fp::from_int(2)),
                    );
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = true;
                }
            }
            "rogue_5_limit_game_time" | "rogue_6_relic_after_play_time" if tick => {
                if now
                    >= if key.starts_with("rogue_6") {
                        v("time")
                    } else {
                        v("duration")
                    }
                {
                    self.remove_buff(b, "relic_time_limit");
                }
            }
            "rogue_5_lose_sp_limit_game_time" if start => {
                if now < v("duration") {
                    let (sp, _, _, _) = self.entity_sp(owner);
                    self.modify_entity_sp(owner, -sp.mul(v("sp")), true, "relic_deploy_sp_loss");
                }
            }
            "ammo_skill_start_attri_up" if skill_start => {
                if self.ammo_plan(owner).is_some() {
                    self.relic_literal_child(
                        b,
                        owner,
                        "ammo_start",
                        Self::relic_literal_mods(bb),
                        0,
                        Some(v("duration")),
                    );
                }
            }
            "atk_up_when_atk_in_ammo_skill_state" => {
                if skill_start || skill_end {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .count = 0;
                    self.relic_literal_attr(b, Attr::Atk, true, Fp::ZERO);
                }
                if ev == Ev::AfterOutputDamage
                    && active
                    && self.ammo_plan(owner).is_some()
                    && cx.modk.is_some_and(|p| p.damage && p.value > Fp::ZERO)
                {
                    let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                    s.count = (s.count + 1).min(n("max_stack_cnt") as i64);
                    self.relic_literal_attr(
                        b,
                        Attr::Atk,
                        true,
                        v("atk").mul(Fp::from_int(self.relic_buff_event_runtime.states[&b].count)),
                    );
                }
            }
            "add_remaining_ammo_by_max_ratio" => {
                if skill_start {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = false;
                }
                if tick {
                    self.relic_ammo_refill(b, owner, bb);
                }
            }
            "first_deploy_char_attri_up" if start => {
                let count = self
                    .relic_buff_event_runtime
                    .counters
                    .entry(key.into())
                    .or_default();
                *count += 1;
                if *count == 1 {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .element_resistance = Fp::from_data(0.5);
                    self.relic_literal_child(
                        b,
                        owner,
                        "first_deploy",
                        Self::relic_literal_mods(bb),
                        0,
                        None,
                    );
                }
            }
            "max_hp_up_by_build_cnt" if start => {
                let charid = self.world.unit_meta[u].id.clone();
                let count = self
                    .relic_buff_event_runtime
                    .counters
                    .entry(format!("{key}:{charid}"))
                    .or_default();
                *count += 1;
                let value = v("max_hp").mul(Fp::from_int(*count));
                self.relic_literal_attr(b, Attr::MaxHp, true, value);
            }
            "attri_up_filter_level_cost" if tick => {
                let on = self.cost >= n("cost") as i64;
                if on && self.relic_buff_event_runtime.states[&b].children.is_empty() {
                    self.relic_literal_child(
                        b,
                        owner,
                        "cost_attrs",
                        Self::relic_literal_mods(bb),
                        0,
                        None,
                    );
                }
                if !on {
                    self.relic_literal_clear(b);
                }
            }
            "rogue_5_buff_when_get_abnormal_flag" if tick => {
                let on = self.world.abnormal[u]
                    & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN | crate::buff::ABN_COLD)
                    != 0;
                if on && self.relic_buff_event_runtime.states[&b].children.is_empty() {
                    self.relic_literal_child(
                        b,
                        owner,
                        "abnormal_attrs",
                        vec![
                            (Attr::Def, FormulaItem::Addition, v("def")),
                            (
                                Attr::MagicResistance,
                                FormulaItem::Addition,
                                v("magic_resistance"),
                            ),
                        ],
                        0,
                        None,
                    );
                }
                if !on {
                    self.relic_literal_clear(b);
                }
            }

            "rogue_3_createBuffInRange[atk]" | "rogue_3_createBuffInRange[atk_speed]" if tick => {
                // The four orthogonal neighbours are symmetric; each owner counts live
                // operators, so moving/leaving removes the contribution on the next tick.
                let pos = self.world.pos[u];
                let count = self
                    .live_ops
                    .iter()
                    .filter(|&&t| {
                        t != owner
                            && self.world.alive[t as usize]
                            && self.world.unit_meta[t as usize].actual_character
                            && ((self.world.pos[t as usize].0 - pos.0).abs()
                                + (self.world.pos[t as usize].1 - pos.1).abs())
                                <= Fp::from_data(1.01)
                    })
                    .count();
                let (at, field, mul) = if key.ends_with("[atk]") {
                    (Attr::Atk, "atk", true)
                } else {
                    (Attr::AttackSpeed, "attack_speed", false)
                };
                self.relic_literal_attr(b, at, mul, v(field).mul(Fp::from_int(count as i64)));
            }
            "rogue_5_token_attri_up_aura" if tick => {
                let count = self
                    .live_ops
                    .iter()
                    .filter(|&&t| {
                        self.world.alive[t as usize]
                            && self.world.op[t as usize].as_ref().is_some_and(|o| {
                                self.ops[o.template as usize].profession == "TOKEN"
                            })
                    })
                    .count() as i64;
                let count = count.min(n("max_stack_cnt") as i64);
                for (at, field) in [(Attr::Atk, "atk"), (Attr::Def, "def")] {
                    self.relic_literal_attr(b, at, false, v(field).mul(Fp::from_int(count)));
                }
            }
            "rogue_5_attri_up_count_deploy" | "rogue_5_attri_up_count_deploy[unique]" if start => {
                // Each matched deployment advances the shared row counter, including a
                // redeployment. Only the fifth deploy receives this once-per-battle buff.
                let count = self
                    .relic_buff_event_runtime
                    .counters
                    .entry(key.into())
                    .or_default();
                *count += 1;
                if *count == 5 {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .element_resistance = v("ep_damage_resistance");
                    self.relic_literal_child(
                        b,
                        owner,
                        "fifth_deploy",
                        Self::relic_literal_mods(bb),
                        0,
                        None,
                    );
                }
            }
            "rogue_5_aoe_fear_via_hp_ratio" => {
                if start {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .mark = hp_ratio;
                }
                if tick || ev == Ev::OwnerKilled {
                    let mark = self.relic_buff_event_runtime.states[&b].mark;
                    if mark - hp_ratio >= v("hp_ratio") {
                        self.relic_buff_event_runtime
                            .states
                            .get_mut(&b)
                            .unwrap()
                            .mark = hp_ratio;
                        for t in self.live_hostiles() {
                            if self.world.alive[t as usize] && self.multi_target_in_range(owner, t)
                            {
                                self.relic_literal_child(
                                    b,
                                    t,
                                    "hp_loss_fear",
                                    vec![],
                                    crate::buff::ABN_FEARED,
                                    Some(v("fear")),
                                );
                            }
                        }
                    }
                }
            }
            "rogue_6_sniper_book" => {
                if skill_start {
                    self.relic_literal_child(
                        b,
                        owner,
                        "sniper_skill",
                        Self::relic_literal_mods(bb),
                        0,
                        Some(v("duration")),
                    );
                }
                if tick
                    && self
                        .buffs
                        .contains_enabled(owner, "rogue_6_sniper_book_2", None)
                {
                    self.modify_entity_sp(owner, v("sp"), false, "relic_sniper_book");
                }
            }
            "rogue_6_caster_book_2" if skill_end => {
                let count = self
                    .live_ops
                    .iter()
                    .filter(|&&t| {
                        self.world.alive[t as usize]
                            && self.world.op[t as usize].as_ref().is_some_and(|o| {
                                self.ops[o.template as usize].profession == "CASTER"
                            })
                    })
                    .count();
                self.modify_entity_sp(
                    owner,
                    v("sp").mul(Fp::from_int(count as i64)),
                    true,
                    "relic_caster_skill_end",
                );
            }
            "rogue_6_tank_book" => {
                if start || skill_end {
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .started = now;
                }
                if start || tick || skill_end {
                    let ratio = (Fp::ONE
                        - (now - self.relic_buff_event_runtime.states[&b].started)
                            .div(v("duration").max(Fp::from_data(0.001))))
                    .clamp(Fp::ZERO, Fp::ONE);
                    for (at, field) in [(Attr::Atk, "atk"), (Attr::MaxHp, "max_hp")] {
                        self.relic_literal_attr(b, at, true, v(field).mul(ratio));
                    }
                    let block = if hp_ratio > v("hp_ratio")
                        && self
                            .buffs
                            .contains_enabled(owner, "rogue_6_tank_book_2", None)
                    {
                        v("rogue_6_tank_book_block_cnt.block_cnt")
                    } else {
                        Fp::ZERO
                    };
                    self.relic_literal_attr(b, Attr::BlockCnt, false, block);
                }
            }
            "rogue_5_sp_recover_any_char_skill_start_finish" => {
                if skill_start
                    && self.world.op[u]
                        .as_ref()
                        .and_then(|o| self.ops[o.template as usize].skill.as_ref())
                        .is_some_and(|s| s.skill_type == crate::skill::SkillType::Manual)
                {
                    self.relic_buff_event_runtime.counters.insert(key.into(), 1);
                    let list = self
                        .relic_buff_event_runtime
                        .states
                        .iter()
                        .filter(|(_, s)| s.template == key)
                        .map(|(&x, _)| x)
                        .collect::<Vec<_>>();
                    for x in list {
                        self.remove_buff(x, "first_manual_skill");
                    }
                }
                if start && self.relic_buff_event_runtime.counters.get(key) == Some(&1) {
                    self.remove_buff(b, "first_manual_skill");
                }
            }
            "rogue_3_relic_hand_4" if tick => {
                let charid = self.world.op[u]
                    .as_ref()
                    .map(|o| self.ops[o.template as usize].char_id.clone())
                    .unwrap_or_default();
                let tag = format!("{key}:{charid}");
                if self
                    .relic_buff_event_runtime
                    .counters
                    .get(&tag)
                    .copied()
                    .unwrap_or(0)
                    == 0
                {
                    self.relic_buff_event_runtime.counters.insert(tag, 1);
                    self.relic_buff_event_runtime.shield += n("life_point") as i64;
                }
            }
            "rogue_3_relic_book_3" if tick => {
                let sources = self
                    .relic_buff_event_runtime
                    .states
                    .iter()
                    .filter(|(&x, s)| !self.buffs.insts[x as usize].finished && s.template == key)
                    .count();
                // All sources have the same period. The first eight live sources grant
                // one cost each, rather than each source granting a global total again.
                let rank = self
                    .relic_buff_event_runtime
                    .states
                    .iter()
                    .filter(|(&x, s)| {
                        x <= b && !self.buffs.insts[x as usize].finished && s.template == key
                    })
                    .count();
                if rank <= n("value") as usize && sources > 0 {
                    self.cost = (self.cost + n("rogue_3_relic_book_3[cost].cost") as i64)
                        .min(self.max_cost_ceil);
                }
            }

            _ => {}
        }
        true
    }
}
