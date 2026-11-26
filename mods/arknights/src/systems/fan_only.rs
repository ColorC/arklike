//! Runtime of the fan-row-only nodes and events (`crate::fan_only`).
use super::nodes::Ctx;
use crate::{
    attributes::{process_final_scaler, Attr, FormulaItem},
    battle::Battle,
    buff::BuffUid,
    data::DamageType,
    event::Sink,
    fan_only::{MainBuffStatus, Plan},
    fp::Fp,
    nodes::Ev,
    world::Uid,
};

impl<S: Sink> Battle<S> {
    pub(crate) fn has_other_buff_start_listener(&self, owner: Uid, resistable: bool) -> bool {
        let events = crate::nodes::ev_bit(Ev::OtherBuffStart)
            | if resistable { crate::nodes::ev_bit(Ev::OtherResistableBuffStart) } else { 0 };
        if self.graph_ev_mask & events == 0 {
            return false;
        }
        self.buffs.owner_event_iter(owner).iter().any(|uid| {
            let instance = self.buffs.insts[uid as usize];
            let spec = self.buffs.spec_of(uid);
            instance.enabled && !instance.finished && spec.fan_row && spec.graph.as_ref().is_some_and(|graph| {
                graph.ops(Ev::OtherBuffStart).is_some()
                    || (resistable && graph.ops(Ev::OtherResistableBuffStart).is_some())
            })
        })
    }

    pub(crate) fn fan_other_buff_start(&mut self, main: BuffUid) {
        // Entity selects one container callback. /
        //  use a single sorted iterator and a MainBuff push/pop.
        let owner = self.buffs.insts[main as usize].owner;
        let resistable = self.buffs.spec_of(main).status_resistable;
        if !self.has_other_buff_start_listener(owner, resistable) {
            return;
        }
        self.buffs.main_buff_stack.push(main);
        let guard = self.buffs.owner_event_iter(owner);
        for listener in guard.iter() {
            let instance = self.buffs.insts[listener as usize];
            if listener == main || instance.finished || !instance.enabled {
                continue;
            }
            if self.buffs.insts[main as usize].finished {
                break;
            }
            if !self.buffs.spec_of(listener).fan_row {
                continue;
            }
            self.run_buff_graph(listener, Ev::OtherBuffStart);
            if resistable {
                if self.buffs.insts[main as usize].finished {
                    break;
                }
                //  calls the same listener's 0x2d wrapper
                // directly, with no second listener eligibility check.
                self.run_buff_graph(listener, Ev::OtherResistableBuffStart);
            }
        }
        drop(guard);
        self.buffs.main_buff_stack.pop();
        self.flush_finished_buffs_native(owner);
    }

    fn main_buff_has_status(&self, main: BuffUid, status: MainBuffStatus) -> bool {
        let spec = self.buffs.spec_of(main);
        let attr = match status {
            MainBuffStatus::Slow if spec.key == "sluggish" => return true,
            MainBuffStatus::Slow => Attr::MoveSpeed,
            // No authored Limbus WEAK buff key is present in module.json
            // or effects.json. Recognize attack reduction by modifier.
            MainBuffStatus::Weak => Attr::Atk,
        };
        if let Some((_, channels)) = self.buffs.channel_overrides.get(&main)
            .into_iter().flatten().find(|(at, _)| *at == attr)
        {
            return channels[0] < Fp::ZERO || channels[1] < Fp::ZERO || channels[3] < Fp::ONE
                || (status == MainBuffStatus::Weak && channels[2] < Fp::ZERO);
        }
        spec.mods.iter().any(|&(at, item, value)| {
            at == attr && match item {
                FormulaItem::Addition | FormulaItem::Multiplier => value < Fp::ZERO,
                FormulaItem::FinalAddition => status == MainBuffStatus::Weak && value < Fp::ZERO,
                FormulaItem::FinalScaler => process_final_scaler(value) < Fp::ONE,
                _ => false,
            }
        })
    }

    pub(crate) fn run_fan_only(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match plan {
            Plan::MainBuffAbnormal { flags, combos, all } => {
                let Some(main) = self.buffs.main_buff() else { return false };
                if *flags == 0 && *combos == 0 {
                    return false;
                }
                let spec = self.buffs.spec_of(main);
                let matches = |present: &Result<i64, String>, requested: i64| -> Result<bool, String> {
                    if requested == 0 {
                        return Ok(*all);
                    }
                    let hit = *present.as_ref().map_err(Clone::clone)? & requested;
                    Ok(if *all { hit == requested } else { hit != 0 })
                };
                let result = matches(&spec.native_abnormal_flags, *flags)
                    .and_then(|flags_match| {
                        let combos_match = matches(&spec.native_abnormal_combos, *combos)?;
                        Ok(if *all { flags_match && combos_match } else { flags_match || combos_match })
                    });
                match result {
                    Ok(value) => value,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::BuffLifetime, why);
                        false
                    }
                }
            }
            Plan::MainBuffId(key) => self.buffs.main_buff().is_some_and(|b| self.buffs.spec_of(b).key == *key),
            Plan::MainBuffDuration => self.buffs.main_buff()
                .and_then(|b| self.buffs.life_of(b))
                .is_some_and(|life| crate::nodes::Cmp::Gt.test_source(life, Fp::ZERO, true)),
            Plan::AssignMainBuffLife { slot } => {
                let (Some(listener), Some(main)) = (cx.buff, self.buffs.main_buff()) else { return false };
                // Buff.cctor sets the infinity lifetime sentinel to FP(-1).
                let life = self.buffs.life_of(main).unwrap_or(Fp::from_int(-1));
                self.bb_set(listener, *slot, life.as_f32());
                true
            }
            Plan::SetMainBuffLife { value } => {
                let (Some(listener), Some(main)) = (cx.buff, self.buffs.main_buff()) else { return false };
                let Some(life) = self.bb_get(listener, *value).filter(|&value| value > 0.0) else { return false };
                let spec = self.buffs.spec_of(main);
                if spec.life.is_some() && !spec.finish_immediately && (spec.life != Some(Fp::ZERO) || spec.limited_zero) {
                    let life = Fp::from_f32(life);
                    let instance = &mut self.buffs.insts[main as usize];
                    instance.life_override = Some(life);
                    instance.remaining = Some(life);
                }
                // The native force-set logs on a non-LIMITED Buff. Its caller
                // still returns true after a positive blackboard value.
                true
            }
            Plan::MainBuffStatus { statuses, all } => {
                let Some(main) = self.buffs.main_buff() else { return false };
                if *all {
                    statuses.iter().all(|&status| self.main_buff_has_status(main, status))
                } else {
                    statuses.iter().any(|&status| self.main_buff_has_status(main, status))
                }
            }
            Plan::HpRatio { src, attr, mul, min, max, min_default, max_default, lo, hi } => {
                let Some(b) = cx.buff else { return false };
                let Some(u) = self.node_role(cx, src.unwrap_or(crate::nodes::Role::BuffOwner)) else { return false };
                let get = |r: &crate::nodes::BbRef, d: f32| Fp::from_f32(self.bb_get(b, *r).unwrap_or(d));
                let (a0, a1, l, h) = (get(min, *min_default), get(max, *max_default), get(lo, 0.0), get(hi, 0.0));
                let ratio = self.world.hp[u as usize].div(self.world.stats[u as usize].max_hp);
                // [STUB MathUtil.InverseLerp] Not spec on its own; an
                // empty span gives 0 (Unity's InverseLerp), then Clamp01.
                let t = if a0 != a1 { (ratio - a0).div(a1 - a0).clamp(Fp::ZERO, Fp::ONE) } else { Fp::ZERO };
                // TSMath.Lerp: value1 + (value2 - value1) * amount.
                let v = l + (h - l).mul(t);
                // Buff.TryUpdateAttributeModifier overloads (addition)
                // / (addition, scale): the other channels are
                // FP.Zero, the final scaler FP.One.
                let channels = if *mul { [Fp::ZERO, v, Fp::ZERO, Fp::ONE] } else { [v, Fp::ZERO, Fp::ZERO, Fp::ONE] };
                self.node_set_attribute_channels(b, *attr, channels);
                true
            }
            Plan::AtkAddition { dtype, value, default } => {
                let (Some(b), Some((packet, add))) = (cx.buff, self.fan_atk_addition) else { return false };
                if dtype.is_some_and(|d| d != packet) {
                    return false;
                }
                let v = Fp::from_f32(self.bb_get(b, *value).unwrap_or(*default));
                self.fan_atk_addition = Some((packet, add + v));
                true
            }
            Plan::IsCharacter { at } => self.node_role(cx, *at).is_some_and(|u| self.world.op[u as usize].is_some()),
            Plan::TargetAttr { at, attr, cmp, rhs } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                cmp.test_source(self.world.attrs[t as usize].get(*attr), *rhs, true)
            }
            Plan::BlockNum { at, slot } => {
                let (Some(b), Some(t)) = (cx.buff, self.node_role(cx, *at)) else { return false };
                if self.world.enemy[t as usize].is_none() && self.world.op[t as usize].is_none() {
                    return false;
                }
                let n = self.live_enemies.iter().filter(|&&e| self.world.blocked_by[e as usize] == Some(t)).count();
                self.bb_set(b, *slot, n as f32);
                true
            }
            Plan::SkillDuration { at, types } => {
                let Some(t) = self.node_role(cx, *at).filter(|&t| self.world.op[t as usize].is_some()) else { return false };
                let Some(def) = self.skill_state(t).and_then(|s| self.ops[s.def as usize].skill.as_ref()) else { return false };
                (0..8).contains(&def.duration_type) && *types & (1 << def.duration_type) != 0
            }
            Plan::SpType { at, sp_type } => {
                // No SpController (an operator without a skill, an enemy without SP data) reads spType 0,
                // which no `_spType` the node takes equals.
                let Some(t) = self.node_role(cx, *at) else { return false };
                self.entity_sp(t).2 == *sp_type
            }
            Plan::TargetEqual { a, b, both_null } => {
                let (x, y) = (self.node_role(cx, *a), self.node_role(cx, *b));
                if x.is_none() && y.is_none() { *both_null } else { x == y }
            }
            Plan::DamageValue { owner, scale, slot } => {
                let (Some(b), Some(m)) = (cx.buff, cx.modk) else { return false };
                if self.node_role(cx, *owner).is_none() || self.modifier_is_cancelled(m.cancelled, m.value) {
                    return false;
                }
                let s = (*scale).map_or(Fp::ONE, |k| Fp::from_f32(self.bb_get(b, k).unwrap_or(1.0)));
                let v = m.value.mul(s);
                if v <= Fp::ZERO {
                    return false;
                }
                self.bb_set(b, *slot, v.to_f64() as f32);
                true
            }
            Plan::DamageSplit { at, ratio, attack_type } => {
                let (Some(b), Some(m)) = (cx.buff, cx.modk) else { return false };
                let Some(t) = self.node_role(cx, *at) else { return false };
                if !m.damage || self.modifier_is_cancelled(m.cancelled, m.value) {
                    return false;
                }
                // [STUB SetSharedFlag(7)] the split packet's shared flag
                // index 7 is not mapped; the packet carries none. A split
                // packet is not split again (two rows naming each other would
                // otherwise recurse without end).
                if self.fan_in_split {
                    return false;
                }
                let r = Fp::from_f32(self.bb_get(b, *ratio).unwrap_or(1.0)).max(Fp::ZERO);
                self.fan_in_split = true;
                let done = self.node_damage(crate::systems::damage::NodePacket {
                    attack_type: Some(*attack_type),
                    src: None,
                    at: t,
                    dst: t,
                    atk: m.value.mul(r),
                    dtype: DamageType::True,
                    calc: false,
                    skip: false,
                    unhurtable: true,
                    ignore_for_sp: false,
                });
                self.fan_in_split = false;
                done
            }
            Plan::EpScale { element, one_minus, key } => {
                let (Some(b), Some(m)) = (cx.buff, cx.modk) else { return false };
                // Only the EP packet of fan_take_ep_damage carries an element.
                let Some(e) = self.fan_ep_element else { return false };
                let current = self.packet_value.unwrap_or(m.value);
                if self.modifier_is_cancelled(m.cancelled, current) {
                    return false;
                }
                if element.is_some_and(|x| x != e) {
                    return false;
                }
                let v = Fp::from_f32(self.bb_get(b, *key).unwrap_or(1.0));
                let scale = if *one_minus { (Fp::ONE - v).max(Fp::ZERO) } else { v };
                if let Some(value) = self.packet_value.as_mut() {
                    *value = value.mul(scale);
                }
                true
            }
            Plan::FixedHeal { at, src, value, scale, ignore_free } => {
                let Some(b) = cx.buff else { return false };
                let Some(t) = self.node_role(cx, *at) else { return false };
                if !self.world.alive[t as usize] || (!*ignore_free && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE != 0) {
                    return false;
                }
                let v = Fp::from_f32(self.bb_get(b, *value).unwrap_or(0.0)).mul(Fp::from_f32(self.bb_get(b, *scale).unwrap_or(1.0)));
                let s = self.node_role(cx, *src);
                self.heal_from(s, t, v);
                true
            }
        }
    }

    /// ON_TAKE_EP_DAMAGE for one element-damage packet of `element` on `dst`
    /// (Entity._OnApplyingModifier: after the target's
    /// ON_APPLYING_MODIFIER, BuffContainer.OnTakeEPDamage runs
    /// Buff.OnTakeEPDamage on every unfinished enabled buff with the
    /// modifier in the snapshot). Returns the packet value after the
    /// lists. Only fan rows compile this event, so nothing runs (and the
    /// amount comes back unchanged) unless one is held.
    pub(crate) fn fan_take_ep_damage(&mut self, src: Option<Uid>, dst: Uid, element: u8, amount: Fp, shared: u32) -> Fp {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::TakeEpDamage) == 0 || amount <= Fp::ZERO {
            return amount;
        }
        let info = super::nodes::ModInfo {
            damage: false,
            heal: false,
            dtype: DamageType::Elemental,
            attack_type: None,
            value: amount,
            cancelled: false,
            shared,
            ignore_for_sp: false,
        };
        // An EP packet is its own modifier: no outer HP cancellation lane.
        let outer = self.live_modifier.take();
        let saved = self.fan_ep_element.replace(element);
        let out = self.damage_modifier_owner_event(dst, src, dst, info, Ev::TakeEpDamage, shared);
        self.fan_ep_element = saved;
        self.live_modifier = outer;
        out.value
    }

    /// ON_EP_BREAK_START / ON_EP_BREAK_FINISH on `owner`'s buffs
    /// (EPController.set_isInBreakRecovery; Buff events
    /// 0x45 / 0x46, owner as TARGET). Fan rows only.
    pub(crate) fn fan_ep_break(&mut self, owner: Uid, ev: Ev) {
        if self.graph_ev_mask & crate::nodes::ev_bit(ev) == 0 {
            return;
        }
        let guard = self.buffs.owner_event_iter(owner);
        let hit: Vec<BuffUid> = guard
            .iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(ev).is_some())
            })
            .collect();
        for b in hit {
            let state = self.buffs.insts[b as usize];
            if state.finished || !state.enabled {
                continue;
            }
            let Some(g) = self.buffs.specs[state.spec as usize].graph.clone() else { continue };
            let Some(ops) = g.ops(ev) else { continue };
            let cx = self.buff_ctx(b);
            self.run_buff_event_list(b, ev, &cx, ops);
        }
    }

    /// BattleFormula.CalculateDamage ( / ): after the
    /// source's ON_CALCULATE_DAMAGE, the target's buffs run
    /// ON_BEING_CALCULATE_DAMAGE (Buff.OnBeingCalculateDamage, event
    /// 0x49, TARGET = owner). AttackInfo.GetFinalAtk  is
    /// max(0, atk * atkScale + (atkScale > 0 ? atkAddition: 0)); `atk` here
    /// already carries the scale, so the addition is dropped when it is not
    /// positive. Only fan rows compile this event (`fan_only::EVENTS`), so
    /// the caller checks graph_ev_mask before calling.
    pub(crate) fn being_calc_damage_atk(&mut self, dst: Uid, dtype: DamageType, atk: Fp) -> Fp {
        let guard = self.buffs.owner_event_iter(dst);
        let hit: Vec<BuffUid> = guard
            .iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(Ev::BeingCalculateDamage).is_some())
            })
            .collect();
        if hit.is_empty() {
            return atk;
        }
        let saved = self.fan_atk_addition.replace((dtype, Fp::ZERO));
        for b in hit {
            let state = self.buffs.insts[b as usize];
            if state.finished || !state.enabled {
                continue;
            }
            let spec = state.spec as usize;
            let Some(g) = self.buffs.specs[spec].graph.clone() else { continue };
            let Some(ops) = g.ops(Ev::BeingCalculateDamage) else { continue };
            let cx = self.buff_ctx(b);
            self.run_buff_event_list(b, Ev::BeingCalculateDamage, &cx, ops);
        }
        let add = self.fan_atk_addition.map_or(Fp::ZERO, |(_, a)| a);
        self.fan_atk_addition = saved;
        if atk > Fp::ZERO { (atk + add).max(Fp::ZERO) } else { atk }
    }
}
