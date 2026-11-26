//! [STUB CastSkill/ReplacementSkill] Ordinary selection, damage, cost and end paths.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind as EventKind, Payload, Sink},
    fp::Fp,
    talent_probability_cost::{Kind, Plan},
    world::Uid,
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    pub(crate) fn small_a_card_shield_stacks(&self,card:usize,owner:Option<Uid>)->u32{u32::from(self.talent_probability_cost_runtime.deck_shield.get(&card).is_some_and(|v|Some(v.0)==owner))}

    fn talent_probability_cost_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .talent_probability_cost
            .clone()
    }

    pub(crate) fn talent_probability_cost_ready(&self, owner: Uid) -> bool {
        let Some(plan) = self.talent_probability_cost_plan(owner) else {
            return true;
        };
        if plan.required_cost().is_some_and(|required| self.cost < required) {
            return false;
        }
        !plan.next_attack()
            || (self.world.op_cast[owner as usize].is_none()
                && self.normal_attack_ready(owner, false, false)
                && !self.multi_target_enemies(owner, false).is_empty())
    }

    fn talent_probability_cost_gain(&mut self, owner: Uid, amount: Fp) {
        let pre = self.cost;
        let cap = self.level.options.max_cost.max(pre);
        let delta = amount.floor_int();
        let next = (self.cost + delta).clamp(0, cap);
        self.cost = next;
        if pre != self.cost {
            self.emit_cost_change(Some(owner), "talent_probability_cost", pre, self.cost);
            if self.cost < pre {self.equipment_charge_cost_paid(owner, pre-self.cost);}
        }
    }

    /// An instant (no-duration, not next-attack) cost skill whose level
    /// declares its own `rangeId` selects its targets in that range on the
    /// cast frame ("对周围所有敌人…"); the skill never becomes the active
    /// duration skill, so the ordinary skill-range switch in
    /// `multi_target_in_range` does not apply. The attack range is restored
    /// afterwards unless the cast itself replaced it.
    pub(crate) fn cast_talent_probability_cost(&mut self, owner: Uid) -> bool {
        let range = self
            .talent_probability_cost_plan(owner)
            .filter(|p| p.instant() && !p.next_attack())
            .and_then(|_| self.world.op[owner as usize].as_ref())
            .and_then(|op| self.ops[op.template as usize].skill_range.clone());
        let Some(range) = range else {
            return self.cast_talent_probability_cost_in_range(owner);
        };
        let before = self.world.op[owner as usize].as_ref().map(|op| op.range_bits.clone());
        self.set_range_grid(owner, &range);
        let during = self.world.op[owner as usize].as_ref().map(|op| op.range_bits.clone());
        let done = self.cast_talent_probability_cost_in_range(owner);
        if let (Some(before), Some(op)) = (before, self.world.op[owner as usize].as_mut()) {
            if Some(&op.range_bits) == during.as_ref() {
                op.range_bits = before;
            }
        }
        done
    }

    fn cast_talent_probability_cost_in_range(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.talent_probability_cost_plan(owner) else {
            return false;
        };
        if plan.kind == Kind::SuccessFailureBurst {
            if self.roll(plan.value("prob")) {
                for target in self.live_ops.clone() {
                    if self.world.alive[target as usize]
                        && (target == owner || self.multi_target_in_range(owner, target))
                    {
                        self.literal_cc_status(owner, target, "stun", plan.value("failure.stun"));
                    }
                }
            } else {
                for target in self.multi_target_enemies(owner, false) {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("success.atk_scale")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    self.literal_cc_status(owner, target, "silence", plan.value("success.silence"));
                }
            }
            self.talent_probability_cost_complete(owner);
            return true;
        }
        if plan.kind == Kind::NextPhysicalDodge {
            self.talent_probability_cost_add_evade(owner, owner, plan.clone(), Fp::ONE, "PHYSICAL", None, true);
            self.talent_probability_cost_gain(owner, plan.value("cost"));
            self.talent_probability_cost_complete(owner);
            return true;
        }
        if plan.kind == Kind::RefreshReinforcementCost {
            self.talent_probability_cost_gain(owner, plan.value("cost"));
            let tokens = self.talent_probability_cost_tokens(owner);
            for token in tokens {
                let amount = self.world.stats[token as usize].max_hp;
                self.heal(owner, token, amount);
            }
            if self.talent_probability_cost_tokens(owner).is_empty() {
                self.talent_probability_cost_spawn(owner);
            }
            self.summon_gain(owner, u32::MAX);
            self.talent_probability_cost_complete(owner);
            return true;
        }
        if plan.kind == Kind::WolfStockCost {
            self.talent_probability_cost_gain(owner, plan.value("cost"));
            if self.talent_probability_cost_tokens(owner).is_empty() {
                self.talent_probability_cost_spawn(owner);
            }
            let count=self.tv_gain_wolf(owner);self.talent_probability_cost_runtime.wolf_counts.insert(owner,count);
            if let Some(token) = self.talent_probability_cost_tokens(owner).first() {
                let used = self.world.blocker[*token as usize].as_ref().map_or(0, |blocker| blocker.used);
                self.world.blocker[*token as usize] = Some(crate::world::Blocker { capacity: count as i64, used: used as i64 });
            }
            self.talent_probability_cost_complete(owner);
            return true;
        }
        if plan.kind == Kind::DeckDiscountShield {
            self.talent_probability_cost_gain(owner, plan.value("cost"));
            if let Some(order) = self.svash_deck_order(owner) {
                if let Some(eye) = order.iter().position(Option::is_none) {
                    let selected = order.iter().enumerate().filter_map(|(index, card)| card.map(|ti| (index, ti))).min_by_key(|&(index, ti)| {
                        let preferred = index > eye && matches!(self.ops[ti].profession.as_str(), "WARRIOR" | "CASTER" | "SNIPER");
                        (!preferred, index.abs_diff(eye), ti)
                    });
                    if let Some((_, ti)) = selected {
                        self.ops[ti].card_cost_delta -= plan.value("svash2_s_1[deck].cost").floor_int();
                        self.talent_probability_cost_runtime.deck_shield.insert(ti, (owner, plan.value("svash2_s_1[deck].shield")));
                    }
                }
            }
            self.talent_probability_cost_complete(owner);
            return true;
        }
        if !plan.instant() {
            return self.cast_talent_probability_cost_active(owner, plan);
        }
        let mut targets = self.multi_target_enemies(owner, false);
        if plan.next_attack() {
            targets.truncate(1);
        }
        for target in targets {
            if !self.world.alive[target as usize] {
                continue;
            }
            match plan.kind {
                Kind::CostBurst => {
                    for _ in 0..plan.count("times").max(1) {
                        self.deal_skill_damage(
                            owner,
                            target,
                            self.world.stats[owner as usize].atk.mul(plan.value("atk_scale")),
                            plan.dtype,
                            Fp::ZERO,
                            plan.value("def_penetrate"),
                        );
                    }
                    if plan.value("magic_resistance") != Fp::ZERO {
                        let spec = self.buffs.register(BuffSpec::simple(
                            "talent_probability_cost_resistance",
                            SourceKind::Skill,
                            Some(plan.value("duration")),
                            vec![(Attr::MagicResistance, FormulaItem::Multiplier, plan.value("magic_resistance"))],
                        ));
                        self.add_buff(spec, target, Some(owner));
                    }
                    if plan.value("stun") > Fp::ZERO {
                        let spec = self.stun_spec(plan.value("stun"));
                        self.add_buff(spec, target, Some(owner));
                    }
                }
                Kind::CostNext => {
                    self.deal_damage(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk.mul(plan.value("atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
                Kind::CostNextDot => {
                    let dtype = self.world.attack[owner as usize].as_ref().unwrap().damage_type;
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                    self.add_literal_area_dot(owner, target, plan.value("bleed_atk_scale"), plan.value("bleed_duration"));
                }
                Kind::CostNextExtraMagic => {
                    let dtype = self.world.attack[owner as usize].as_ref().unwrap().damage_type;
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("extra_damage_ratio")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                }
                Kind::TalentNextProbability => {
                    let triggered = !plan.talent.is_empty() && self.roll(plan.value("talent@prob"));
                    let scale = plan.value("atk_scale").mul(if triggered { plan.talent_value("atk_scale") } else { Fp::ONE });
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(scale), DamageType::Physical, Fp::ZERO, Fp::ZERO);
                    if triggered {
                        let spec = self.buffs.register(BuffSpec::simple(
                            "talent_probability_cost_talent_defdown",
                            SourceKind::Skill,
                            Some(plan.talent_value("defdown_duration")),
                            vec![(Attr::Def, FormulaItem::Multiplier, plan.talent_value("def"))],
                        ));
                        self.add_buff(spec, target, Some(owner));
                    }
                }
                _ => unreachable!("non-cost plans returned above"),
            }
        }
        if plan.next_attack() {
            if let Some(attack) = self.world.attack[owner as usize].as_mut() {
                attack.timer.next();
            }
        }
        self.talent_probability_cost_gain(owner, plan.value("cost"));
        self.talent_probability_cost_complete(owner);
        true
    }
}

struct Active {
    plan: Arc<Plan>,
    held: Vec<u32>,
    auras: std::collections::BTreeMap<Uid, u32>,
    choice: usize,
    start: Fp,
    next_cost: Fp,
    cost_given: i64,
    upgraded: bool,
    sleeping: bool,
    used: bool,
    anchor: Option<Uid>,
}

#[derive(Default)]
pub struct Runtime {
    states: std::collections::BTreeMap<Uid, Active>,
    uses: std::collections::BTreeMap<usize, usize>,
    steal_targets: std::collections::BTreeMap<(Uid, Uid), (Fp, u32)>,
    steal_owner: std::collections::BTreeMap<Uid, (Fp, u32)>,
    deck_shield: std::collections::BTreeMap<usize, (Uid, Fp)>,
    wolf_counts: std::collections::BTreeMap<Uid, u32>,
    vvana_shields: std::collections::BTreeMap<Uid, Fp>,
    vulnerable: std::collections::BTreeMap<Uid, (Fp, Fp)>,
    weaken: std::collections::BTreeMap<(Uid, Uid), u32>,
}

impl<S: Sink> Battle<S> {
    fn talent_probability_cost_complete(&mut self, owner: Uid) {
        self.env_skill_event(owner, false);
        let skill_id = self.ops[self.skill_state(owner).unwrap().def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let source = self.world.uref(owner);
        self.emit(EventKind::SkillEnd, Some(source), None, || Payload::SkillEnd {
            skill_id,
            reason: "talent_probability_cost_complete",
        });
    }

    fn talent_probability_cost_attr(
        &mut self,
        source: Uid,
        target: Uid,
        key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        if mods.is_empty() {
            return None;
        }
        let spec = self.buffs.register(BuffSpec::simple(key, SourceKind::Skill, None, mods));
        self.add_buff(spec, target, Some(source))
    }

    fn talent_probability_cost_add_evade(
        &mut self,
        source: Uid,
        target: Uid,
        _plan: Arc<Plan>,
        prob: Fp,
        mask: &'static str,
        life: Option<Fp>,
        once: bool,
    ) -> Option<u32> {
        let program = self.programs.len() as u32;
        self.programs.push(vec![(
            crate::template::Trigger::TakeDamage,
            crate::template::Node::Evade {
                mask: crate::template::DamageMask::parse(true, mask).unwrap(),
                prob,
            },
        )]);
        self.has_programs = true;
        let mut spec = BuffSpec::simple("talent_probability_cost_evade", SourceKind::Skill, life, vec![]);
        spec.effect = crate::buff::Effect::Template(program);
        spec.independent_source = true;
        if once {
            let graph = crate::nodes::Graph {
                events: vec![(crate::nodes::Ev::EvadeDamage, vec![crate::nodes::Op::FinishBuff])],
                ..Default::default()
            };
            self.graph_ev_mask |= graph.ev_mask();
            spec.graph = Some(Arc::new(graph));
        }
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(source))
    }

    fn cast_talent_probability_cost_active(&mut self, owner: Uid, plan: Arc<Plan>) -> bool {
        let Some(skill) = self.skill_state(owner) else {
            return false;
        };
        let Some(spec) = self.skill_specs[skill.def as usize] else {
            return false;
        };
        let upgraded = if matches!(plan.kind, Kind::RepeatCostDuration | Kind::RepeatTalentVolley) {
            let uses = self.talent_probability_cost_runtime.uses.entry(skill.def as usize).or_default();
            *uses += 1;
            *uses > 1
        } else {
            false
        };
        let active = self.add_buff(spec, owner, Some(owner));
        if upgraded {
            if let Some(id) = active {
                self.buffs.insts[id as usize].remaining = if plan.kind == Kind::RepeatTalentVolley {
                    Some(plan.value("enhance_duration"))
                } else {
                    None
                };
            }
        }
        if let Some(mut state) = self.skill_state(owner) {
            state.active = active;
            self.set_skill_state(owner, state);
        }
        self.skill_active_since.insert(owner, self.frame);
        self.world.op_cast[owner as usize] = None;
        self.rebuild_range(owner);
        let choice = if plan.kind == Kind::RandomStance {
            self.roll_index(3)
        } else if plan.kind == Kind::EquipmentAdapt {
            self.equipment_charge_layers(owner).map_or(skill.charges as usize + 1,|n|n as usize)
        } else {
            0
        };
        let now = self.play_time;
        let mut state = Active {
            plan: plan.clone(),
            held: vec![],
            auras: Default::default(),
            choice,
            start: now,
            next_cost: now + if plan.kind == Kind::TacticalSleepCost { Fp::ONE } else { plan.value("buildr_s_2[b].interval") },
            cost_given: 0,
            upgraded,
            sleeping: false,
            used: false,
            anchor: None,
        };
        let mut attrs = Vec::new();
        match plan.kind {
            Kind::CriticalInfinite | Kind::AllyMagicEvade | Kind::DeathHealEvade => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
            }
            Kind::RootProbability | Kind::ToggleBlockedEvade | Kind::StealDefenseCost => {
                attrs.push((Attr::AttackSpeed, FormulaItem::Addition, plan.value("attack_speed")));
            }
            Kind::RandomStance => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
                if choice == 1 {
                    attrs.push((Attr::AttackSpeed, FormulaItem::Addition, plan.value("attack_speed")));
                } else if choice == 2 {
                    attrs.push((Attr::BlockCnt, FormulaItem::Addition, plan.value("block_cnt")));
                }
            }
            Kind::RepeatCostDuration => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
                attrs.push((Attr::Def, FormulaItem::Multiplier, plan.value("def")));
            }
            Kind::EquipmentCombo => {
                attrs.push((Attr::BaseAttackTime, FormulaItem::Addition, plan.value("base_attack_time")));
            }
            Kind::EquipmentAdapt => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
                attrs.push((Attr::Def, FormulaItem::Multiplier, plan.value("def")));
            }
            Kind::EquipmentExtend | Kind::CopyAttackMode | Kind::CopyControlMode => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
            }
            Kind::TalentAuraHitrate => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("acsupo_s_3.atk")));
                attrs.push((Attr::AttackSpeed, FormulaItem::Addition, plan.talent_value("attack_speed").mul(plan.value("talent_scale"))));
            }
            Kind::RootDotTalent => {
                attrs.push((Attr::BaseAttackTime, FormulaItem::FinalScaler, plan.value("base_attack_time")));
            }
            Kind::ShieldResetTalent | Kind::LethalProtectTalent | Kind::SleepCascadeTalent => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
            }
            Kind::RepeatTalentVolley => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
                attrs.push((Attr::Def, FormulaItem::Multiplier, plan.value("def")));
                attrs.push((Attr::MagicResistance, FormulaItem::Addition, plan.value("magic_resistance")));
                attrs.push((Attr::BaseAttackTime, FormulaItem::Addition, plan.value("base_attack_time")));
                if upgraded {
                    attrs.push((Attr::AbilityRangeForwardExtend, FormulaItem::Addition, Fp::from_int(2)));
                }
            }
            Kind::BatteryTalent => {
                attrs.push((Attr::Atk, FormulaItem::Multiplier, plan.value("atk")));
                attrs.push((Attr::BaseAttackTime, FormulaItem::Addition, plan.value("base_attack_time")));
            }
            _ => {}
        }
        if let Some(id) = self.talent_probability_cost_attr(owner, owner, "talent_probability_cost_attributes", attrs) {
            state.held.push(id);
        }
        let evade = match plan.kind {
            Kind::ToggleBlockedEvade | Kind::DeathHealEvade => Some((plan.value("prob"), "PHYSICAL")),
            Kind::RandomStance if choice == 2 => Some((plan.value("prob"), "PHYSICAL")),
            _ => None,
        };
        if let Some((prob, mask)) = evade {
            if let Some(id) = self.talent_probability_cost_add_evade(owner, owner, plan.clone(), prob, mask, None, false) {
                state.held.push(id);
            }
        }
        match plan.kind {
            Kind::TacticalSleepCost => {
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if let Some(token) = self.talent_probability_cost_spawn(owner) {
                    let mut spec = BuffSpec::simple("talent_probability_cost_beast_sleep", SourceKind::Skill, Some(plan.duration), vec![]);
                    spec.abnormal = crate::buff::ABN_STUNNED | crate::buff::ABN_DISABLE_COMBAT;
                    spec.native_abnormal_flags = Ok(1 | (1i64 << 20)); // [STUB TacticalPoint] 战术装备休眠，停止作战。
                    let spec = self.buffs.register(spec);
                    if let Some(id) = self.add_buff(spec, token, Some(owner)) {
                        state.held.push(id);
                        state.sleeping = true;
                    }
                }
            }
            Kind::TacticalSleepBurst => {
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if self.talent_probability_cost_tokens(owner).is_empty() {
                    self.talent_probability_cost_spawn(owner);
                }
                let center = self.talent_probability_cost_center(owner);
                for target in self.live_hostiles() {
                    let pos = self.world.pos[target as usize];
                    if self.world.alive[target as usize]
                        && !self.world.enemy[target as usize].is_some_and(|enemy| enemy.flying)
                        && (pos.0 - center.0).mul(pos.0 - center.0) + (pos.1 - center.1).mul(pos.1 - center.1) <= Fp::from_data(2.25)
                    {
                        self.literal_cc_status(owner, target, "sleep", plan.value("blkngt_s_2.duration"));
                    }
                }
            }
            Kind::CrabCostAura => {
                let origin = self.world.op[owner as usize].as_ref().unwrap().tile;
                for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                    self.talent_probability_cost_spawn_at(owner, crate::data::Cell { row: origin.row + dr, col: origin.col + dc });
                }
            }
            Kind::WolfNextCost => {
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if self.talent_probability_cost_tokens(owner).is_empty() {
                    self.talent_probability_cost_spawn(owner);
                }
                let count = *self.talent_probability_cost_runtime.wolf_counts.entry(owner).or_insert(2);
                for token in self.talent_probability_cost_tokens(owner) {
                    let used = self.world.blocker[token as usize].as_ref().map_or(0, |blocker| blocker.used);
                    self.world.blocker[token as usize] = Some(crate::world::Blocker { capacity: count as i64, used: used as i64 });
                    let amount = self.world.stats[token as usize].max_hp.mul(plan.value("vigil_wolf_s_2.hp_ratio"));
                    self.heal(owner, token, amount);
                }
            }
            Kind::RallyCompoundCost => {
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if self.talent_probability_cost_tokens(owner).is_empty() {
                    self.talent_probability_cost_spawn(owner);
                }
                if let Some(id) = self.talent_probability_cost_attr(owner, owner, "talent_probability_cost_rally_attributes", vec![
                    (Attr::Atk, FormulaItem::Multiplier, plan.value("atk")),
                    (Attr::Def, FormulaItem::Multiplier, plan.value("def")),
                    (Attr::BlockCnt, FormulaItem::Addition, plan.value("block_cnt")),
                ]) {
                    state.held.push(id);
                }
            }
            Kind::EquipmentCombo | Kind::EquipmentAdapt | Kind::EquipmentExtend => {
                self.talent_probability_cost_gain(owner, -plan.value("cost"));
            }
            Kind::CopyAttackMode | Kind::CopyControlMode => {
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if self.talent_probability_cost_tokens(owner).is_empty() {
                    self.talent_probability_cost_spawn(owner);
                }
                for token in self.talent_probability_cost_tokens(owner) {
                    let melee = self.world.op[token as usize].as_ref().is_some_and(|op| op.melee);
                    state.choice = usize::from(melee);
                    if let Some(id) = self.talent_probability_cost_attr(owner, token, "talent_probability_cost_copy_attributes", vec![(Attr::Atk, FormulaItem::Multiplier, plan.value("atk"))]) {
                        state.held.push(id);
                    }
                    if plan.kind == Kind::CopyAttackMode && melee {
                        if let Some(id) = self.talent_probability_cost_attr(owner, token, "talent_probability_cost_copy_regen", vec![(Attr::HpRecoveryPerSecByMaxHpRatio, FormulaItem::Multiplier, plan.value("hp_recovery_per_sec_by_max_hp_ratio"))]) {
                            state.held.push(id);
                        }
                        let program = self.programs.len() as u32;
                        self.programs.push(vec![(
                            crate::template::Trigger::TakeDamage,
                            crate::template::Node::DamageScale {
                                mask: crate::template::DamageMask::ALL,
                                scale: Fp::ONE - plan.value("damage_resistance"),
                            },
                        )]);
                        self.has_programs = true;
                        let mut spec = BuffSpec::simple("talent_probability_cost_copy_protect", SourceKind::Skill, None, vec![]);
                        spec.effect = crate::buff::Effect::Template(program);
                        let spec = self.buffs.register(spec);
                        if let Some(id) = self.add_buff(spec, token, Some(owner)) {
                            state.held.push(id);
                        }
                    }
                    if plan.kind == Kind::CopyControlMode {
                        if melee {
                            state.next_cost = now + plan.value("mlyss_s_3[token_melee_trigger].interval");
                        } else {
                            let amount = self.world.stats[token as usize].max_hp;
                            self.heal(owner, token, amount);
                            if let Some(attack) = self.world.attack[token as usize].as_mut() {
                                attack.timer.remaining = Fp::ZERO;
                            }
                        }
                    }
                }
            }
            Kind::TalentAuraHitrate => {}
            Kind::RootDotTalent => {
                state.next_cost = now + plan.value("indigo_s_2[damage].interval");
            }
            Kind::RegenTalent | Kind::ProtectHealTalent => {
                state.next_cost = now + Fp::ONE;
            }
            Kind::ShieldResetTalent => {
                state.sleeping = true;
            }
            Kind::JumpHealTalent => {}
            Kind::SleepCascadeTalent => {
                let anchor = self.live_ops.iter().copied().filter(|&target| {
                    target != owner && self.world.alive[target as usize] && self.multi_target_in_range(owner, target)
                }).min_by_key(|&target| {
                    let hp = self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp);
                    (hp, target)
                });
                state.anchor = anchor;
                if let Some(id) = self.literal_cc_status(owner, owner, "sleep", plan.duration) {
                    state.held.push(id);
                }
                if let Some(anchor) = anchor {
                    if let Some(id) = self.literal_cc_status(owner, anchor, "sleep", plan.duration) {
                        state.held.push(id);
                    }
                }
            }
            _ => {}
        }
        if let Some(active)=active {
            self.equipment_charge_open(owner,active);
            if plan.kind==Kind::EquipmentCombo {state.choice=self.equipment_charge_combo_first(owner,state.choice);}
        }
        self.talent_probability_cost_runtime.states.insert(owner, state);
        if plan.kind == Kind::BatteryTalent {
            self.talent_probability_cost_refresh_batteries(owner, plan.value("talent_scale"));
        }
        if plan.kind == Kind::RepeatCostDuration {
            self.talent_probability_cost_gain(owner, plan.value("cost"));
        }
        self.talent_probability_cost_update_aura(owner);
        true
    }

    fn talent_probability_cost_update_aura(&mut self, owner: Uid) {
        let Some(mut state) = self.talent_probability_cost_runtime.states.remove(&owner) else {
            return;
        };
        if !matches!(state.plan.kind, Kind::AllyMagicEvade | Kind::AllyPhysicalEvade | Kind::PioneerCostAura | Kind::CrabCostAura | Kind::RallyCompoundCost | Kind::TalentAuraHitrate) {
            self.talent_probability_cost_runtime.states.insert(owner, state);
            return;
        }
        let desired: Vec<Uid> = self.live_ops.iter().copied().filter(|&target| {
            if !self.world.alive[target as usize] {
                return false;
            }
            if matches!(state.plan.kind, Kind::CrabCostAura | Kind::RallyCompoundCost) {
                self.world.unit_meta[target as usize].token_host == Some(owner)
            } else if state.plan.kind == Kind::PioneerCostAura {
                self.world.op[target as usize].as_ref().is_some_and(|op| self.ops[op.template as usize].profession == "PIONEER")
            } else if state.plan.kind == Kind::TalentAuraHitrate {
                target != owner && self.world.op[target as usize].as_ref().is_some_and(|ally| {
                    let source = &self.world.op[owner as usize].as_ref().unwrap();
                    (source.tile.row - ally.tile.row).abs() + (source.tile.col - ally.tile.col).abs() == 1
                })
            } else {
                target == owner || self.multi_target_in_range(owner, target)
            }
        }).collect();
        let stale: Vec<Uid> = state.auras.keys().copied().filter(|target| !desired.contains(target)).collect();
        for target in stale {
            if let Some(id) = state.auras.remove(&target) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_aura_leave");
                }
            }
        }
        for target in desired {
            if state.auras.contains_key(&target) {
                continue;
            }
            let evade = match state.plan.kind {
                Kind::AllyMagicEvade => Some("MAGICAL"),
                Kind::AllyPhysicalEvade => Some("PHYSICAL"),
                _ => None,
            };
            let effect = evade.map(|mask| {
                let program = self.programs.len() as u32;
                self.programs.push(vec![(
                    crate::template::Trigger::TakeDamage,
                    crate::template::Node::Evade {
                        mask: crate::template::DamageMask::parse(true, mask).unwrap(),
                        prob: state.plan.value("prob"),
                    },
                )]);
                self.has_programs = true;
                crate::buff::Effect::Template(program)
            });
            let mods = match state.plan.kind {
                Kind::AllyMagicEvade => vec![(Attr::MagicResistance, FormulaItem::Multiplier, state.plan.value("magic_resistance"))],
                Kind::PioneerCostAura => vec![
                    (Attr::Atk, FormulaItem::Multiplier, state.plan.value("atk")),
                    (Attr::Def, FormulaItem::Multiplier, state.plan.value("def")),
                ],
                Kind::CrabCostAura => vec![(Attr::Def, FormulaItem::Multiplier, state.plan.value("attack@def"))],
                Kind::RallyCompoundCost => vec![
                    (Attr::Def, FormulaItem::Multiplier, state.plan.value("def")),
                    (Attr::BlockCnt, FormulaItem::Addition, state.plan.value("block_cnt")),
                ],
                Kind::TalentAuraHitrate => vec![(Attr::AttackSpeed, FormulaItem::Addition, state.plan.talent_value("acsupo_t_1[ally].attack_speed").mul(state.plan.value("talent_scale")))],
                _ => vec![],
            };
            let mut spec = BuffSpec::simple("talent_probability_cost_aura", SourceKind::Skill, None, mods);
            if let Some(effect) = effect {
                spec.effect = effect;
            }
            spec.independent_source = true;
            let spec = self.buffs.register(spec);
            if let Some(id) = self.add_buff(spec, target, Some(owner)) {
                state.auras.insert(target, id);
            }
        }
        self.talent_probability_cost_runtime.states.insert(owner, state);
    }

    fn talent_probability_cost_update_weaken(&mut self, owner: Uid) {
        let Some(plan) = self.talent_probability_cost_runtime.states.get(&owner).map(|state| state.plan.clone()).filter(|plan| plan.kind == Kind::TalentAuraHitrate) else {
            return;
        };
        let desired = self.multi_target_enemies(owner, false);
        let stale: Vec<_> = self.talent_probability_cost_runtime.weaken.keys().copied().filter(|(source, target)| *source == owner && !desired.contains(target)).collect();
        for key in stale {
            if let Some(id) = self.talent_probability_cost_runtime.weaken.remove(&key) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_weaken_leave");
                }
            }
            self.talent_probability_cost_runtime.vulnerable.remove(&key.1);
        }
        for target in desired {
            self.talent_probability_cost_runtime.vulnerable.insert(target, (plan.value("damage_scale"), self.play_time + plan.duration));
            if self.talent_probability_cost_runtime.weaken.contains_key(&(owner, target)) {
                continue;
            }
            if let Some(id) = self.talent_probability_cost_attr(owner, target, "talent_probability_cost_weaken", vec![(Attr::Atk, FormulaItem::Multiplier, plan.value("atk") - Fp::ONE)]) {
                self.talent_probability_cost_runtime.weaken.insert((owner, target), id);
            }
        }
    }

    fn talent_probability_cost_update_protection(&mut self, owner: Uid) {
        let Some(mut state) = self.talent_probability_cost_runtime.states.remove(&owner) else {
            return;
        };
        if !matches!(state.plan.kind, Kind::LethalProtectTalent | Kind::ProtectHealTalent) {
            self.talent_probability_cost_runtime.states.insert(owner, state);
            return;
        }
        let desired: Vec<Uid> = self.live_ops.iter().copied().filter(|&target| {
            self.world.alive[target as usize] && (target == owner || self.multi_target_in_range(owner, target))
        }).collect();
        let stale: Vec<Uid> = state.auras.keys().copied().filter(|target| !desired.contains(target)).collect();
        for target in stale {
            if let Some(id) = state.auras.remove(&target) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_aura_leave");
                }
            }
        }
        for target in desired {
            let hp_ratio = self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp);
            let scale = match state.plan.kind {
                Kind::LethalProtectTalent => {
                    let base = state.plan.talent_value("damage_resistance_base").mul(state.plan.value("talent_scale"));
                    let maximum = state.plan.talent_value("damage_resistance_max").mul(state.plan.value("talent_scale"));
                    let missing = (Fp::ONE - hp_ratio).div(Fp::ONE - state.plan.talent_value("min_hp_ratio")).clamp(Fp::ZERO, Fp::ONE);
                    Fp::ONE - base - (maximum - base).mul(missing)
                }
                Kind::ProtectHealTalent => {
                    if hp_ratio < state.plan.value("talent@hp_ratio") {
                        Fp::ONE - state.plan.talent_value("damage_resistance").mul(state.plan.value("talent_scale"))
                    } else {
                        Fp::ONE
                    }
                }
                _ => Fp::ONE,
            };
            if let Some(id) = state.auras.get(&target).copied().filter(|id| !self.buffs.insts[*id as usize].finished) {
                let inst = self.buffs.insts[id as usize];
                if let crate::buff::Effect::Template(p) = self.buffs.specs[inst.spec as usize].effect {
                    for (_, node) in &mut self.programs[p as usize] {
                        if let crate::template::Node::DamageScale { scale: current, .. } = node {
                            *current = scale;
                        }
                    }
                }
                continue;
            }
            let program = self.programs.len() as u32;
            self.programs.push(vec![(crate::template::Trigger::TakeDamage, crate::template::Node::DamageScale { mask: crate::template::DamageMask(3), scale })]);
            self.has_programs = true;
            let mut spec = BuffSpec::simple("talent_probability_cost_protection", SourceKind::Skill, None, vec![]);
            spec.effect = crate::buff::Effect::Template(program);
            spec.independent_source = true;
            let spec = self.buffs.register(spec);
            if let Some(id) = self.add_buff(spec, target, Some(owner)) {
                state.auras.insert(target, id);
            }
        }
        self.talent_probability_cost_runtime.states.insert(owner, state);
    }

    pub(crate) fn tick_talent_probability_cost(&mut self) {
        let owners: Vec<Uid> = self.talent_probability_cost_runtime.states.keys().copied().collect();
        for owner in owners {
            self.talent_probability_cost_update_aura(owner);
            self.talent_probability_cost_update_weaken(owner);
            self.talent_probability_cost_update_protection(owner);
            let Some(mut state) = self.talent_probability_cost_runtime.states.remove(&owner) else {
                continue;
            };
            if state.plan.kind == Kind::RepeatCostDuration && state.upgraded {
                while self.play_time >= state.next_cost {
                    self.talent_probability_cost_gain(owner, state.plan.value("buildr_s_2[b].cost"));
                    state.next_cost += state.plan.value("buildr_s_2[b].interval");
                }
            }
            let total_key = match state.plan.kind {
                Kind::PioneerCostAura | Kind::CrabCostAura => Some("value"),
                Kind::RallyCompoundCost => Some("cost_period"),
                _ => None,
            };
            if let Some(key) = total_key.filter(|_| state.plan.duration > Fp::ZERO) {
                let total = (self.play_time - state.start).mul(state.plan.value(key)).div(state.plan.duration).floor_int();
                if total > state.cost_given {
                    self.talent_probability_cost_gain(owner, Fp::from_int(total - state.cost_given));
                    state.cost_given = total;
                }
            }
            if state.plan.kind == Kind::TacticalSleepCost && state.sleeping {
                while self.play_time >= state.next_cost {
                    for token in self.talent_probability_cost_tokens(owner) {
                        let amount = self.world.stats[token as usize].max_hp.mul(state.plan.value("hp_recovery_per_sec_by_max_hp_ratio"));
                        self.heal(owner, token, amount);
                    }
                    state.next_cost += Fp::ONE;
                }
            }
            if state.plan.kind == Kind::CopyControlMode && state.choice == 1 {
                while self.play_time >= state.next_cost {
                    for token in self.talent_probability_cost_tokens(owner) {
                        let center = self.world.pos[token as usize];
                        for target in self.live_hostiles() {
                            let pos = self.world.pos[target as usize];
                            if self.world.alive[target as usize]
                                && (pos.0 - center.0).mul(pos.0 - center.0) + (pos.1 - center.1).mul(pos.1 - center.1) <= Fp::from_data(2.25)
                            {
                                self.literal_cc_shift(token, target, Fp::ZERO, false);
                                if self.world.blocked_by[target as usize] == Some(token) {
                                    self.literal_cc_status(token, target, "stun", Fp::from_int(2));
                                }
                            }
                        }
                    }
                    state.next_cost += state.plan.value("mlyss_s_3[token_melee_trigger].interval");
                }
            }
            if state.plan.kind == Kind::ShieldResetTalent && !state.sleeping && self.play_time >= state.next_cost {
                state.sleeping = true;
            }
            if state.plan.kind == Kind::RegenTalent && self.play_time >= state.next_cost {
                let alone = !self.live_ops.iter().any(|&target| {
                    if target == owner || !self.world.alive[target as usize] {
                        return false;
                    }
                    let a = self.world.pos[owner as usize];
                    let b = self.world.pos[target as usize];
                    (a.0 - b.0).mul(a.0 - b.0) + (a.1 - b.1).mul(a.1 - b.1) <= Fp::from_data(2.25)
                });
                let key = if alone { "kirara_t_2.hp_recovery_per_sec_by_max_hp_ratio" } else { "hp_recovery_per_sec_by_max_hp_ratio" };
                let amount = self.world.stats[owner as usize].max_hp.mul(state.plan.talent_value(key).mul(state.plan.value("talent_scale")));
                self.heal(owner, owner, amount);
                for target in self.multi_target_enemies(owner, false) {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(state.plan.value("attack@atk_scale")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                }
                state.next_cost += state.plan.value("attack@duration");
            }
            if state.plan.kind == Kind::RootDotTalent && self.play_time >= state.next_cost {
                for target in self.multi_target_enemies(owner, false) {
                    if self.world.abnormal[target as usize] & crate::buff::ABN_UNMOVABLE != 0 {
                        self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(state.plan.value("indigo_s_2[damage].atk_scale")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
                state.next_cost += state.plan.value("indigo_s_2[damage].interval");
            }
            if state.plan.kind == Kind::ProtectHealTalent && !self.support_kind(owner,crate::trait_support::Kind::Bard) && self.play_time >= state.next_cost {
                for target in self.live_ops.clone() {
                    if self.world.alive[target as usize] && (target == owner || self.multi_target_in_range(owner, target)) {
                        let amount = self.world.stats[owner as usize].atk.mul(state.plan.value("attack@atk_to_hp_recovery_ratio"));
                        self.heal(owner, target, amount);
                    }
                }
                state.next_cost += Fp::ONE;
            }
            if state.plan.kind == Kind::SleepCascadeTalent && self.play_time >= state.next_cost {
                for target in self.live_hostiles() {
                    // 假设：文字未列出“周围”的网格，按自身与目标周围八格。
                    let a = self.world.pos[owner as usize];
                    let b = self.world.pos[target as usize];
                    let in_owner_range = (a.0 - b.0).mul(a.0 - b.0) + (a.1 - b.1).mul(a.1 - b.1) <= Fp::from_data(2.25);
                    let in_anchor_range = state.anchor.is_some_and(|anchor| {
                        let a = self.world.pos[anchor as usize];
                        let b = self.world.pos[target as usize];
                        (a.0 - b.0).mul(a.0 - b.0) + (a.1 - b.1).mul(a.1 - b.1) <= Fp::from_data(2.25)
                    });
                    if self.world.alive[target as usize] && (in_owner_range || in_anchor_range) {
                        if let Some(id) = self.literal_cc_status(owner, target, "sleep", Fp::ONE) {
                            state.held.retain(|id| !self.buffs.insts[*id as usize].finished);
                            if !state.held.contains(&id) { state.held.push(id); }
                        }
                    }
                    // [STUB GlobalAuraAbility] The ordinary global talent applies the
                    // scaled sleeping-target damage, including targets outside these circles.
                }
                state.next_cost += Fp::ONE;
            }
            let sleep_done = state.plan.kind == Kind::TacticalSleepBurst
                && self.play_time - state.start >= state.plan.value("blkngt_s_2.duration");
            self.talent_probability_cost_runtime.states.insert(owner, state);
            if sleep_done {
                if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                    self.remove_buff(active, "time_up");
                }
            }
        }
    }

    pub(crate) fn finish_talent_probability_cost(&mut self, owner: Uid, why: &str) {
        let Some(state) = self.talent_probability_cost_runtime.states.remove(&owner) else {
            return;
        };
        let total_key = match state.plan.kind {
            Kind::PioneerCostAura | Kind::CrabCostAura => Some("value"),
            Kind::RallyCompoundCost => Some("cost_period"),
            _ => None,
        };
        if let Some(key) = total_key.filter(|_| why == "time_up") {
            let remaining = state.plan.value(key).floor_int() - state.cost_given;
            if remaining > 0 {
                self.talent_probability_cost_gain(owner, Fp::from_int(remaining));
            }
        }
        if state.plan.kind == Kind::BatteryTalent && matches!(why, "time_up" | "discard") {
            self.summon_gain(owner, state.plan.count("windft_s_2_recharge.cnt") as u32);
        }
        if state.plan.kind == Kind::BatteryTalent {
            self.talent_probability_cost_refresh_batteries(owner, Fp::ONE);
        }
        let weakened: Vec<_> = self.talent_probability_cost_runtime.weaken.keys().copied().filter(|(source, _)| *source == owner).collect();
        for key in weakened {
            if let Some(id) = self.talent_probability_cost_runtime.weaken.remove(&key) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_end");
                }
            }
            self.talent_probability_cost_runtime.vulnerable.remove(&key.1);
        }
        let stolen: Vec<_> = self.talent_probability_cost_runtime.steal_targets.keys().copied().filter(|(source, _)| *source == owner).collect();
        for key in stolen {
            if let Some((_, id)) = self.talent_probability_cost_runtime.steal_targets.remove(&key) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_steal_end");
                }
            }
        }
        if let Some((_, id)) = self.talent_probability_cost_runtime.steal_owner.remove(&owner) {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "talent_probability_cost_steal_end");
            }
        }
        for id in state.held.into_iter().chain(state.auras.into_values()) {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "talent_probability_cost_end");
            }
        }
    }

    pub(crate) fn talent_probability_cost_attack(&mut self, owner: Uid) -> bool {
        if !self.talent_probability_cost_runtime.states.contains_key(&owner) {
            let Some(host) = self.world.unit_meta[owner as usize].token_host else {
                return false;
            };
            let kind = self.talent_probability_cost_runtime.states.get(&host).map(|state| state.plan.kind);
            if matches!(kind, Some(Kind::TacticalSleepBurst | Kind::WolfNextCost | Kind::CopyAttackMode | Kind::CopyControlMode))
                || self.talent_probability_cost_runtime.wolf_counts.contains_key(&host)
            {
                return self.talent_probability_cost_token_attack(host, owner);
            }
            return false;
        }
        let Some((plan, mut choice, upgraded)) = self.talent_probability_cost_runtime.states.get(&owner).map(|state| (state.plan.clone(), state.choice, state.upgraded)) else {
            return false;
        };
        if !matches!(plan.kind, Kind::CriticalInfinite | Kind::RootProbability | Kind::RandomVolleyLevitate | Kind::ToggleBlockedEvade | Kind::RandomStance | Kind::StealDefenseCost | Kind::RallyCompoundCost | Kind::EquipmentCombo | Kind::EquipmentExtend | Kind::RootDotTalent | Kind::ShieldResetTalent | Kind::JumpHealTalent | Kind::SleepCascadeTalent | Kind::ProtectHealTalent | Kind::RepeatTalentVolley) {
            return false;
        }
        if !self.normal_attack_ready(owner, false, false) {
            self.op_cooldown_tick(owner);
            return true;
        }
        let mut targets = self.multi_target_enemies(owner, false);
        if plan.kind == Kind::ToggleBlockedEvade {
            targets.retain(|&target| self.world.blocked_by[target as usize] == Some(owner));
        }
        if plan.kind == Kind::RootDotTalent {
            targets.retain(|&target| self.world.abnormal[target as usize] & crate::buff::ABN_UNMOVABLE == 0);
        }
        if plan.kind == Kind::RallyCompoundCost {
            let tokens = self.talent_probability_cost_tokens(owner);
            for target in self.live_hostiles() {
                if !targets.contains(&target) && tokens.iter().any(|token| self.world.blocked_by[target as usize] == Some(*token)) {
                    targets.push(target);
                }
            }
            targets.truncate(plan.count("attack@max_target").max(1));
        }
        if targets.is_empty() && plan.kind != Kind::JumpHealTalent {
            self.op_cooldown_tick(owner);
            return true;
        }
        self.world.attack[owner as usize].as_mut().unwrap().timer.next();
        let dtype = self.world.attack[owner as usize].as_ref().unwrap().damage_type;
        match plan.kind {
            Kind::CriticalInfinite => {
                let scale = if self.roll(plan.value("prob")) { plan.value("atk_scale") } else { Fp::ONE };
                self.deal_damage(owner, targets[0], self.world.stats[owner as usize].atk.mul(scale), dtype, Fp::ZERO, Fp::ZERO);
            }
            Kind::RootProbability => {
                let target = targets[0];
                self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                // 假设：说明未给移速降低的独立持续时间，按1秒刷新；束缚严格取debuff。
                let spec = self.buffs.register(BuffSpec::simple(
                    "talent_probability_cost_move_slow",
                    SourceKind::Skill,
                    Some(Fp::ONE),
                    vec![(Attr::MoveSpeed, FormulaItem::Multiplier, plan.value("move_speed"))],
                ));
                self.add_buff(spec, target, Some(owner));
                if self.roll(plan.value("prob")) {
                    self.literal_cc_status(owner, target, "root", plan.value("debuff"));
                }
            }
            Kind::RandomVolleyLevitate => {
                for _ in 0..9 {
                    let available: Vec<Uid> = targets.iter().copied().filter(|&target| self.world.alive[target as usize]).collect();
                    if available.is_empty() {
                        break;
                    }
                    let target = available[self.roll_index(available.len())];
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("attack@atk_scale")), dtype, Fp::ZERO, Fp::ZERO);
                    if self.roll(plan.value("attack@prob")) {
                        self.literal_cc_status(owner, target, "levitate", plan.value("attack@levitate"));
                    }
                }
            }
            Kind::ToggleBlockedEvade => {
                for target in targets {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Kind::RandomStance => {
                let target = targets[0];
                self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                if choice == 0 && self.world.alive[target as usize] {
                    let existing = self.buffs.by_owner[target as usize].iter().copied().find(|&id| {
                        let inst = self.buffs.insts[id as usize];
                        !inst.finished
                            && inst.source == Some(owner)
                            && self.buffs.specs[inst.spec as usize].key == "talent_probability_cost_stance_slow"
                    });
                    if let Some(id) = existing {
                        self.remove_buff(id, "talent_probability_cost_stance_refresh");
                    }
                    let spec = self.buffs.register(BuffSpec::simple(
                        "talent_probability_cost_stance_slow",
                        SourceKind::Skill,
                        Some(plan.value("nothin_s_2[a][attack_speed_down].duration")),
                        vec![(Attr::AttackSpeed, FormulaItem::Addition, plan.value("nothin_s_2[a][attack_speed_down].attack_speed"))],
                    ));
                    self.add_buff(spec, target, Some(owner));
                }
            }
            Kind::StealDefenseCost => {
                let target = targets[0];
                self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                self.talent_probability_cost_gain(owner, plan.value("cost"));
                if self.world.alive[target as usize] {
                    let target_current = self.talent_probability_cost_runtime.steal_targets.get(&(owner, target)).map_or(Fp::ZERO, |(value, _)| *value);
                    let owner_current = self.talent_probability_cost_runtime.steal_owner.get(&owner).map_or(Fp::ZERO, |(value, _)| *value);
                    let owner_total = (owner_current + plan.value("def_steal")).min(plan.value("def_steal_max"));
                    let delta = owner_total - owner_current;
                    if delta > Fp::ZERO {
                        let target_total = (target_current + delta).min(plan.value("def_steal_max"));
                        if let Some((_, id)) = self.talent_probability_cost_runtime.steal_targets.remove(&(owner, target)) {
                            if !self.buffs.insts[id as usize].finished {
                                self.remove_buff(id, "talent_probability_cost_steal_refresh");
                            }
                        }
                        let target_spec = self.buffs.register(BuffSpec::simple(
                            format!("talent_probability_cost_steal_target_{}", target_total.to_f64()),
                            SourceKind::Skill,
                            None,
                            vec![(Attr::Def, FormulaItem::Addition, -target_total)],
                        ));
                        if let Some(id) = self.add_buff(target_spec, target, Some(owner)) {
                            self.talent_probability_cost_runtime.steal_targets.insert((owner, target), (target_total, id));
                        }
                        if let Some((_, id)) = self.talent_probability_cost_runtime.steal_owner.remove(&owner) {
                            if !self.buffs.insts[id as usize].finished {
                                self.remove_buff(id, "talent_probability_cost_steal_refresh");
                            }
                        }
                        let owner_spec = self.buffs.register(BuffSpec::simple(
                            format!("talent_probability_cost_steal_owner_{}", owner_total.to_f64()),
                            SourceKind::Skill,
                            None,
                            vec![(Attr::Def, FormulaItem::Addition, owner_total)],
                        ));
                        if let Some(id) = self.add_buff(owner_spec, owner, Some(owner)) {
                            self.talent_probability_cost_runtime.steal_owner.insert(owner, (owner_total, id));
                        }
                    }
                }
            }
            Kind::RallyCompoundCost => {
                for target in targets {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Kind::EquipmentCombo => {
                targets.retain(|&target| self.world.blocked_by[target as usize] == Some(owner));
                self.normal_spell_observers(owner,&targets);
                let hits = if choice == 0 { 5 } else { 10 };
                for target in targets {
                    for _ in 0..hits {
                        self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                        self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("attack@atk_magic")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
                choice ^= 1;
            }
            Kind::EquipmentExtend => {
                for target in targets.into_iter().take(3) {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Kind::RootDotTalent => {
                let target = targets[0];
                self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                if self.roll(plan.talent_value("prob").mul(plan.value("talent_scale"))) {
                    self.literal_cc_status(owner, target, "root", plan.talent_value("duration"));
                }
            }
            Kind::ShieldResetTalent => {
                // [STUB LinSkill3] 方阵术师的普通攻击命中范围内所有敌人。
                for target in targets {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Kind::JumpHealTalent => {
                let token = self.talent_probability_cost_tokens(owner).into_iter().find(|&token| self.multi_target_in_range(owner, token) && self.world.hp[token as usize] < self.world.stats[token as usize].max_hp);
                let target = match token {
                    Some(token) => Some(token),
                    None => self.select_heal_target(owner).map(|(target, _, _, _)| target),
                };
                if let Some(target) = target {
                    let amount = self.world.stats[owner as usize].atk;
                    let speed = plan.talent_second_value("attack_speed").mul(plan.value("talent_scale"));
                    let duration = plan.talent_second_value("buff_duration");
                    self.heal(owner, target, amount);
                    self.talent_probability_cost_timed_attr(owner, target, "talent_probability_cost_heal_speed", vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)], duration);
                    self.talent_probability_cost_timed_attr(owner, owner, "talent_probability_cost_heal_speed", vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)], duration);
                    if self.world.unit_meta[target as usize].token_host == Some(owner) {
                        // 跳跃没有另列范围，按普通治疗射程选择另一名受伤友军。
                        let jump = self.live_ops.iter().copied().filter(|&jump| {
                            jump != target
                                && self.world.alive[jump as usize]
                                && self.world.hp[jump as usize] < self.world.stats[jump as usize].max_hp
                                && self.world.abnormal[jump as usize] & (crate::buff::ABN_ALLY_TARGET_FREE | crate::buff::ABN_HEAL_FREE) == 0
                                && self.multi_target_in_range(owner, jump)
                        }).min_by_key(|&jump| (self.world.hp[jump as usize].div(self.world.stats[jump as usize].max_hp), jump));
                        if let Some(jump) = jump {
                            self.heal(target, jump, amount);
                            self.talent_probability_cost_timed_attr(owner, jump, "talent_probability_cost_heal_speed", vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)], duration);
                            self.talent_probability_cost_timed_attr(owner, target, "talent_probability_cost_heal_speed", vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)], duration);
                        }
                    }
                }
            }
            Kind::SleepCascadeTalent | Kind::ProtectHealTalent => {}
            Kind::RepeatTalentVolley => {
                targets.sort_by_key(|&target| (self.world.unit_meta[target as usize].category < 2, target));
                let target = targets[0];
                let hits = if upgraded { 3 } else { 2 };
                for _ in 0..hits {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                    // [STUB VvanaTalent2] 连击逐击判定；已有一层时不再生成。
                    if self.world.unit_meta[target as usize].category >= 2
                        && !self.talent_probability_cost_runtime.vvana_shields.contains_key(&owner)
                        && self.roll(plan.talent_second_value("prob").mul(plan.value("talent_scale")))
                    {
                        let amount = self.world.stats[owner as usize].max_hp;
                        self.talent_probability_cost_runtime.vvana_shields.insert(owner, amount);
                    }
                }
            }
            _ => unreachable!(),
        }
        self.gain_sp(owner, 2);
        if plan.kind == Kind::EquipmentCombo {
            if let Some(state) = self.talent_probability_cost_runtime.states.get_mut(&owner) {
                state.choice = choice;
            }
        }
        true
    }

    fn talent_probability_cost_timed_attr(&mut self, source: Uid, target: Uid, key: &'static str, mods: Vec<(Attr, FormulaItem, Fp)>, life: Fp) {
        let previous = self.buffs.by_owner[target as usize].iter().copied().find(|&id| {
            let inst = self.buffs.insts[id as usize];
            !inst.finished && inst.source == Some(source) && self.buffs.specs[inst.spec as usize].key == key
        });
        if let Some(id) = previous {
            self.remove_buff(id, "talent_probability_cost_timed_refresh");
        }
        let spec = self.buffs.register(BuffSpec::simple(key, SourceKind::Skill, Some(life), mods));
        self.add_buff(spec, target, Some(source));
    }

    pub(crate) fn talent_probability_cost_on_kill(&mut self, killer: Option<Uid>, victim: Uid) {
        let active: Vec<(Uid, Kind)> = self.talent_probability_cost_runtime.states.iter().map(|(owner, state)| (*owner, state.plan.kind)).collect();
        for (owner, kind) in active {
            match kind {
                Kind::PioneerCostAura => {
                    if killer.and_then(|uid| self.world.op[uid as usize].as_ref().map(|op| self.ops[op.template as usize].profession == "PIONEER")).unwrap_or(false) {
                        let value = self.talent_probability_cost_runtime.states.get(&owner).map_or(Fp::ONE, |state| state.plan.value("cost"));
                        self.talent_probability_cost_gain(owner, value);
                    }
                }
                Kind::DeathHealEvade => {
                    if self.world.alive[owner as usize] && self.multi_target_in_range(owner, victim) {
                        let ratio = self.talent_probability_cost_runtime.states.get(&owner).map_or(Fp::ZERO, |state| state.plan.value("hp_ratio"));
                        let amount = self.world.stats[owner as usize].max_hp.mul(ratio);
                        self.heal(owner, owner, amount);
                    }
                }
                Kind::ShieldResetTalent if killer == Some(owner) => {
                    if self.talent_probability_cost_runtime.states.get(&owner).is_some_and(|state| state.sleeping) {
                        self.talent_probability_cost_shield_explosion(owner);
                        if let Some(state) = self.talent_probability_cost_runtime.states.get_mut(&owner) {
                            state.sleeping = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn talent_probability_cost_shield_explosion(&mut self, owner: Uid) {
        let Some((scale, stun)) = self.talent_probability_cost_runtime.states.get(&owner).map(|state| (state.plan.talent_value("atk_scale"), state.plan.talent_value("stun"))) else {
            return;
        };
        let center = self.world.pos[owner as usize];
        // 先标记破碎，爆炸击倒其他敌人时不能递归引爆同一面璧。
        if let Some(state) = self.talent_probability_cost_runtime.states.get_mut(&owner) {
            state.sleeping = false;
            state.next_cost = self.play_time + state.plan.talent_value("interval");
        }
        for target in self.live_hostiles() {
            let pos = self.world.pos[target as usize];
            // [STUB LinSkill3] 技能扩大破碎范围；未列独立形状，使用技能攻击范围。
            if self.world.alive[target as usize] && (self.multi_target_in_range(owner, target) || (pos.0 - center.0).mul(pos.0 - center.0) + (pos.1 - center.1).mul(pos.1 - center.1) <= Fp::from_data(2.25)) {
                self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(scale), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                self.literal_cc_status(owner, target, "stun", stun);
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    fn talent_probability_cost_tokens(&self, owner: Uid) -> Vec<Uid> {
        let mut tokens:Vec<_>=self.live_ops.iter().copied().filter(|&token|self.world.alive[token as usize]&&self.world.unit_meta[token as usize].token_host==Some(owner)).collect();
        for a in self.passive_token_reinforcements(owner){if !tokens.contains(&a){tokens.push(a);}}tokens
    }

    fn talent_probability_cost_spawn_at(&mut self, owner: Uid, cell: crate::data::Cell) -> Option<Uid> {
        if cell.row < 0 || cell.col < 0 || cell.row >= self.level.height || cell.col >= self.level.width {
            return None;
        }
        if !self.level.tile(cell).is_some_and(|tile| tile.buildable & 1 != 0) {
            return None;
        }
        let direction = self.world.op[owner as usize].as_ref()?.range_dir;
        let plan = crate::crowd_summons::Plan::default();
        self.spawn_crowd_token(owner, cell, direction, &plan, None)
    }

    fn talent_probability_cost_spawn(&mut self, owner: Uid) -> Option<Uid> {
        if let Some(token) = self.talent_probability_cost_tokens(owner).first() {
            return Some(*token);
        }
        let origin = self.world.op[owner as usize].as_ref()?.tile;
        for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            if let Some(token) = self.talent_probability_cost_spawn_at(owner, crate::data::Cell { row: origin.row + dr, col: origin.col + dc }) {
                return Some(token);
            }
        }
        None
    }

    fn talent_probability_cost_center(&self, owner: Uid) -> (Fp, Fp) {
        self.talent_probability_cost_tokens(owner).first().map_or(self.world.pos[owner as usize], |&token| self.world.pos[token as usize])
    }

    fn talent_probability_cost_in_range(&self, owner: Uid, target: Uid) -> bool {
        // S2未列出独立网格，战术点效果范围按周围八格计算。
        let center = self.talent_probability_cost_center(owner);
        let pos = self.world.pos[target as usize];
        (pos.0 - center.0).mul(pos.0 - center.0) + (pos.1 - center.1).mul(pos.1 - center.1) <= Fp::from_data(2.25)
    }

    fn talent_probability_cost_token_attack(&mut self, host: Uid, token: Uid) -> bool {
        let plan = self.talent_probability_cost_runtime.states.get(&host).map(|state| state.plan.clone());
        let choice = self.talent_probability_cost_runtime.states.get(&host).map_or(0, |state| state.choice);
        let wolf_normal = plan.is_none() && self.talent_probability_cost_runtime.wolf_counts.contains_key(&host);
        if plan.is_none() && !wolf_normal {
            return false;
        }
        if !self.world.attack[token as usize].as_ref().is_some_and(|attack| attack.timer.is_ready()) {
            self.op_cooldown_tick(token);
            return true;
        }
        let targets = if plan.as_ref().is_some_and(|plan| plan.kind == Kind::TacticalSleepBurst) {
            self.live_hostiles().iter().copied().filter(|&target| {
                self.world.alive[target as usize]
                    && !self.world.enemy[target as usize].is_some_and(|enemy| enemy.flying)
                    && self.multi_target_in_range(token, target)
            }).collect()
        } else {
            self.multi_target_enemies(token, false)
        };
        if targets.is_empty() {
            self.op_cooldown_tick(token);
            return true;
        }
        self.world.attack[token as usize].as_mut().unwrap().timer.next();
        match plan.as_ref().map(|plan| plan.kind) {
            Some(Kind::TacticalSleepBurst) => {
                let plan = plan.unwrap();
                for target in targets {
                    let scale = if self.world.abnormal[target as usize] & crate::buff::ABN_SLEEP != 0 { plan.value("blkngt_s_2.atk_scale") } else { Fp::ONE };
                    let atk = self.world.stats[token as usize].atk.mul(scale);
                    // 文字明确要求攻击沉睡目标并提高倍率，不能用沉睡的无敌吞掉这次攻击。
                    self.node_damage(crate::systems::damage::NodePacket {
                        attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                        src: Some(token),
                        at: target,
                        dst: target,
                        atk,
                        dtype: DamageType::Magical,
                        calc: false,
                        skip: false,
                        unhurtable: false,
                        ignore_for_sp: false,
                    });
                }
            }
            Some(Kind::WolfNextCost) => {
                let plan = plan.unwrap();
                let target = targets[0];
                let hits = self.tv_token_wolf_count(token).unwrap_or_else(||self.talent_probability_cost_runtime.wolf_counts.get(&host).copied().unwrap_or(2));
                for _ in 0..hits {
                    self.deal_damage(token, target, self.world.stats[token as usize].atk.mul(plan.value("vigil_wolf_s_2.atk_scale")), DamageType::Physical, Fp::ZERO, Fp::ZERO);
                }
                if !self.world.alive[target as usize] {
                    self.talent_probability_cost_gain(host, plan.value("vigil_wolf_s_2.cost"));
                }
                if let Some(active) = self.skill_state(host).and_then(|skill| skill.active) {
                    self.remove_buff(active, "instant_complete");
                }
            }
            Some(Kind::CopyAttackMode) => {
                let dtype = self.world.attack[token as usize].as_ref().unwrap().damage_type;
                if choice == 0 {
                    for _ in 0..2 {
                        let target = targets[self.roll_index(targets.len())];
                        self.deal_damage(token, target, self.world.stats[token as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                    }
                } else {
                    self.deal_damage(token, targets[0], self.world.stats[token as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Some(Kind::CopyControlMode) => {
                let dtype = self.world.attack[token as usize].as_ref().unwrap().damage_type;
                let target = targets[0];
                self.deal_damage(token, target, self.world.stats[token as usize].atk, dtype, Fp::ZERO, Fp::ZERO);
                if choice == 0 {
                    self.literal_cc_status(token, target, "root", plan.as_ref().unwrap().value("mlyss_s_3[unmoveable].duration"));
                }
            }
            None if wolf_normal => {
                let target = targets[0];
                let hits = self.tv_token_wolf_count(token).unwrap_or(self.talent_probability_cost_runtime.wolf_counts[&host]);
                for _ in 0..hits {
                    self.deal_damage(token, target, self.world.stats[token as usize].atk, DamageType::Physical, Fp::ZERO, Fp::ZERO);
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn talent_probability_cost_on_damage(&mut self, victim: Uid, amount: Fp) {
        if amount <= Fp::ZERO {
            return;
        }
        let owners: Vec<Uid> = self.talent_probability_cost_runtime.states.keys().copied().collect();
        for owner in owners {
            if self.world.unit_meta[victim as usize].token_host != Some(owner) {
                continue;
            }
            if !self.talent_probability_cost_runtime.states.get(&owner).is_some_and(|state| state.plan.kind == Kind::TacticalSleepCost && state.sleeping) {
                continue;
            }
            let Some(mut state) = self.talent_probability_cost_runtime.states.remove(&owner) else {
                continue;
            };
            state.sleeping = false;
            for id in std::mem::take(&mut state.held) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "talent_probability_cost_beast_wake");
                }
            }
            if self.world.alive[victim as usize] {
                let spec = self.buffs.register(BuffSpec::simple(
                    "talent_probability_cost_beast_rage",
                    SourceKind::Skill,
                    Some(state.plan.value("blkngt_hypnos_s_1[rage].duration")),
                    vec![
                        (Attr::Atk, FormulaItem::Multiplier, state.plan.value("blkngt_hypnos_s_1[rage].atk")),
                        (Attr::AttackSpeed, FormulaItem::Addition, state.plan.value("blkngt_hypnos_s_1[rage].attack_speed")),
                    ],
                ));
                self.add_buff(spec, victim, Some(owner));
            }
            self.talent_probability_cost_runtime.states.insert(owner, state);
        }
    }

    pub(crate) fn talent_probability_cost_on_token_deploy(&mut self, token: Uid) {
        let Some(host) = self.world.unit_meta[token as usize].token_host else { return };
        let Some(plan) = self.talent_probability_cost_plan(host).filter(|plan| plan.kind == Kind::BatteryTalent) else { return };
        let origin = self.world.pos[token as usize];
        let target = self.live_ops.iter().copied().filter(|&target| {
            target != token
                && self.world.alive[target as usize]
                && self.world.unit_meta[target as usize].token_host.is_none()
                && self.world.op[target as usize].as_ref().is_some_and(|op| matches!(self.ops[op.template as usize].profession.as_str(), "CASTER" | "SUPPORT"))
        }).min_by_key(|&target| {
            let pos = self.world.pos[target as usize];
            ((pos.0 - origin.0).mul(pos.0 - origin.0) + (pos.1 - origin.1).mul(pos.1 - origin.1), target)
        }).filter(|&target| {
            let pos = self.world.pos[target as usize];
            (pos.0 - origin.0).mul(pos.0 - origin.0) + (pos.1 - origin.1).mul(pos.1 - origin.1) <= Fp::from_data(2.25)
        });
        // 假设：文字未指定部署格，电池装备给相邻八格内最近的术师/辅助。
        if let Some(target) = target {
            let scale = self.talent_probability_cost_runtime.states.get(&host).map_or(Fp::ONE, |state| state.plan.value("talent_scale"));
            let atk = plan.talent_value("atk").mul(scale);
            self.talent_probability_cost_timed_attr(host, target, "talent_probability_cost_battery", vec![(Attr::Atk, FormulaItem::Multiplier, atk)], plan.talent_value("duration"));
        }
    }

    // [STUB WindftSkill2] 提升现有电池以及技能期间新部署电池的加成，结束恢复原值；不重置30秒寿命。
    fn talent_probability_cost_refresh_batteries(&mut self, owner: Uid, scale: Fp) {
        let Some(plan) = self.talent_probability_cost_plan(owner) else { return };
        for target in self.live_ops.clone() {
            let mut changed = false;
            for id in self.buffs.by_owner[target as usize].clone() {
                let inst = self.buffs.insts[id as usize];
                if !inst.finished && inst.source == Some(owner) && self.buffs.specs[inst.spec as usize].key == "talent_probability_cost_battery" {
                    self.buffs.specs[inst.spec as usize].mods = vec![(Attr::Atk, FormulaItem::Multiplier, plan.talent_value("atk").mul(scale))];
                    changed = true;
                }
            }
            if changed {
                let pre = self.world.attrs[target as usize];
                self.recompute_attrs(target, &pre);
            }
        }
    }

    pub(crate) fn talent_probability_cost_on_operator_deploy(&mut self, uid: Uid) {
        let Some(ti) = self.world.op[uid as usize].as_ref().map(|op| op.template as usize).filter(|&ti| ti < self.n_squad) else {
            return;
        };
        if let Some((owner, ratio)) = self.talent_probability_cost_runtime.deck_shield.remove(&ti) {
            let amount = self.world.stats[owner as usize].max_hp.mul(ratio);
            // 说明未给屏障时限，按持续到被消耗；生命周期取远超关卡的10亿秒。
            self.grant_healing_shield(owner, uid, amount, amount, Fp::from_int(1_000_000_000), None);
        }
        let rally = self.talent_probability_cost_runtime.states.iter().find_map(|(owner, state)| {
            (state.plan.kind == Kind::RallyCompoundCost && self.talent_probability_cost_in_range(*owner, uid)).then_some((*owner, state.plan.value("cost_return")))
        });
        if let Some((owner, ratio)) = rally {
            let paid = self.cards[ti].paid.max(0);
            self.talent_probability_cost_gain(owner, Fp::from_int(paid).mul(ratio));
        }
    }
}

impl<S: Sink> Battle<S> {
    // [STUB AcsupoTalent2] 范围内的物理/法术命中率随天赋光环进出和技能结束立即恢复。
    pub(crate) fn talent_probability_cost_can_hit(&mut self, source: Uid, dtype: DamageType) -> bool {
        let key = match dtype {
            DamageType::Physical => "damage_hitrate_physical",
            DamageType::Magical => "damage_hitrate_magical",
            _ => return true,
        };
        let hitrate = self.talent_probability_cost_runtime.states.iter().filter_map(|(owner, state)| {
            (state.plan.kind == Kind::TalentAuraHitrate && self.multi_target_in_range(*owner, source))
                .then_some(Fp::ONE + state.plan.talent_second_value(key))
        }).min().unwrap_or(Fp::ONE);
        hitrate >= Fp::ONE || self.roll(hitrate)
    }

    pub(crate) fn talent_probability_cost_retrigger(&mut self, owner: Uid) -> Option<bool> {
        let (plan, charges) = self.talent_probability_cost_runtime.states.get(&owner).map(|state| (state.plan.clone(), state.choice))?;
        match plan.kind {
            Kind::SleepCascadeTalent => {
                // [STUB TitiSkill2] “期间可随时停止”包含技能自身施加的沉睡。
                if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                    self.remove_buff(active, "discard");
                }
                Some(true)
            }
            Kind::EquipmentAdapt => {
                let required = plan.value("retrigger_cost");
                if self.cost < required.floor_int() {
                    return Some(false);
                }
                self.talent_probability_cost_gain(owner, -required);
                for target in self.multi_target_enemies(owner, false) {
                    self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("attack@extra_physic_atk_scale")), DamageType::Physical, Fp::ZERO, Fp::ZERO);
                    for _ in 0..charges.max(1) {
                        self.deal_damage(owner, target, self.world.stats[owner as usize].atk.mul(plan.value("attack@extra_magic_atk_scale")), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
                if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                    self.remove_buff(active, "instant_complete");
                }
                Some(true)
            }
            Kind::EquipmentExtend => {
                let required = plan.value("retrigger_cost");
                if self.cost < required.floor_int() {
                    return Some(false);
                }
                self.talent_probability_cost_gain(owner, -required);
                if let Some(active) = self.skill_state(owner).and_then(|skill| skill.active) {
                    let remaining = self.buffs.insts[active as usize].remaining.unwrap_or(Fp::ZERO) + plan.value("extra.duration");
                    self.buffs.insts[active as usize].remaining = Some(remaining);
                }
                Some(true)
            }
            _ => None,
        }
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn talent_probability_cost_damage_scale(&self, target: Uid) -> Fp {
        self.talent_probability_cost_runtime.vulnerable.get(&target).filter(|(_, end)| *end > self.play_time).map_or(Fp::ONE, |(scale, _)| *scale)
    }

    pub(crate) fn talent_probability_cost_lin_guard(&mut self, target: Uid, amount: Fp) -> Fp {
        let Some(threshold) = self.talent_probability_cost_runtime.states.get(&target).and_then(|state| {
            (state.plan.kind == Kind::ShieldResetTalent && state.sleeping).then_some(state.plan.talent_value("value").mul(state.plan.value("talent_scale")))
        }) else {
            return amount;
        };
        if amount <= threshold {
            return Fp::ZERO;
        }
        self.talent_probability_cost_shield_explosion(target);
        amount
    }

    pub(crate) fn talent_probability_cost_vvana_absorb(&mut self, source: Option<Uid>, target: Uid, amount: Fp) -> Fp {
        let melee = source.is_some_and(|source| self.world.enemy[source as usize].is_some_and(|enemy| enemy.apply_way == 0));
        if melee && self.talent_probability_cost_runtime.vvana_shields.remove(&target).is_some() {
            return Fp::ZERO;
        }
        amount
    }

    pub(crate) fn talent_probability_cost_lethal(&mut self, target: Uid, next_hp: Fp) -> Option<Fp> {
        if next_hp > Fp::ZERO || self.world.op[target as usize].is_none() {
            return None;
        }
        let owner = self.talent_probability_cost_runtime.states.iter().find_map(|(owner, state)| {
            (state.plan.kind == Kind::LethalProtectTalent && !state.used && (target == *owner || self.multi_target_in_range(*owner, target))).then_some(*owner)
        })?;
        let duration = self.talent_probability_cost_runtime.states.get(&owner).map(|state| state.plan.value("grave_duration"))?;
        if let Some(state) = self.talent_probability_cost_runtime.states.get_mut(&owner) {
            state.used = true;
        }
        let mut spec = BuffSpec::simple("talent_probability_cost_lethal_guard", SourceKind::Skill, Some(duration), vec![]);
        spec.abnormal = crate::buff::ABN_UNDEADABLE;
        spec.native_abnormal_flags = Ok(1i64 << 6);
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(owner));
        Some(Fp::ONE)
    }
}

impl<S:Sink> Battle<S>{
 pub(crate) fn talent_probability_cost_wolf_override(&self,o:Uid)->bool{
  self.talent_probability_cost_runtime.wolf_counts.contains_key(&o)||self.talent_probability_cost_runtime.states.get(&o).is_some_and(|s|s.plan.kind==Kind::WolfNextCost)
 }
}
