//! [STUB MultiTargetAttackAbility] Uses ordinary selection, buffs and damage.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::{Kind, Payload, Sink},
    fp::Fp,
    multi_target::Plan,
    world::{Uid, World},
};
use std::sync::Arc;
impl<S: Sink> Battle<S> {
    pub(crate) fn multi_target_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .multi_target
            .clone()
    }
    fn has_chyue_talent_mark(&self, target: Uid) -> bool {
        self.buffs.by_owner[target as usize].iter().any(|&id| {
            let inst = self.buffs.insts[id as usize];
            !inst.finished
                && inst.enabled
                && self.buffs.specs[inst.spec as usize].key == "chyue_t_1_passive"
        })
    }
    fn multi_target_pedro_marked(&self, target: Uid) -> bool {
        self.buffs.by_owner.get(target as usize).is_some_and(|buffs| {
            buffs.iter().any(|&id| {
                let inst = self.buffs.insts[id as usize];
                !inst.finished
                    && inst.enabled
                    && self.buffs.specs[inst.spec as usize].key == "pedro_s_1[trigger]"
            })
        })
    }
    /// [STUB TriggeredBuff] Consume S1's marker before the extra packet so it
    /// cannot recursively trigger itself or stack with another S1 marker.
    pub(crate) fn multi_target_pedro_after_damage(&mut self, target: Uid) {
        let Some((source, scale)) = self.multi_target_pedro_marks.remove(&target) else {
            return;
        };
        for id in self.buffs.by_owner.get(target as usize).cloned().unwrap_or_default() {
            let inst = self.buffs.insts[id as usize];
            if !inst.finished
                && self.buffs.specs[inst.spec as usize].key == "pedro_s_1[trigger]"
            {
                self.remove_buff(id, "pedro_s_1_triggered");
            }
        }
        if self.world.alive[target as usize] {
            let amount = self.world.stats[source as usize].atk.mul(scale);
            self.deal_damage(
                source,
                target,
                amount,
                crate::data::DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
    fn add_chyue_talent_mark(&mut self, owner: Uid, target: Uid) -> Result<(), String> {
        let (scale, duration) = self
            .multi_target_plan(owner)
            .and_then(|p| p.talent_mark)
            .ok_or("Chongyue first-talent blackboard is not bound")?;
        // [STUB chyue_t_1_passive] Keep the source/target pair so only this
        // Chongyue's packets are scaled; the native key marks S2 eligibility.
        self.multi_target_talent_marks
            .insert((owner, target), (scale, self.play_time + duration));
        let mut spec = BuffSpec::simple(
            "chyue_t_1_passive",
            SourceKind::Talent,
            Some(duration),
            vec![],
        );
        spec.independent_source = true;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(owner));
        Ok(())
    }
    pub(crate) fn multi_target_talent_damage_scale(
        &mut self,
        source: Option<Uid>,
        target: Uid,
    ) -> Fp {
        let Some(source) = source else {
            return Fp::ONE;
        };
        if let Some(&(scale, end)) = self.multi_target_talent_marks.get(&(source, target)) {
            if self.play_time < end {
                return scale;
            }
        }
        self.multi_target_talent_marks.remove(&(source, target));
        Fp::ONE
    }
    pub(crate) fn multi_target_in_range(&self, owner: Uid, target: Uid) -> bool {
        if !self.env_target_allowed(owner,target){return false;}
        if self.trait_summon_extended_range(owner,target) || self.aura_extended_range(owner,target){return true;}
        if self.passive_token_range(owner,target){return true;}
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let cell = World::cell_of(self.world.pos[target as usize]);
        let tpl = &self.ops[op.template as usize];
        if let Some(range) = tpl.skill_range.as_ref().filter(|_|op.skill.is_some_and(|s|s.active.is_some())||self.literal_passive_window(owner)) {
            return range.iter().any(|&(r, c)| {
                let (r, c) = super::deploy::rotate(r, c, op.range_dir);
                cell.row == op.tile.row + r && cell.col == op.tile.col + c
            });
        }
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
            .is_some_and(|v| v & (1u64 << (bit % 64)) != 0)
    }
    pub(crate) fn multi_target_enemies(&self, owner: Uid, ground: bool) -> Vec<Uid> {
        let mut targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize]
                    && self.world.abnormal[e as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && (!ground
                        || (!self.world.enemy[e as usize].is_some_and(|e| e.flying)
                            && self.world.abnormal[e as usize] & crate::buff::ABN_LEVITATE == 0))
                    && self.multi_target_in_range(owner, e)
            })
            .collect();
        // Assumption where prose does not rank targets: ordinary hatred/distance order.
        targets.sort_by_key(|&e| (-self.native_hatred(e), self.remaining_distance(e), e));
        if self.act41_query_failed(){return Vec::new();}
        targets
    }
    fn multi_target_ranged_attack(&self, owner: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        (self.ops[op.template as usize].combat_split.is_some()
            || self.ops[op.template as usize].sub_profession == "fortress")
            && !self.live_hostiles().iter()
                .any(|&enemy| self.world.blocked_by[enemy as usize] == Some(owner))
    }
    fn multi_target_replaceable_cast(&self, owner: Uid) -> bool {
        self.world.op_cast[owner as usize]
            .as_ref()
            .is_some_and(|cast| {
                cast.hit.is_some() && cast.spells_done == 0 && cast.replacement.is_none()
            })
    }
    pub(crate) fn cast_multi_target(&mut self, owner: Uid) -> bool {
        let Some(p) = self.multi_target_plan(owner) else {
            return false;
        };
        if p.next_attack && self.multi_target_replaceable_cast(owner) {
            self.world.op_cast[owner as usize] = None;
            self.world.op_state[owner as usize] = crate::systems::combat::OP_IDLE;
        }
        let ranged = self.multi_target_ranged_attack(owner);
        let mut targets = self.multi_target_enemies(owner, p.ground);
        if p.unblocked_first {
            targets.sort_by_key(|&e| self.world.blocked_by[e as usize].is_some());
        }
        if p.pedro_trigger.is_some() {
            targets.sort_by_key(|&target| self.multi_target_pedro_marked(target));
        }
        // Assumption: “损伤爆发” means this skill's own elemental burst.
        if let Some(element) = p.nonburst_first {
            targets.sort_by_key(|&e| {
                self.play_time < self.world.element[e as usize].until[element as usize]
            });
        }
        targets.truncate(p.targets);
        let illumination_centre = ranged
            .then(|| {
                targets
                    .first()
                    .map(|&target| self.world.pos[target as usize])
            })
            .flatten();
        let extra = p.extra_magic.and_then(|_| {
            self.multi_target_enemies(owner, false)
                .into_iter()
                .find(|e| !targets.contains(e))
        });
        if let Some(complex) = &p.complex {
            if let Some(&first) = targets.first() {
                let centre = self.world.pos[first as usize];
                // Keep the direct hit, then add an equal splash including the
                // primary target, as “并...等额法术溅射伤害” requires.
                targets.extend(self.live_hostiles().iter().copied().filter(|&e| {
                    self.world.alive[e as usize]
                        && self.world.abnormal[e as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                        && distance_sq(centre, self.world.pos[e as usize])
                            <= complex.splash.mul(complex.splash)
                }));
            }
        } else if let Some(radius) = p.splash.filter(|_| p.illumination.is_none() || ranged) {
            let centres = if p.splash_each {
                targets.clone()
            } else {
                targets.first().copied().into_iter().collect()
            };
            targets.clear();
            for first in centres {
                let centre = self.world.pos[first as usize];
                targets.extend(
                    self.live_hostiles().iter()
                        .copied()
                        .filter(|&e| {
                            self.world.alive[e as usize]
                                && self.world.abnormal[e as usize]
                                    & crate::buff::ABN_TARGET_FREE_SET
                                    == 0
                                && distance_sq(centre, self.world.pos[e as usize])
                                    <= radius.mul(radius)
                        })
                        .collect::<Vec<_>>(),
                );
            }
        } else if p.next_attack {
            let t = self.world.op[owner as usize].as_ref().unwrap().template as usize;
            if crate::opprefab::modes(&self.ops[t].char_id)
                .and_then(|m| m.get("Default"))
                .is_some_and(|m| m.limit_target_num == 0)
            {
                targets = self.multi_target_enemies(owner, p.ground);
            }
        }
        if p.chain {
            if let Some(&first) = targets.first() {
                let mut chain = vec![first];
                // Assumption: unstated arrow bounce radius is 1.7 tiles.
                while chain.len() < (p.times as usize) {
                    let origin = self.world.pos[*chain.last().unwrap() as usize];
                    let next = self.live_hostiles().iter()
                        .copied()
                        .filter(|&e| {
                            self.world.alive[e as usize]
                                && !chain.contains(&e)
                                && self.world.abnormal[e as usize]
                                    & crate::buff::ABN_TARGET_FREE_SET
                                    == 0
                        })
                        .filter(|&e| {
                            distance_sq(origin, self.world.pos[e as usize])
                                <= Fp::from_data(1.7).mul(Fp::from_data(1.7))
                        })
                        .min_by_key(|&e| (distance_sq(origin, self.world.pos[e as usize]), e));
                    let Some(next) = next else { break };
                    chain.push(next);
                }
                targets = chain;
            }
        }
        // The first talent chooses the lowest-HP member of this attack's targets.
        let mut talent_targets=if p.talent_scale.is_some(){targets.clone()}else{vec![]};
        talent_targets.sort_by_key(|&e|(self.world.hp[e as usize],e));
        talent_targets.truncate(self.mode54_lowest_count(owner,p.first_talent_targets));
        let primary_target = targets.first().copied();
        let full = self.multi_target_full_charges.remove(&owner).unwrap_or(1);
        for (i, target) in targets.into_iter().enumerate() {
            let was_alive = self.world.alive[target as usize];
            let times = if p.chain_once {
                1
            } else if p.chain {
                p.times.saturating_sub(i as u32)
            } else if p.consume_full {
                full
            } else {
                p.times
            };
            let fly = self.world.enemy[target as usize].is_some_and(|e| e.flying)
                || self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE != 0;
            let scale = if p.chain_once {
                (0..i).fold(p.scale, |scale, _| scale.mul(p.chain_decay))
            } else {
                p.scale
            };
            let amount = self.world.stats[owner as usize]
                .atk
                .mul(scale)
                .mul(if fly { p.flying_scale } else { Fp::ONE });
            for _ in 0..times {
                for &dtype in &p.types {
                    let dtype = if p.neural_elemental
                        && self.play_time < self.world.element[target as usize].until[1]
                    {
                        crate::data::DamageType::Elemental
                    } else if p.inherit_dtype {
                        self.world.attack[owner as usize].unwrap().damage_type
                    } else {
                        dtype
                    };
                    let apoptosis_burst =
                        self.play_time < self.world.element[target as usize].until[4];
                    // [STUB FilterAbilityFamily] This is the accepted skill's
                    // main multi-target packet, including an instant mixed burst.
                    self.deal_skill_damage(owner, target, amount, dtype, Fp::ZERO, p.penetration);
                    // Text names the element and {ep_damage_ratio}; accumulate it
                    // through the ordinary element bar after each live hit.
                    if let Some((element, ratio)) = p.element {
                        self.element_damage(owner, target, element, ratio);
                    }
                    if let Some(complex) = &p.complex {
                        // Assumption for unstated modifier ordering: the prose's
                        // “法术伤害的25%” uses the ordinary magical formula.
                        let st = self.world.stats[target as usize];
                        let magic = crate::systems::damage::calculate_damage_internal(
                            amount,
                            dtype,
                            st.def,
                            st.res,
                            Fp::ZERO,
                            p.penetration,
                        );
                        self.element_add(
                            owner,
                            target,
                            4,
                            magic.mul(complex.element_ratio),
                            complex.element_ratio,
                        );
                        if apoptosis_burst {
                            self.add_literal_talent_dot(owner, target, complex.talent_dot, 4);
                        }
                    }
                }
            }
            // Text “击败敌人后部署费用回复+{cost}”: one skill award per target,
            // separate from the ordinary charger trait's own on-kill award.
            if p.kill_cost != 0 && was_alive && !self.world.alive[target as usize] {
                let before = self.cost;
                self.cost = (self.cost + p.kill_cost).min(self.level.options.max_cost.max(before));
                self.emit_cost_change(Some(owner), "literal_skill_kill_cost", before, self.cost);
            }
            if let Some((scale, duration)) = p.dot {
                self.add_literal_area_dot(owner, target, scale, duration);
            }
            if let Some(duration) = p.sluggish {
                self.literal_cc_status(owner, target, "sluggish", duration);
            }
            if let Some(scale) = p.pedro_trigger {
                if self.world.alive[target as usize] && !self.multi_target_pedro_marked(target) {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "pedro_s_1[trigger]",
                        SourceKind::Skill,
                        None,
                        vec![],
                    ));
                    if self.add_buff(spec, target, Some(owner)).is_some() {
                        self.multi_target_pedro_marks.insert(target, (owner, scale));
                    }
                }
            }
            if let Some((ratio, duration)) = p.res_debuff {
                let spec = self.buffs.register(BuffSpec::simple(
                    "literal_area_res_debuff",
                    SourceKind::Skill,
                    Some(duration),
                    vec![(Attr::MagicResistance, FormulaItem::Multiplier, ratio)],
                ));
                self.add_buff(spec, target, Some(owner));
            }
            if let Some(duration) = p.root {
                let mut spec = BuffSpec::simple(
                    "literal_next_root",
                    SourceKind::Skill,
                    Some(duration),
                    vec![],
                );
                spec.abnormal = crate::buff::ABN_UNMOVABLE;
                spec.native_abnormal_flags = Ok(1i64 << 13); // [STUB UNMOVABLE] 束缚。
                let spec = self.buffs.register(spec);
                self.add_buff(spec, target, Some(owner));
            }
            if let Some(duration) = p.stun {
                let spec = self.stun_spec(duration);
                self.add_buff(spec, target, Some(owner));
            }
            if i == 0 {
                if let Some(complex) = &p.complex {
                    let mut spec = BuffSpec::simple(
                        "literal_nymph_fear",
                        SourceKind::Skill,
                        Some(complex.fear),
                        vec![],
                    );
                    spec.abnormal = crate::buff::ABN_FEARED | crate::buff::ABN_BLOCK_FREE;
                    spec.native_abnormal_flags = Ok(1i64 << 33); // [STUB FEARED] 恐惧含脱离阻挡的投影。
                    spec.status_resistable = true;
                    let spec = self.buffs.register(spec);
                    self.add_buff(spec, target, Some(owner));
                }
            }
            if p.levitate_down.is_some()
                && self.world.alive[target as usize]
                && !self.world.enemy[target as usize].is_some_and(|e| e.flying)
                && self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE == 0
                && self.has_chyue_talent_mark(target)
            {
                let mut spec = BuffSpec::simple(
                    "chyue_s_2_levitate",
                    SourceKind::Skill,
                    Some(Fp::from_int(2)),
                    vec![],
                );
                spec.abnormal = crate::buff::ABN_LEVITATE;
                spec.native_abnormal_flags = Ok(1i64 << 25); // [STUB LEVITATE] 浮空，非 FROZEN(16)。
                let spec = self.buffs.register(spec);
                self.add_buff(spec, target, Some(owner));
            }
            if let Some(key) = p.execute_marked {
                let marked = self
                    .buffs
                    .by_owner
                    .get(target as usize)
                    .is_some_and(|buffs| {
                        buffs.iter().any(|&id| {
                            !self.buffs.insts[id as usize].finished
                                && self.buffs.specs[self.buffs.insts[id as usize].spec as usize].key
                                    == key
                        })
                    });
                if marked && self.world.alive[target as usize] {
                    self.finish_unit(target, Some(owner), "instant_kill");
                }
            }
        }
        if let (Some((scale, cap, radius)), Some(primary)) = (p.bonus_physical, primary_target) {
            let centre = self.world.pos[primary as usize];
            let mut bonus: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&target| {
                    target != primary
                        && self.world.alive[target as usize]
                        && self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                        && distance_sq(centre, self.world.pos[target as usize]) <= radius.mul(radius)
                })
                .collect();
            // Assumption: “目标周围” uses the existing 1.7-tile area and
            // nearest-first order because the text gives neither radius nor order.
            bonus.sort_by_key(|&target| {
                (distance_sq(centre, self.world.pos[target as usize]), target)
            });
            bonus.truncate(cap);
            for target in bonus {
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[owner as usize].atk.mul(scale),
                    crate::data::DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if let Some(down) = p.levitate_down {
            let falling: Vec<_> = self
                .multi_target_enemies(owner, false)
                .into_iter()
                .filter(|&target| {
                    self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE != 0
                })
                .collect();
            for target in falling {
                for id in self.buffs.by_owner[target as usize].clone() {
                    let inst = self.buffs.insts[id as usize];
                    if !inst.finished
                        && self.buffs.specs[inst.spec as usize].abnormal
                            & crate::buff::ABN_LEVITATE
                            != 0
                    {
                        self.remove_buff(id, "chyue_s_2_finish_levitate");
                    }
                }
                if let Err(why) = self.add_chyue_talent_mark(owner, target) {
                    self.refuse(crate::backend::Mech::SkillCastOther, why);
                    continue;
                }
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[owner as usize].atk.mul(down),
                    crate::data::DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if let Some(talent_scale) = p.talent_scale {for target in talent_targets {
            let base = p
                .first_talent_scale
                .expect("mizuki first talent scale is bound from the selected talent");
            self.deal_damage(
                owner,
                target,
                self.world.stats[owner as usize]
                    .atk
                    .mul(base)
                    .mul(talent_scale),
                crate::data::DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            self.mode54_lowest_hit(owner,target);
        }}
        if let Some(target) = extra {
            self.deal_damage(
                owner,
                target,
                self.world.stats[owner as usize]
                    .atk
                    .mul(p.extra_magic.unwrap()),
                crate::data::DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
        if let (Some((radius, duration)), Some(centre)) = (p.illumination, illumination_centre) {
            self.add_literal_illumination(owner, centre, radius, duration);
        }
        if p.next_attack {
            if let Some(attack) = self.world.attack[owner as usize].as_mut() {
                attack.timer.next();
            }
        }
        if let Some((prob, duration)) = p.ally_evade {
            let program = self.programs.len() as u32;
            self.programs.push(vec![(
                crate::template::Trigger::TakeDamage,
                crate::template::Node::Evade {
                    mask: crate::template::DamageMask::parse(true, "PHYSICAL").unwrap(),
                    prob,
                },
            )]);
            self.has_programs = true;
            let mut buff = BuffSpec::simple(
                "literal_area_physical_evade",
                SourceKind::Skill,
                Some(duration),
                vec![],
            );
            buff.effect = crate::buff::Effect::Template(program);
            let spec = self.buffs.register(buff);
            for target in self.live_ops.clone() {
                if self.world.alive[target as usize] && self.multi_target_in_range(owner, target) {
                    self.add_buff(spec, target, Some(owner));
                }
            }
        }
        let cost_before = self.cost;
        self.cost += p.cost;
        if p.cost != 0 {
            self.emit_cost_change(Some(owner), "literal_skill", cost_before, self.cost);
        }
        // Text “技能结束后损失一层第二天赋加成”: the native second-talent
        // stack is noirc2_t_2[bladeLevel], consumed through ordinary buff logic.
        if p.lose_talent_stack {
            let talent = self.buffs.by_owner[owner as usize]
                .iter()
                .copied()
                .find(|&id| {
                    self.buffs.specs[self.buffs.insts[id as usize].spec as usize].key
                        == "noirc2_t_2[bladeLevel]"
                });
            if let Some(id) = talent {
                self.dec_stack_or_finish(id, 1, "literal_skill_end");
            }
        }
        self.env_skill_event(owner, false);
        let skill_id = self.ops[self.skill_state(owner).unwrap().def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let source = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(source), None, || Payload::SkillEnd {
            skill_id,
            reason: "literal_burst_complete",
        });
        true
    }
    pub(crate) fn multi_target_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.multi_target_plan(owner) else {
            return true;
        };
        !p.next_attack
            || ((self.world.op_cast[owner as usize].is_none()
                && self.normal_attack_ready(owner, false, false)
                || self.multi_target_replaceable_cast(owner))
                && !self.multi_target_enemies(owner, p.ground).is_empty())
    }
    pub(crate) fn prepare_multi_target(&mut self, owner: Uid) -> bool {
        let Some(p) = self.multi_target_plan(owner) else {
            return false;
        };
        if !p.consume_full {
            return false;
        }
        let s = self.skill_state(owner).unwrap();
        let def = self.ops[s.def as usize].skill.as_ref().unwrap();
        let available = s.charges + u32::from(s.sp >= def.sp_cost);
        let all = available == def.max_charge;
        self.multi_target_full_charges
            .insert(owner, if all { available } else { 1 });
        all
    }
}

fn distance_sq(a: (Fp, Fp), b: (Fp, Fp)) -> Fp {
    (a.0 - b.0).mul(a.0 - b.0) + (a.1 - b.1).mul(a.1 - b.1)
}
