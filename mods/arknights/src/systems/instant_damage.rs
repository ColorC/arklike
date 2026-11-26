//! [STUB BasicSkill/ReplacementSkill] Ordinary target, damage, buff and SP paths.
use crate::{
    battle::Battle,
    data::DamageType,
    event::{Kind, Payload, Sink},
    fp::Fp,
    instant_damage::{Plan, SelfHp, Trigger},
    world::Uid,
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    fn instant_damage_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .instant_damage
            .clone()
    }

    pub(crate) fn instant_damage_ready(&self, owner: Uid) -> bool {
        let Some(plan) = self.instant_damage_plan(owner) else {
            return true;
        };
        if plan.remaining.is_some() {
            return self.instant_remaining_ready(owner, &plan);
        }
        if plan.special.is_some() {
            return self.instant_special_ready(owner, &plan);
        }
        if plan.extra.is_some() {
            return self.instant_damage_extra_ready(owner, &plan);
        }
        if plan.trigger == Trigger::NextAttack
            && (self.world.op_cast[owner as usize].is_some()
                || !self.normal_attack_ready(owner, false, false))
        {
            return false;
        }
        !self.select_operator_targets(owner, 1).is_empty()
    }

    pub(crate) fn cast_instant_damage(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.instant_damage_plan(owner) else {
            return false;
        };
        if plan.remaining.is_some() {
            return self.cast_instant_remaining(owner, &plan);
        }
        if plan.special.is_some() {
            return self.cast_instant_special(owner, plan);
        }
        if plan.extra.is_some() {
            return self.cast_instant_damage_extra(owner, plan);
        }
        let mut targets = self.select_operator_targets(owner, plan.targets);
        if plan.random_each {
            let candidates = targets.clone();
            targets.clear();
            for _ in 0..plan.times {
                if candidates.is_empty() {
                    break;
                }
                let index = self.roll_index(candidates.len());
                targets.push(candidates[index]);
            }
        }
        let hp_ratio = self.world.hp[owner as usize].div(self.world.stats[owner as usize].max_hp);
        let times = if let Some((double, triple)) = plan.hp_extra {
            1 + if hp_ratio < triple {
                2
            } else if hp_ratio < double {
                1
            } else {
                0
            }
        } else if plan.random_each {
            1
        } else {
            plan.times
        };
        let base_atk = self.world.stats[owner as usize].atk;
        for target in targets {
            let mut scale = plan.scale;
            if let Some((prob, critical)) = plan.critical {
                if self.roll(prob) {
                    scale = critical;
                }
            }
            for hit in 0..times {
                if !self.world.alive[target as usize] {
                    break;
                }
                self.deal_skill_damage(
                    owner,
                    target,
                    base_atk.mul(scale),
                    plan.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                if let Some(extra) = plan.flying_extra {
                    let flying = self.world.enemy[target as usize].is_some_and(|e| e.flying)
                        || self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE != 0;
                    if flying && self.world.alive[target as usize] {
                        self.deal_skill_damage(
                            owner,
                            target,
                            base_atk.mul(extra),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
                if !self.world.alive[target as usize] {
                    continue;
                }
                for modifier in &plan.modifiers {
                    self.literal_cc_modifier(
                        owner,
                        target,
                        "instant_damage_hit_modifier",
                        Some(modifier.duration),
                        vec![(modifier.attr, modifier.item, modifier.value)],
                    );
                }
                if let Some(duration) = plan.stun.filter(|_| !plan.stun_last_only || hit + 1 == times) {
                    self.literal_cc_status(owner, target, "stun", duration);
                }
            }
        }
        match plan.self_hp {
            Some(SelfHp::HealRatio(ratio)) => {
                let amount = self.world.stats[owner as usize].max_hp.mul(ratio);
                self.heal(owner, owner, amount);
            }
            Some(SelfHp::HealFixed(amount)) => self.heal(owner, owner, amount),
            Some(SelfHp::LoseRatio(ratio)) => {
                // Assumption: an unqualified “生命” percentage refers to maximum HP.
                let amount = self.world.stats[owner as usize].max_hp.mul(ratio);
                self.deal_damage(owner, owner, amount, DamageType::True, Fp::ZERO, Fp::ZERO);
            }
            None => {}
        }
        if plan.trigger == Trigger::NextAttack {
            if let Some(attack) = self.world.attack[owner as usize].as_mut() {
                attack.timer.next();
            }
            if self
                .skill_state(owner)
                .and_then(|s| self.ops[s.def as usize].skill.as_ref())
                .and_then(|s| s.recover_sp_when_affecting())
                == Some(true)
            {
                self.gain_sp(owner, 2);
            }
        }
        let s = self.skill_state(owner).expect("instant-damage skill state");
        let skill_id = self.ops[s.def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let source = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(source), None, || Payload::SkillEnd {
            skill_id,
            reason: "instant_damage_complete",
        });
        self.env_skill_event(owner, false);
        true
    }
}
