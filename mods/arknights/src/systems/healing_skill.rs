//! [STUB Heal/ReplacementSkill] Ordinary skill SP/charges and Heal settlement.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::{Kind, Payload, Sink},
    fp::Fp,
    healing_skill::{Hot, Plan, Trigger},
    world::{Uid, World},
};
use std::sync::Arc;

pub(crate) struct HotState {
    pub(super) source: Uid,
    pub(super) target: Uid,
    pub(super) atk: Fp,
    pub(super) plan: Hot,
    pub(super) next: Fp,
    pub(super) end: Fp,
}
#[derive(Default)]
pub struct Runtime {
    pub(super) hots: Vec<HotState>,
    channels: std::collections::BTreeMap<Uid, ChannelState>,
    shields: std::collections::BTreeMap<Uid, (Fp, Fp, Option<crate::data::DamageType>)>,
    shield_buffs: std::collections::BTreeMap<Uid, u32>,
    shield_sources:std::collections::BTreeMap<Uid,Vec<(Uid,Fp)>>,
    charged: std::collections::BTreeSet<Uid>,
    pub(super) modes: std::collections::BTreeMap<Uid, super::healing_modes::State>,
    pub(super) mode_uses: std::collections::BTreeMap<usize, u32>,
    pub(super) bubbles: std::collections::BTreeMap<Uid, super::healing_modes::Bubble>,
    pub(super) zones: Vec<super::healing_special::Zone>,
}
struct ChannelState {
    plan: Arc<crate::healing_channel::Plan>,
    next: Fp,
    start: Fp,
    cost_given: i64,
    auras: Vec<u32>,
}

impl<S: Sink> Battle<S> {
    pub(super) fn healing_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let s = self.skill_state(owner)?;
        self.ops[s.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .healing
            .clone()
    }
    pub(super) fn healing_targets(&self, owner: Uid, plan: &Plan) -> Vec<Uid> {
        if plan.self_max_hp {
            return vec![owner];
        }
        let u = owner as usize;
        let Some(op) = self.world.op[u].as_ref() else {
            return vec![];
        };
        let range = self.ops[op.template as usize].skill_range.as_ref();
        let mut found: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&target| {
                let t = target as usize;
                if !self.world.alive[t]
                    || self.world.side[t] != self.world.side[u]
                    // [STUB wanqin_s_2] "每秒治疗周围友方干员" excludes
                    // summons, including the last pulse at channel completion.
                    // Native Character also covers token actors; their actual
                    // host link distinguishes them from deployable operators.
                    || (plan.channel.as_ref().is_some_and(|p| p.operators_only)
                        && (!self.world.unit_meta[t].actual_character
                            || self.world.unit_meta[t].token_host.is_some()))
                    || self.world.abnormal[t] & crate::buff::ABN_ALLY_TARGET_FREE != 0
                    || (!plan.allow_heal_free
                        && self.world.abnormal[t] & crate::buff::ABN_HEAL_FREE != 0)
                    || (!plan.include_full
                        && self.world.hp[t] >= self.world.stats[t].max_hp
                        && !(plan.elemental_first && self.healing_element_total(target) > Fp::ZERO))
                    || (plan.below_half
                        && self.world.hp[t].mul(Fp::from_int(2)) >= self.world.stats[t].max_hp)
                {
                    return false;
                }
                let cell = World::cell_of(self.world.pos[t]);
                if let Some(range) = range {
                    // Skill-table x-* ranges are centred on the caster; directional
                    // ranges use the same rotation as the ordinary range host.
                    range.iter().any(|&(row, col)| {
                        let (dr, dc) = crate::systems::deploy::rotate(row, col, op.range_dir);
                        cell.row == op.tile.row + dr && cell.col == op.tile.col + dc
                    })
                } else {
                    if cell.row < 0
                        || cell.col < 0
                        || cell.row >= self.level.height
                        || cell.col >= self.level.width
                    {
                        return false;
                    }
                    let bit = (cell.row * self.level.width + cell.col) as usize;
                    op.range_bits
                        .get(bit / 64)
                        .is_some_and(|bits| bits & (1u64 << (bit % 64)) != 0)
                }
            })
            .collect();
        // Assumption where the prose does not rank targets: lowest HP ratio,
        // then registration UID, matching the existing ordinary heal selector.
        found.sort_by_key(|&t| {
            (
                self.passive_talent_heal_preference(owner,t),
                plan.abnormal_first && self.world.abnormal[t as usize] == 0,
                if plan.elemental_first {
                    -self.healing_element_total(t)
                } else {
                    Fp::ZERO
                },
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                t,
            )
        });
        let target_cap=self.equipment_talent_heal_targets(owner,plan.targets);
        if plan.chain {
            // Assumption for the unstated jump distance: 1.7 tiles;
            // the chain-healer trait supplies the 25% per-link reduction.
            let Some(&first) = found.first() else {
                return vec![];
            };
            let mut chain = vec![first];
            while chain.len() < target_cap {
                let last = *chain.last().unwrap();
                let next = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.world.side[t as usize] == self.world.side[u]
                            && !chain.contains(&t)
                            && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                            && self.world.abnormal[t as usize]
                                & (crate::buff::ABN_HEAL_FREE | crate::buff::ABN_ALLY_TARGET_FREE)
                                == 0
                            && crate::route::distance(
                                self.world.pos[t as usize],
                                self.world.pos[last as usize],
                            ) <= Fp::from_data(1.7)
                    })
                    .min_by_key(|&t| {
                        (
                            self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                            t,
                        )
                    });
                if let Some(next) = next {
                    chain.push(next);
                } else {
                    break;
                }
            }
            return chain;
        }
        found.truncate(target_cap);
        found
    }
    pub(crate) fn healing_skill_ready(&self, owner: Uid) -> bool {
        let Some(plan) = self.healing_plan(owner) else {
            return true;
        };
        if plan.mode.is_some() {
            return self.healing_mode_ready(owner);
        }
        if plan.special.is_some() {
            return self.healing_special_ready(owner);
        }
        if plan.trigger == Trigger::NextHeal {
            if self.world.op_cast[owner as usize].is_some() {
                return false;
            }
            if !self.normal_attack_ready(owner, false, false) {
                return false;
            }
        }
        plan.channel.is_some() || !self.healing_targets(owner, &plan).is_empty()
    }
    pub(crate) fn prepare_healing_skill(&mut self, owner: Uid) {
        let Some(s) = self.skill_state(owner) else {
            return;
        };
        let Some(plan) = self.healing_plan(owner) else {
            return;
        };
        if plan.charged_cleanse {
            let cost = self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
            if s.sp + cost.mul(Fp::from_int(i64::from(s.charges))) >= cost.mul(Fp::from_int(2)) {
                self.healing_runtime.charged.insert(owner);
            } else {
                self.healing_runtime.charged.remove(&owner);
            }
        }
    }
    pub(crate) fn healing_spends_all_sp(&self, owner: Uid) -> bool {
        self.healing_plan(owner).is_some_and(|p| p.charged_cleanse)
    }
    pub(crate) fn cast_healing_skill(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(plan) = self.healing_plan(owner) else {
            return false;
        };
        if plan.mode.is_some() {
            return self.start_healing_mode(owner, spec);
        }
        if plan.special.is_some() {
            return self.cast_healing_special(owner);
        }
        let u = owner as usize;
        if let Some(channel) = &plan.channel {
            let active = self.add_buff(spec, owner, Some(owner));
            if let Some(s) = self.world.op[u].as_mut().and_then(|o| o.skill.as_mut()) {
                s.active = active;
            }
            self.world.op_cast[u] = None;
            if channel.zero_block {
                if let Some(buff) = self.healing_modifier(
                    owner,
                    owner,
                    "channel_block_zero",
                    channel.duration,
                    Attr::BlockCnt,
                    FormulaItem::FinalScaler,
                    Fp::ZERO,
                ) {
                    self.world.op[u].as_mut().unwrap().skill_buffs.push(buff);
                }
            }
            let auras = self.mode_aura_channel_sync(owner,channel.same_direction_speed,vec![]);
            self.healing_runtime.channels.insert(
                owner,
                ChannelState {
                    plan: channel.clone(),
                    next: self.play_time + channel.interval,
                    start: self.play_time,
                    cost_given: 0,
                    auras,
                },
            );
            return true;
        }
        let targets = self.healing_targets(owner, &plan);
        for (index, target) in targets.iter().copied().enumerate() {
            let base = if plan.self_max_hp {
                self.world.stats[u].max_hp
            } else {
                self.world.stats[u].atk
            };
            let mut amount = base.mul(plan.scale);
            if plan.chain {
                for _ in 0..index {
                    amount = amount.mul(Fp::from_data(0.75));
                }
            }
            if plan.scale > Fp::ZERO {
                let ignore_far=self.world.op[u].as_ref().and_then(|o|self.ops[o.template as usize].skill.as_ref()).is_some_and(|s|s.text.contains("不会因特性效果而降低"));
                if ignore_far {self.support_heal_ignoring_far(owner,target,amount);}else{self.heal(owner,target,amount);}
            }
            if plan.elemental > Fp::ZERO {
                self.healing_element(owner, target, base.mul(plan.elemental));
            }
            if let Some((scale, life)) = plan.talent_shield {
                let multiplier = plan.shield_multiplier.unwrap_or(Fp::ONE);
                let amount = base.mul(scale).mul(multiplier);
                self.grant_healing_shield(owner, target, amount, amount, life, None);
            }
            if plan.charged_cleanse && self.healing_runtime.charged.contains(&owner) {
                let flags = crate::buff::ABN_STUNNED
                    | crate::buff::ABN_FROZEN
                    | crate::buff::ABN_PALSY
                    | crate::buff::ABN_COLD
                    | crate::buff::ABN_LEVITATE;
                for buff in self.buffs.by_owner.get(target as usize).cloned().unwrap_or_default() {
                    if self.buffs.spec_of(buff).abnormal & flags != 0
                        && !self.buffs.insts[buff as usize].finished
                    {
                        self.remove_buff(buff, "charged_cleanse");
                    }
                }
            }
            if let Some(life) = plan.resistance {
                self.healing_modifier(
                    owner,
                    target,
                    "healing_resistance",
                    life,
                    Attr::OneMinusStatusResistance,
                    FormulaItem::FinalScaler,
                    Fp::from_data(0.5),
                );
            }
            if let Some((scale, life)) = plan.defense {
                self.healing_modifier(
                    owner,
                    target,
                    "healing_defense",
                    life,
                    Attr::Def,
                    FormulaItem::Multiplier,
                    scale,
                );
            }
            if let Some(hot) = &plan.hot {
                let affected = if plan.splash {
                    // Assumption: unspecified "周围" uses the neighbouring
                    // 3x3 tiles, matching the prose's adjacent allies.
                    self.live_ops
                        .iter()
                        .copied()
                        .filter(|&t| {
                            let d = World::cell_of(self.world.pos[t as usize]);
                            let c = World::cell_of(self.world.pos[target as usize]);
                            self.world.side[t as usize] == self.world.side[u]
                                && (d.row - c.row).abs() <= 1
                                && (d.col - c.col).abs() <= 1
                        })
                        .collect()
                } else {
                    vec![target]
                };
                for target in affected {
                    self.healing_runtime
                        .hots
                        .retain(|s| s.source != owner || s.target != target);
                    self.healing_runtime.hots.push(HotState {
                        source: owner,
                        target,
                        atk: base,
                        plan: hot.clone(),
                        next: self.play_time + hot.interval,
                        end: self.play_time + hot.duration,
                    });
                }
            }
        }
        if plan.trigger == Trigger::NextHeal {
            // Replacement heals consume the same authored attack cooldown.
            if let Some(a) = self.world.attack[u].as_mut() {
                a.timer.next();
            }
            // Output recovery occurs before an instantaneous replacement ends.
            // Keep BasicSkill's explicit recovery policy at that boundary.
            if self
                .skill_state(owner)
                .and_then(|s| self.ops[s.def as usize].skill.as_ref())
                .and_then(|s| s.recover_sp_when_affecting())
                == Some(true)
            {
                self.gain_sp(owner, 2);
            }
        }
        let s = self.skill_state(owner).expect("healing skill state");
        let skill_id = self.ops[s.def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        if plan.trigger == Trigger::Immediate && skill_cast_hold(&skill_id) {
            self.start_skill_cast_hold(owner);
            return true;
        }
        let me = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(me), None, || Payload::SkillEnd {
            skill_id,
            reason: "heal_complete",
        });
        self.env_skill_event(owner, false);
        true
    }

    /// P3 D15: a clip-less Heal skill keeps its cast (and the skill, with SP
    /// recovery stopped) running for m_cachedDuration. With an empty
    /// `_animKey` Unit.GetAnimationTime fails, so m_attackTime is the
    /// cooldown, which for `_timeMode` 0 is the owner's attack time
    /// (attack_timing.rs); EasyToStartAbility.OnCastStart caches it
    /// and get_postDelay waits max(0, m_cachedDuration - elapsed).
    /// The wait is an AsyncUtil.WaitForFixedSeconds(FP) coroutine (:
    /// max(1, RoundToInt(t / dt)) frames) resumed by
    /// CoroutineSimulator.SimulateTick from the next frame's
    /// snapshot, so the skill ends `frames` after the cast frame. PC rule-spec
    /// c2-ardign: skcom_heal_self 501 -> 537 and 1721 -> 1757 (1.2 s, 36).
    /// This is not the BasicSkill duration clock: that one is the skill
    /// Buff's `remaining -= dt` until <= 0 (systems/buffs.rs time_up), 20 s
    /// -> +601 frames on c2-melan.
    fn start_skill_cast_hold(&mut self, owner: Uid) {
        let a = &self.world.attrs[owner as usize];
        let time = crate::systems::scheduler::attack_interval(a.get(Attr::BaseAttackTime), a.get(Attr::AttackSpeed));
        let frames = crate::systems::scheduler::attack_interval_frames(time).max(1);
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        self.skill_cast_holds.insert(owner, (id, self.frame + frames));
        self.native_coroutines.push((id, crate::common_ability::NativeCoroutineTarget::SkillCastHold(owner)));
    }

    pub(crate) fn skill_cast_hold_tick(&mut self, id: u64, owner: Uid) {
        let Some(&(hold, end)) = self.skill_cast_holds.get(&owner) else { return };
        if hold != id { return; }
        if !self.world.alive[owner as usize] {
            self.skill_cast_holds.remove(&owner);
            return;
        }
        if self.frame < end { return; }
        self.skill_cast_holds.remove(&owner);
        let Some(s) = self.skill_state(owner) else { return };
        let skill_id = self.ops[s.def as usize].skill.as_ref().unwrap().skill_id.clone();
        let me = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(me), None, || Payload::SkillEnd {
            skill_id,
            reason: "heal_complete",
        });
        self.env_skill_event(owner, false);
    }
    pub(super) fn healing_modifier(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Fp,
        attr: Attr,
        item: FormulaItem,
        value: Fp,
    ) -> Option<u32> {
        let mut spec = BuffSpec::simple(
            key,
            SourceKind::Skill,
            Some(life),
            vec![(attr, item, value)],
        );
        // A repeated application refreshes a single nonstacking benefit.
        spec.override_type = crate::buff::OverrideType::Extend;
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source))
    }
    pub(crate) fn tick_healing_skill_hots(&mut self) {
        let expired: Vec<_> = self.healing_runtime.shields.iter()
            .filter(|(target, (_, end, _))| !self.world.alive[**target as usize] || self.play_time >= *end)
            .map(|(&target, _)| target).collect();
        for target in expired { self.clear_healing_shield(target); }
        let states = std::mem::take(&mut self.healing_runtime.hots);
        for mut state in states {
            let t = state.target as usize;
            if !self.world.alive[t] {
                continue;
            }
            while crate::nodes::Cmp::Ge.test_source(self.play_time, state.next, true)
                && state.next <= state.end
            {
                if self.world.abnormal[t] & crate::buff::ABN_HEAL_FREE == 0 {
                    let low = self.world.hp[t].mul(Fp::from_int(2)) < self.world.stats[t].max_hp;
                    let amount = state.atk.mul(if low {
                        state.plan.low_scale
                    } else {
                        state.plan.scale
                    });
                    if state.plan.element {
                        self.healing_element(state.source, state.target, amount);
                    } else {
                        self.heal(state.source, state.target, amount);
                    }
                }
                state.next += state.plan.interval;
            }
            if state.next <= state.end {
                self.healing_runtime.hots.push(state);
            }
        }
        self.tick_healing_channels();
        self.tick_healing_modes();
        self.tick_healing_zones();
    }
    fn healing_element_total(&self, target: Uid) -> Fp {
        self.world.element[target as usize]
            .bar
            .iter()
            .copied()
            .fold(Fp::ZERO, |sum, v| sum + v)
    }
    pub(super) fn healing_element(&mut self, source: Uid, target: Uid, amount: Fp) {
        // Assumption for simultaneous element types: settle the most filled
        // bar first and spend a single recovery budget across remaining bars.
        let t = target as usize;
        let mut indices: Vec<usize> = (1..6).collect();
        indices.sort_by_key(|&e| (-self.world.element[t].bar[e], e));
        let amount=amount.mul(self.small_c_element_heal_scale(source,target));
        let mut left = amount;
        for e in indices {
            let recovered = left.min(self.world.element[t].bar[e]);
            self.world.element[t].bar[e] -= recovered;
            left -= recovered;
        }
        let (s, t) = (self.world.uref(source), self.world.uref(target));
        self.emit(Kind::EpDamage, Some(s), Some(t), || {
            let mut logic = serde_json::Map::new();
            logic.insert("reason".into(), serde_json::json!("healing"));
            // The native EP ADD modifier: m_value is the whole recovery
            // (wandermedic: atk x ep_heal_ratio, 96.5 in c12-chnut), realDelta
            // what the bars actually gave back (0 on a target with no element
            // damage).
            logic.insert("raw".into(), serde_json::json!(amount.to_f64()));
            logic.insert(
                "amount".into(),
                serde_json::json!(-(amount - left).to_f64()),
            );
            Payload::Raw {
                logic,
                pre: Default::default(),
                post: Default::default(),
            }
        });
    }
    pub fn grant_healing_shield(
        &mut self,
        source: Uid,
        target: Uid,
        amount: Fp,
        cap: Fp,
        life: Fp,
        dtype: Option<crate::data::DamageType>,
    ) {
        let amount = amount.max(Fp::ZERO).min(cap.max(Fp::ZERO));
        if amount <= Fp::ZERO || life <= Fp::ZERO {
            return;
        }
        self.clear_healing_shield(target);
        self.healing_runtime.shields.insert(target, (amount, self.play_time + life, dtype));
        self.healing_runtime.shield_sources.insert(target,vec![(source,amount)]);
    }
    /// An INFINITY barrier has no expiry; the maximum timestamp is the
    /// runtime sentinel, not a finite lifetime chosen from observations.
    pub(crate) fn grant_permanent_healing_shield(&mut self,source:Uid,target:Uid,amount:Fp){
        if amount<=Fp::ZERO{return;}self.clear_healing_shield(target);
        self.healing_runtime.shields.insert(target,(amount,Fp::from_raw(i64::MAX),None));
        self.healing_runtime.shield_sources.insert(target,vec![(source,amount)]);
    }
    pub(crate) fn healing_shield_amount(&self, target: Uid) -> Option<Fp> {
        self.healing_runtime.shields.get(&target).filter(|(_,end,_)|self.play_time<*end).map(|(amount, _, _)| *amount)
    }
    pub(crate) fn clear_healing_shield(&mut self, target: Uid) {
        self.healing_runtime.shields.remove(&target);
        self.healing_runtime.shield_sources.remove(&target);
        if let Some(buff) = self.healing_runtime.shield_buffs.remove(&target) {
            self.remove_buff(buff, "healing_barrier_end");
        }
    }
    /// Attribute benefits attached to a finite barrier share its lifetime.
    pub(crate) fn link_healing_shield_buff(&mut self, target: Uid, buff: u32) {
        self.healing_runtime.shield_buffs.insert(target, buff);
    }

    pub(crate) fn stack_healing_shield(&mut self,target:Uid,amount:Fp,cap:Fp,life:Fp){self.stack_healing_shield_from(target,target,amount,cap,life);}
    pub(crate) fn stack_healing_shield_from(&mut self,source:Uid,target:Uid,amount:Fp,cap:Fp,life:Fp){
        let old=self.healing_runtime.shields.get(&target).filter(|(_,end,_)|self.play_time<*end).map_or(Fp::ZERO,|(v,_,_)|*v);
        if old>Fp::ZERO&&!self.healing_runtime.shield_sources.contains_key(&target){self.refuse(crate::backend::Mech::Component,"barrier source metadata missing".into());return;}
        let mut parts=if old>Fp::ZERO{self.healing_runtime.shield_sources.get(&target).cloned().unwrap_or_default()}else{vec![]};
        let value=(old+amount.max(Fp::ZERO)).min(cap.max(Fp::ZERO));let mut keep=old.min(value);
        for(_,v)in &mut parts{*v=(*v).min(keep);keep-=*v;}parts.retain(|(_,v)|*v>Fp::ZERO);
        let added=(value-old).max(Fp::ZERO);if added>Fp::ZERO{parts.push((source,added));}
        self.grant_healing_shield(source,target,value,cap,life,None);if value>Fp::ZERO&&life>Fp::ZERO{self.healing_runtime.shield_sources.insert(target,parts);}
    }
    pub(crate) fn healing_shield_from(&mut self,source:Uid,target:Uid)->bool{let active=self.healing_runtime.shields.get(&target).is_some_and(|(v,end,_)|*v>Fp::ZERO&&self.play_time<*end);if active&&!self.healing_runtime.shield_sources.contains_key(&target){self.refuse(crate::backend::Mech::Component,"barrier source metadata missing".into());return false;}active&&self.healing_runtime.shield_sources.get(&target).is_some_and(|parts|parts.iter().any(|(s,v)|*s==source&&*v>Fp::ZERO))}
    pub(crate) fn scale_healing_shield(&mut self,target:Uid,scale:Fp){if let Some((v,_,_))=self.healing_runtime.shields.get_mut(&target){*v=v.mul(scale);}if let Some(parts)=self.healing_runtime.shield_sources.get_mut(&target){for(_,v)in parts{*v=v.mul(scale);}}}
    pub(crate) fn absorb_healing_shield(&mut self, target: Uid, damage: Fp, damage_type: crate::data::DamageType) -> Fp {
        let Some(&(amount, end, dtype)) = self.healing_runtime.shields.get(&target) else {
            return Fp::ZERO;
        };
        if self.play_time >= end {
            self.clear_healing_shield(target);
            return Fp::ZERO;
        }
        if dtype.is_some_and(|expected| expected != damage_type) {
            return Fp::ZERO;
        }
        let absorbed = amount.min(damage.max(Fp::ZERO));
        if absorbed>Fp::ZERO {self.relic_damage_avoided(target);}
        // The text does not specify mixed-source absorption order: consume older grants first.
        if let Some(parts)=self.healing_runtime.shield_sources.get_mut(&target){let mut left=absorbed;for(_,v)in parts.iter_mut(){let used=(*v).min(left);*v-=used;left-=used;}parts.retain(|(_,v)|*v>Fp::ZERO);}

        if amount > absorbed {
            self.healing_runtime
                .shields
                .insert(target, (amount - absorbed, end, dtype));
        } else {
            self.clear_healing_shield(target);
        }
        absorbed
    }
    pub(crate) fn healing_channel_active(&self, owner: Uid) -> bool {
        self.healing_runtime.channels.contains_key(&owner)
    }
    fn tick_healing_channels(&mut self) {
        let channels = std::mem::take(&mut self.healing_runtime.channels);
        for (owner, mut state) in channels {
            if !self.world.alive[owner as usize] {
                for b in state.auras {self.remove_buff(b,"channel_owner_leave");}
                continue;
            }
            let Some(mut scope) = self.healing_plan(owner).map(|p| (*p).clone()) else {
                for b in state.auras {self.remove_buff(b,"channel_host_detached");}
                continue;
            };
            state.auras=self.mode_aura_channel_sync(owner,state.plan.same_direction_speed,std::mem::take(&mut state.auras));
            let elapsed = (self.play_time - state.start).min(state.plan.duration);
            if state.plan.cost_total > Fp::ZERO {
                let total = state
                    .plan
                    .cost_total
                    .mul(elapsed.div(state.plan.duration))
                    .floor_int();
                if total > state.cost_given {
                    let pre = self.cost;
                    self.cost =
                        (self.cost + total - state.cost_given).min(self.level.options.max_cost);
                    self.emit_cost_change(Some(owner), "healing_channel", pre, self.cost);
                    state.cost_given = total;
                }
            }
            scope.targets = state.plan.targets;
            while crate::nodes::Cmp::Ge.test_source(self.play_time, state.next, true)
                && state.next <= state.start + state.plan.duration
            {
                if state.plan.scale > Fp::ZERO {
                    for target in self.healing_targets(owner, &scope) {
                        self.heal(
                            owner,
                            target,
                            self.world.stats[owner as usize].atk.mul(state.plan.scale),
                        );
                    }
                }
                state.next += state.plan.interval;
            }
            self.healing_runtime.channels.insert(owner, state);
        }
    }
    pub(crate) fn finish_healing_channel(&mut self, owner: Uid, reason: &str) {
        let Some(mut state) = self.healing_runtime.channels.remove(&owner) else {
            return;
        };
        for buff in state.auras {
            if !self.buffs.insts[buff as usize].finished {
                self.remove_buff(buff, "channel_end");
            }
        }
        if reason != "time_up" || !self.world.alive[owner as usize] {
            return;
        }
        // A skill Buff can expire in its owner's slot in the same fixed tick
        // as the final full-second pulse. Settle that boundary before its
        // completion heal, so a ten-second cooking skill has ten pulses.
        while state.next <= state.start + state.plan.duration {
            if state.plan.scale > Fp::ZERO {
                if let Some(mut scope) = self.healing_plan(owner).map(|p| (*p).clone()) {
                    scope.targets = state.plan.targets;
                    for target in self.healing_targets(owner, &scope) {
                        self.heal(
                            owner,
                            target,
                            self.world.stats[owner as usize].atk.mul(state.plan.scale),
                        );
                    }
                }
            }
            state.next += state.plan.interval;
        }
        if state.plan.cost_total > Fp::ZERO {
            let pre = self.cost;
            self.cost = (self.cost + state.plan.cost_total.floor_int() - state.cost_given)
                .min(self.level.options.max_cost);
            if pre != self.cost {
                self.emit_cost_change(Some(owner), "healing_channel", pre, self.cost);
            }
        }
        let Some(mut scope) = self.healing_plan(owner).map(|p| (*p).clone()) else {
            return;
        };
        scope.targets = state.plan.end_targets;
        scope.include_full = state.plan.magic > Fp::ZERO;
        if state.plan.end_scale > Fp::ZERO {
            for target in self.healing_targets(owner, &scope) {
                self.heal(
                    owner,
                    target,
                    self.world.stats[owner as usize]
                        .atk
                        .mul(state.plan.end_scale),
                );
                let recipient = self.world.op[target as usize]
                    .as_ref()
                    .map(|op| &self.ops[op.template as usize].char_id);
                if state.plan.magic > Fp::ZERO
                    && recipient.is_some_and(|id| state.plan.magic_recipients.contains(id))
                {
                    self.node_modify_sp(target, state.plan.magic, false);
                }
                if !state.plan.random_buff.is_empty() {
                    // Assumption: the prose's three random outcomes are equiprobable.
                    let index =
                        (self.rng.next_f64() * state.plan.random_buff.len() as f64) as usize;
                    self.rng_rolls += 1;
                    let (attr, item, value) = state.plan.random_buff[index];
                    self.healing_modifier(
                        owner,
                        target,
                        "cooking_random_benefit",
                        state.plan.buff_duration,
                        attr,
                        item,
                        value,
                    );
                }
            }
        }
    }
    pub(crate) fn finish_literal_healing_skill(&mut self, owner: Uid, reason: &str) {
        self.finish_healing_channel(owner, reason);
        self.finish_healing_mode(owner, reason);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod talent_small_c {
 mod tests {
  use crate::{fp::Fp,data::DamageType,event::Side};
  #[test]
  fn barrier_sources_follow_cap_absorption_decay_and_expiry(){
   let d=crate::c10o_tests::data().expect("local game tables");
   let(mut b,o)=crate::c10o_tests::field(d,crate::c10o_tests::top(d,"char_123_fang",0),0);
   let other=b.world.spawn(Side::Ally,0,b.world.pos[o as usize],b.world.attrs[o as usize]);
   b.grant_healing_shield(other,o,Fp::from_int(100),Fp::from_int(100),Fp::from_int(10),None);
   assert!(!b.healing_shield_from(o,o));
   b.stack_healing_shield(o,Fp::from_int(50),Fp::from_int(150),Fp::from_int(10));
   assert!(b.healing_shield_from(o,o));assert!(b.healing_shield_from(other,o));
   assert!(b.scale_healing_shield_from(other,o,Fp::from_ratio(1,2)));assert_eq!(b.healing_shield_amount(o),Some(Fp::from_int(100)));
   assert_eq!(b.absorb_healing_shield(o,Fp::from_int(70),DamageType::True),Fp::from_int(70));
   assert!(!b.healing_shield_from(other,o));assert!(b.healing_shield_from(o,o));
   b.scale_healing_shield(o,Fp::from_ratio(1,2));assert_eq!(b.healing_shield_amount(o),Some(Fp::from_int(15)));
   b.absorb_healing_shield(o,Fp::from_int(15),DamageType::True);assert!(!b.healing_shield_from(o,o));
   b.grant_healing_shield(other,o,Fp::from_int(30),Fp::from_int(20),Fp::ONE,None);
   assert_eq!(b.healing_shield_amount(o),Some(Fp::from_int(20)));b.play_time+=Fp::from_int(2);assert!(!b.healing_shield_from(other,o));
  }
 }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn scale_healing_shield_from(&mut self,source:Uid,target:Uid,scale:Fp)->bool{
  if !self.healing_shield_from(source,target){return false;}
  let mut loss=Fp::ZERO;
  let parts=self.healing_runtime.shield_sources.get_mut(&target).expect("known shield sources");
  for(s,v)in parts.iter_mut(){if *s==source{let before=*v;*v=v.mul(scale);if *v<Fp::from_data(0.001){*v=Fp::ZERO;}loss+=before-*v;}}
  parts.retain(|(_,v)|*v>Fp::ZERO);let remains=parts.iter().any(|(s,_)|*s==source);
  let total=self.healing_runtime.shields.get_mut(&target).expect("known shield");total.0=(total.0-loss).max(Fp::ZERO);if total.0==Fp::ZERO{self.clear_healing_shield(target);}remains
 }
}

/// `data/skill_cast_hold.json` (scripts/gen_skill_cast_hold.py over the
/// rule-spec device bindings): skills whose clip-less Heal holds the cast.
pub(crate) fn skill_cast_hold(skill_id: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Table { entries: std::collections::BTreeMap<String, serde_json::Value> }
    static TABLE: std::sync::OnceLock<Table> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| serde_json::from_str(crate::rule_data_str!("skill_cast_hold.json")).expect("skill cast hold table"));
    t.entries.contains_key(skill_id) || skill_id.split_once('[').is_some_and(|(base, _)| t.entries.contains_key(base))
}
