//! [STUB BasicSkill/ReplacementSkill] Compound instant-damage text effects.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    data::DamageType,
    event::{Kind, Payload, Sink},
    fp::Fp,
    instant_damage::{Extra, Plan, Trigger},
    world::{Uid, World},
};
use std::sync::Arc;

struct Dot {
    source: Uid,
    target: Uid,
    scale: Fp,
    next: Fp,
    end: Fp,
}
struct Area {
    source: Uid,
    centre: (Fp, Fp),
    follow_source: bool,
    cross: bool,
    scale: Fp,
    element_ratio: Fp,
    interval: Fp,
    next: Fp,
    end: Fp,
    penetration: Fp,
}
#[derive(Default)]
pub struct Runtime {
    dots: Vec<Dot>,
    areas: Vec<Area>,
    charged: std::collections::BTreeSet<Uid>,
    neural_scales: std::collections::BTreeMap<Uid, (Fp, Fp)>,
}

impl<S: Sink> Battle<S> {
    pub(super) fn near_instant(&self, centre: (Fp, Fp), radius: Fp, ground: bool) -> Vec<Uid> {
        self.live_enemies
            .iter()
            .copied()
            .filter(|&target| {
                let u = target as usize;
                if !self.world.alive[u]
                    || self.world.abnormal[u] & crate::buff::ABN_TARGET_FREE_SET != 0
                    || ground
                        && (self.world.enemy[u].is_some_and(|e| e.flying)
                            || self.world.abnormal[u] & crate::buff::ABN_LEVITATE != 0)
                {
                    return false;
                }
                let a = self.world.pos[u];
                let dx = a.0 - centre.0;
                let dy = a.1 - centre.1;
                dx.mul(dx) + dy.mul(dy) <= radius.mul(radius)
            })
            .collect()
    }

    fn instant_heal_targets(&self, owner: Uid) -> Vec<Uid> {
        let u = owner as usize;
        let Some(op) = self.world.op[u].as_ref() else { return vec![] };
        let template = &self.ops[op.template as usize];
        let (limited, maximum) = crate::opprefab::modes(&template.char_id)
            .and_then(|modes| modes.get("Default"))
            .map(|mode| (mode.limit_target_num, mode.max_num))
            .unwrap_or((1, 1));
        let count = if maximum > 0 { maximum as usize } else if limited <= 0 { usize::MAX } else { limited as usize };
        let scope = crate::healing_skill::Plan {
            targets: count,
            include_full: true,
            allow_heal_free: true,
            ..Default::default()
        };
        self.healing_targets(owner, &scope)
    }

    pub(crate) fn instant_damage_extra_ready(&self, owner: Uid, plan: &Plan) -> bool {
        let extra = plan.extra.expect("compound plan");
        if matches!(extra, Extra::ShieldAura { .. }) {
            return true;
        }
        if plan.trigger == Trigger::NextHeal {
            return self.world.op_cast[owner as usize].is_none()
                && self.normal_attack_ready(owner, false, false)
                && !self.instant_heal_targets(owner).is_empty();
        }
        if matches!(plan.trigger, Trigger::NextAttack)
            && (self.world.op_cast[owner as usize].is_some()
                || !self.normal_attack_ready(owner, false, false))
        {
            return false;
        }
        match extra {
            Extra::GroundBurst { .. } => !self.near_instant(self.world.pos[owner as usize], Fp::from_data(1.1), true).is_empty(),
            Extra::BurstApoptosis { .. } => self.select_operator_targets(owner, usize::MAX).into_iter().any(|target| {
                self.world.element[target as usize].until.iter().all(|&end| self.play_time >= end)
            }),
            _ => !self.select_operator_targets(owner, 1).is_empty(),
        }
    }

    fn instant_modifier(&mut self, source: Uid, target: Uid, attr: Attr, item: FormulaItem, value: Fp, duration: Fp) {
        self.literal_cc_modifier(
            source,
            target,
            "instant_damage_hit_modifier",
            Some(duration),
            vec![(attr, item, value)],
        );
    }

    fn add_dot(&mut self, source: Uid, target: Uid, scale: Fp, duration: Fp) {
        self.instant_damage_runtime.dots.retain(|dot| dot.source != source || dot.target != target);
        self.instant_damage_runtime.dots.push(Dot {
            source,
            target,
            scale,
            next: self.play_time + Fp::ONE,
            end: self.play_time + duration,
        });
    }

    pub(crate) fn cast_instant_damage_extra(&mut self, owner: Uid, plan: Arc<Plan>) -> bool {
        let atk = self.world.stats[owner as usize].atk;
        match plan.extra.expect("compound plan") {
            Extra::SplashResistance { splash_scale, radius, resistance, duration } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    let centre = self.world.pos[target as usize];
                    for other in self.near_instant(centre, radius, false) {
                        if other == target || !self.world.alive[other as usize] { continue; }
                        self.deal_skill_damage(owner, other, atk.mul(splash_scale), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                        if self.world.alive[other as usize] {
                            self.instant_modifier(owner, other, Attr::MagicResistance, FormulaItem::Multiplier, resistance, duration);
                        }
                    }
                }
            }
            Extra::ConditionalErosion { extra_scale, base_ratio, extra_ratio } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    let untouched = self.world.element[target as usize].bar[2] <= Fp::ZERO;
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    self.element_damage(owner, target, 2, base_ratio);
                    if untouched && self.world.alive[target as usize] {
                        self.deal_skill_damage(owner, target, atk.mul(extra_scale), DamageType::Magical, Fp::ZERO, Fp::ZERO);
                        self.element_damage(owner, target, 2, extra_ratio);
                    }
                }
            }
            Extra::ShieldAura { shield_ratio, shield_cap, duration, element_ratio } => {
                let max_hp = self.world.stats[owner as usize].max_hp;
                self.grant_healing_shield(owner, owner, max_hp.mul(shield_ratio), max_hp.mul(shield_cap), duration, None);
                self.instant_damage_runtime.areas.push(Area {
                    source: owner,
                    centre: (Fp::ZERO, Fp::ZERO),
                    follow_source: true,
                    cross: false,
                    scale: plan.scale,
                    element_ratio,
                    interval: Fp::ONE,
                    next: self.play_time + Fp::ONE,
                    end: self.play_time + duration,
                    penetration: Fp::ZERO,
                });
            }
            Extra::BurstApoptosis { ratio } => {
                let target = self.select_operator_targets(owner, usize::MAX).into_iter().find(|&target| {
                    self.world.element[target as usize].until.iter().all(|&end| self.play_time >= end)
                });
                if let Some(target) = target {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    self.element_damage(owner, target, 4, ratio);
                }
            }
            Extra::HealingBarrier { scale, duration, resistance } => {
                for target in self.instant_heal_targets(owner) {
                    self.heal(owner, target, atk);
                    self.grant_healing_shield(owner, target, atk.mul(scale), atk.mul(scale), duration, Some(DamageType::Magical));
                    self.instant_modifier(owner, target, Attr::MagicResistance, FormulaItem::Addition, resistance, duration);
                }
            }
            Extra::Ignite { scale, duration } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    if self.world.alive[target as usize] { self.add_dot(owner, target, scale, duration); }
                }
            }
            Extra::ChargedCold { duration } => {
                let charged = self.instant_damage_runtime.charged.remove(&owner);
                for target in self.select_operator_targets(owner, usize::MAX) {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    if self.world.alive[target as usize] {
                        self.literal_cc_status(owner, target, "cold", duration);
                        if charged { self.literal_cc_status(owner, target, "cold", duration); }
                    }
                }
            }
            Extra::Scorch { defense, duration, burn_scale } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    if self.world.alive[target as usize] {
                        self.instant_modifier(owner, target, Attr::Def, FormulaItem::Addition, defense, duration);
                        self.add_dot(owner, target, burn_scale, duration);
                    }
                }
            }
            Extra::SplashDefense { radius, defense, duration } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    let centre = self.world.pos[target as usize];
                    for other in self.near_instant(centre, radius, false) {
                        self.deal_skill_damage(owner, other, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                        if self.world.alive[other as usize] {
                            self.instant_modifier(owner, other, Attr::Def, FormulaItem::Addition, defense, duration);
                        }
                    }
                }
            }
            Extra::RandomBombs { count, radius } => {
                let candidates = self.select_operator_targets(owner, usize::MAX);
                for _ in 0..count {
                    if candidates.is_empty() { break; }
                    let target = candidates[self.roll_index(candidates.len())];
                    let centre = self.world.pos[target as usize];
                    for other in self.near_instant(centre, radius, false) {
                        self.deal_skill_damage(owner, other, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    }
                }
            }
            Extra::GroundBurst { heal_ratio, stun_prob, stun } => {
                self.heal(owner, owner, self.world.stats[owner as usize].max_hp.mul(heal_ratio));
                for target in self.near_instant(self.world.pos[owner as usize], Fp::from_data(1.1), true) {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    if self.world.alive[target as usize] && self.roll(stun_prob) {
                        self.literal_cc_status(owner, target, "stun", stun);
                    }
                }
            }
            Extra::RootNeural { root, scale } => {
                let mut targets = self.select_operator_targets(owner, 1);
                targets.sort_by_key(|&target| self.play_time < self.world.element[target as usize].until[1]);
                if let Some(&target) = targets.first() {
                    for _ in 0..plan.times {
                        self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    }
                    if self.world.alive[target as usize] {
                        self.literal_cc_status(owner, target, "root", root);
                        self.instant_damage_runtime.neural_scales.insert(target, (scale, self.play_time + root));
                    }
                }
            }
            Extra::BurningGround { duration, interval, penetration } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    self.instant_damage_runtime.areas.push(Area {
                        source: owner,
                        centre: self.world.pos[target as usize],
                        follow_source: false,
                        cross: true,
                        scale: plan.scale,
                        element_ratio: Fp::ZERO,
                        interval,
                        next: self.play_time + interval,
                        end: self.play_time + duration,
                        penetration,
                    });
                }
            }
        }
        self.complete_instant_extra(owner, plan.trigger);
        true
    }

    pub(super) fn complete_instant_extra(&mut self, owner: Uid, trigger: Trigger) {
        if matches!(trigger, Trigger::NextAttack | Trigger::NextHeal) {
            if let Some(attack) = self.world.attack[owner as usize].as_mut() { attack.timer.next(); }
            if self.skill_state(owner)
                .and_then(|s| self.ops[s.def as usize].skill.as_ref())
                .and_then(|s| s.recover_sp_when_affecting()) == Some(true)
            {
                self.gain_sp(owner, 2);
            }
        }
        let state = self.skill_state(owner).expect("instant-damage skill state");
        let skill_id = self.ops[state.def as usize].skill.as_ref().unwrap().skill_id.clone();
        let source = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(source), None, || Payload::SkillEnd {
            skill_id,
            reason: "instant_damage_complete",
        });
        self.env_skill_event(owner, false);
    }

    pub(crate) fn prepare_instant_damage(&mut self, owner: Uid) {
        let Some(state) = self.skill_state(owner) else { return };
        let Some(plan) = self.ops[state.def as usize].skill.as_ref().and_then(|s| s.prefab.as_ref()).and_then(|p| p.instant_damage.as_ref()) else { return };
        if !matches!(plan.extra, Some(Extra::ChargedCold { .. })) { return; }
        let cost = self.ops[state.def as usize].skill.as_ref().unwrap().sp_cost;
        if state.sp + cost.mul(Fp::from_int(i64::from(state.charges))) >= cost.mul(Fp::from_int(2)) {
            self.instant_damage_runtime.charged.insert(owner);
        } else {
            self.instant_damage_runtime.charged.remove(&owner);
        }
    }

    pub(crate) fn instant_damage_spends_all_sp(&self, owner: Uid) -> bool {
        self.instant_damage_runtime.charged.contains(&owner)
    }

    pub(crate) fn instant_damage_normal_attack_blocked(&self, owner: Uid) -> bool {
        let Some(state) = self.skill_state(owner) else { return false };
        self.ops[state.def as usize].skill.as_ref()
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.instant_damage.as_ref())
            .is_some_and(|p| matches!(p.extra, Some(Extra::BurstApoptosis { .. })))
    }

    pub(crate) fn instant_damage_penetration(&self, source: Uid, target: Uid) -> Fp {
        self.instant_damage_runtime.areas.iter().filter(|area| {
            if area.source != source || area.penetration <= Fp::ZERO || self.play_time >= area.end {
                return false;
            }
            let a = World::cell_of(self.world.pos[target as usize]);
            let b = World::cell_of(area.centre);
            (a.row - b.row).abs() + (a.col - b.col).abs() <= 1
        }).map(|area| area.penetration).max().unwrap_or(Fp::ZERO)
    }

    pub(crate) fn instant_neural_damage_scale(&self, target: Uid) -> Fp {
        self.instant_damage_runtime.neural_scales.get(&target)
            .filter(|(_, end)| self.play_time < *end)
            .map(|(scale, _)| *scale)
            .unwrap_or(Fp::ONE)
    }

    pub(crate) fn tick_instant_damage(&mut self) {
        let dots = std::mem::take(&mut self.instant_damage_runtime.dots);
        for mut dot in dots {
            if !self.world.alive[dot.target as usize] { continue; }
            while self.play_time >= dot.next && dot.next <= dot.end {
                let atk = self.world.stats[dot.source as usize].atk.mul(dot.scale);
                self.deal_skill_damage(dot.source, dot.target, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                dot.next += Fp::ONE;
                if !self.world.alive[dot.target as usize] { break; }
            }
            if dot.next <= dot.end && self.world.alive[dot.target as usize] {
                self.instant_damage_runtime.dots.push(dot);
            }
        }
        let areas = std::mem::take(&mut self.instant_damage_runtime.areas);
        for mut area in areas {
            if area.follow_source && !self.world.alive[area.source as usize] { continue; }
            while self.play_time >= area.next && area.next <= area.end {
                let centre = if area.follow_source { self.world.pos[area.source as usize] } else { area.centre };
                let targets = if area.cross {
                    let centre_cell = World::cell_of(centre);
                    self.live_enemies.iter().copied().filter(|&target| {
                        let u = target as usize;
                        let cell = World::cell_of(self.world.pos[u]);
                        self.world.alive[u]
                            && self.world.abnormal[u] & crate::buff::ABN_TARGET_FREE_SET == 0
                            && !self.world.enemy[u].is_some_and(|e| e.flying)
                            && self.world.abnormal[u] & crate::buff::ABN_LEVITATE == 0
                            && (cell.row - centre_cell.row).abs() + (cell.col - centre_cell.col).abs() <= 1
                    }).collect()
                } else {
                    self.near_instant(centre, Fp::from_data(1.1), true)
                };
                for target in targets {
                    let atk = self.world.stats[area.source as usize].atk.mul(area.scale);
                    self.deal_skill_damage(area.source, target, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    if area.element_ratio > Fp::ZERO && self.world.alive[target as usize] {
                        self.element_damage(area.source, target, 1, area.element_ratio);
                    }
                }
                area.next += area.interval;
            }
            if area.next <= area.end {
                self.instant_damage_runtime.areas.push(area);
            }
        }
        self.instant_damage_runtime.neural_scales.retain(|_, (_, end)| self.play_time < *end);
    }
}
