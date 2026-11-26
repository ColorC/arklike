//! [STUB AnimatedActionToTargetAbility/ApplyElementDamage] Literal elemental
//! target casts use the ordinary damage, element bars, Buffs and token hosts.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    damage_context::SourceAttackType,
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_target_cast::{Kind, Plan},
    world::{Blocker, Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Runtime {
    auras: BTreeMap<(Uid, Uid), Aura>,
    fields: BTreeMap<Uid, Field>,
    stacks: BTreeMap<Uid, Stacks>,
    cages: BTreeMap<Uid, Cage>,
    aura_packet: Option<(Uid, Uid, Fp)>,
}
#[derive(Clone)]
struct Aura {
    anchor: Uid,
    next: Fp,
    end: Fp,
    plan: Arc<Plan>,
}
struct Field {
    next: Fp,
    last: Fp,
    marks: BTreeSet<Uid>,
}
struct Stacks {
    count: u32,
    buff: Option<u32>,
    plan: Arc<Plan>,
}
struct Cage {
    owner: Uid,
    hits: u32,
    end: Option<Fp>,
}

impl<S: Sink> Battle<S> {
    pub(super) fn target_element_cast(&mut self, owner: Uid, p: &Plan) {
        match p.kind {
            Kind::BlazeAura => {
                let anchor = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(owner, t, 1)
                            && self.world.unit_meta[t as usize].actual_character
                            && self.world.unit_meta[t as usize].token_host.is_none()
                            && self.world.abnormal[t as usize] & crate::buff::ABN_ALLY_TARGET_FREE
                                == 0
                            && self.prefab_target_scope(owner, t)
                    })
                    .max_by_key(|&t| self.world.stats[t as usize].max_hp);
                if let Some(anchor) = anchor {
                    // Text: one chosen ally remains the moving centre of the
                    // area; the skill animation ending does not end its Buff.
                    let next = self
                        .target_element_runtime
                        .auras
                        .get(&(owner, anchor))
                        .map_or(self.play_time + p.v("interval"), |a| a.next);
                    self.target_element_runtime.auras.insert(
                        (owner, anchor),
                        Aura {
                            anchor,
                            next,
                            end: self.play_time + p.v("max_duration"),
                            plan: Arc::new(p.clone()),
                        },
                    );
                }
            }
            Kind::NeuralField | Kind::FearField => {
                let interval = p.v(if p.kind == Kind::FearField {
                    "attack@interval"
                } else {
                    "interval"
                });
                self.target_element_runtime.fields.insert(
                    owner,
                    Field {
                        next: self.play_time + interval,
                        last: self.play_time,
                        marks: BTreeSet::new(),
                    },
                );
                if p.kind == Kind::FearField {
                    for target in self.prefab_target_enemies(owner, false) {
                        self.literal_cc_status(owner, target, "fear", p.v("fear"));
                    }
                }
            }
            Kind::ErosionStacks => {
                let count = self
                    .target_element_runtime
                    .stacks
                    .get(&owner)
                    .map_or(0, |s| s.count);
                let count = (count + p.v("cnt").floor_int() as u32)
                    .min(p.v("max_stack_cnt").floor_int() as u32);
                self.target_element_set_stacks(owner, count, Arc::new(p.clone()));
            }
            _ => {}
        }
    }

    fn target_element_set_stacks(&mut self, owner: Uid, count: u32, p: Arc<Plan>) {
        if let Some(old) = self
            .target_element_runtime
            .stacks
            .remove(&owner)
            .and_then(|s| s.buff)
        {
            self.remove_buff(old, "literal_erosion_stack_change");
        }
        let buff = (count > 0)
            .then(|| {
                self.literal_cc_modifier(
                    owner,
                    owner,
                    "literal_erosion_def_stacks",
                    None,
                    vec![(
                        Attr::Def,
                        FormulaItem::Multiplier,
                        p.v("def").mul(Fp::from_int(count as i64)),
                    )],
                )
            })
            .flatten();
        self.target_element_runtime.stacks.insert(
            owner,
            Stacks {
                count,
                buff,
                plan: p,
            },
        );
    }

    pub(crate) fn target_element_blocks_attack(&self, owner: Uid) -> bool {
        self.target_element_is_cage(owner)
            || self.prefab_target_active(owner)
                && self
                    .prefab_target_plan(owner)
                    .is_some_and(|p| p.kind == Kind::FearField)
    }

    pub(crate) fn target_element_normal_attack(&mut self, owner: Uid) -> bool {
        let Some(p) = self
            .prefab_target_plan(owner)
            .filter(|p| p.kind == Kind::NeuralField)
        else {
            return false;
        };
        let _ = p;
        // [STUB AbstractAnimatedAbility] The text retains ordinary attacks
        // while the skill increases ATK/range and changes target priority.
        // The authored base attack interval and damage type remain in Attack;
        // the unread cosmetic emitter does not prevent their settlement.
        let can_attack = match self.character_can_attack(owner) {
            Ok(can) => can,
            Err(why) => {
                self.refuse(crate::backend::Mech::OperatorHitTiming, why);
                false
            }
        };
        if !can_attack || !self.normal_attack_ready(owner, false, false) {
            self.op_cooldown_tick(owner);
            return true;
        }
        let targets = self.select_operator_targets(owner, usize::MAX);
        let Some(&target) = targets.first() else {
            self.op_cooldown_tick(owner);
            return true;
        };
        let u = owner as usize;
        let dtype = self.world.attack[u].unwrap().damage_type;
        let active = self.prefab_target_active(owner);
        let cc = self.attack_hit_cc(owner, false, active);
        self.world.op_cast[u] = None;
        self.world.op_state[u] = super::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        self.op_deliver(
            owner,
            crate::world::OpHit {
                recover_sp: true,
                selector: None,
                replacement_targets: None,
                input_target: target,
                targets: vec![target],
                times: 1,
                scale: Fp::ONE,
                dtype,
                healer: false,
                cc,
                proj: None,
                reselect: None,
                area: None,
            },
        );
        true
    }

    pub(crate) fn target_element_prioritize(&self, owner: Uid, targets: &mut [Uid]) {
        if self.prefab_target_active(owner)
            && self
                .prefab_target_plan(owner)
                .is_some_and(|p| p.kind == Kind::NeuralField)
        {
            // Stable preference retains the ordinary order within each group.
            targets.sort_by_key(|&t| {
                self.world.element[t as usize].until[1..]
                    .iter()
                    .any(|&until| until > self.play_time)
            });
        }
    }

    /// Hook from element_add before a possible burst. Only an accumulated
    /// packet marks a target; damage rejected during a burst does not mark it.
    pub(crate) fn target_element_added(
        &mut self,
        source: Uid,
        target: Uid,
        element: u8,
        amount: Fp,
        accumulated: bool,
    ) {
        if element != 1
            || amount <= Fp::ZERO
            || !accumulated
            || !self.prefab_target_active(source)
            || !self
                .prefab_target_plan(source)
                .is_some_and(|p| p.kind == Kind::NeuralField)
        {
            return;
        }
        if let Some(s) = self.target_element_runtime.fields.get_mut(&source) {
            s.marks.insert(target);
        }
    }

    /// Hook before the ordinary burst damage can kill its target. The cage
    /// is created at the enemy's current ground tile even for another source.
    pub(crate) fn target_element_burst(&mut self, target: Uid, element: usize) {
        // The trigger template checks any EP recovery type. A different
        // elemental burst also ends the accumulated neural-damage mark.
        for s in self.target_element_runtime.fields.values_mut() {
            s.marks.remove(&target);
        }
        if element != 1 {
            return;
        }
        let owners: Vec<_> = self.target_element_runtime.fields.keys().copied().collect();
        for owner in owners {
            if self.prefab_target_active(owner)
                && self
                    .prefab_target_plan(owner)
                    .is_some_and(|p| p.kind == Kind::NeuralField)
                && self.prefab_target_enemies(owner, false).contains(&target)
            {
                self.target_element_make_cage(owner, target);
            }
        }
    }

    pub(crate) fn target_element_is_cage(&self, uid: Uid) -> bool {
        self.target_element_runtime.cages.contains_key(&uid)
    }

    /// The token's table HP is a three-hit counter. Non-blocked sources and
    /// non-attack damage cannot consume it; armour/attack power do not matter.
    pub(crate) fn target_element_cage_damage(
        &self,
        source: Option<Uid>,
        target: Uid,
        attack: Option<SourceAttackType>,
    ) -> Option<Fp> {
        self.target_element_runtime.cages.get(&target)?;
        Some(
            if attack == Some(SourceAttackType::NORMAL)
                && source.is_some_and(|s| self.world.blocked_by[s as usize] == Some(target))
            {
                Fp::ONE
            } else {
                Fp::ZERO
            },
        )
    }

    /// Ordinary non-cancelled damage callback. It owns the selected first
    /// talent for these two prose shapes, before and during their skills.
    pub(crate) fn target_element_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
        amount: Fp,
        attack: Option<SourceAttackType>,
    ) {
        if self.target_element_is_cage(target)
            && attack == Some(SourceAttackType::NORMAL)
            && source.is_some_and(|s| self.world.blocked_by[s as usize] == Some(target))
        {
            let c = self.target_element_runtime.cages.get_mut(&target).unwrap();
            c.hits += 1;
            if c.hits >= 3 {
                self.target_element_runtime.cages.remove(&target);
                self.recycle_crowd_token(target);
            }
        }
        if attack == Some(SourceAttackType::NORMAL)
            && source.is_some_and(|s| s != target)
            && self.world.alive[target as usize]
        {
            if let Some((count, p)) = self
                .target_element_runtime
                .stacks
                .get(&target)
                .filter(|s| s.count > 0)
                .map(|s| (s.count, s.plan.clone()))
            {
                // The incoming hit used the pre-consumption DEF. Then one
                // layer is removed and every surrounding ground enemy gains EP.
                self.target_element_set_stacks(target, count - 1, p.clone());
                for enemy in self.prefab_target_enemies(target, true) {
                    self.element_damage(target, enemy, 2, p.v("ep_damage_ratio"));
                }
            }
        }
        if let Some((owner, expected, ratio)) = self.target_element_runtime.aura_packet {
            if source == Some(owner) && target == expected && dtype == DamageType::Magical {
                self.element_add(owner, target, 3, amount.mul(ratio), ratio);
            }
        }
        let Some(owner) = source.filter(|&o| self.world.alive[o as usize]) else {
            return;
        };
        let Some(p) = self.prefab_target_plan(owner) else {
            return;
        };
        if p.kind == Kind::NeuralField
            && attack == Some(SourceAttackType::NORMAL)
            && dtype != DamageType::Elemental
            && self.world.alive[target as usize]
            && self.world.enemy[target as usize].is_some()
        {
            // Talent data, not the skill's independent per-second EP ratio.
            self.element_damage(owner, target, 1, p.talent["attack@ep_damage_ratio"]);
            let pos = self.world.pos[target as usize];
            let others: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    t != target
                        && self.world.alive[t as usize]
                        && self.target_side_matches(owner, t, 2)
                        && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                        && crate::route::distance(pos, self.world.pos[t as usize])
                            <= p.talent["range_radius"]
                })
                .collect();
            for enemy in others {
                self.element_damage(owner, enemy, 1, p.talent["ep_damage_ratio"]);
            }
        }
        if p.kind == Kind::FearField
            && amount > Fp::ZERO
            && self.world.alive[target as usize]
            && self.world.enemy[target as usize].is_some()
        {
            let prob = p.talent["prob"].mul(if self.prefab_target_active(owner) {
                p.v("talent_scale")
            } else {
                Fp::ONE
            });
            if self.active_extra_roll(prob) {
                self.literal_cc_status(owner, target, "sluggish", p.talent["sluggish"]);
            }
        }
    }

    pub(crate) fn target_element_tick(&mut self) {
        let now = self.play_time;
        let keys: Vec<_> = self.target_element_runtime.auras.keys().copied().collect();
        for key @ (owner, _) in keys {
            let a = self.target_element_runtime.auras[&key].clone();
            if !self.world.alive[owner as usize] || !self.world.alive[a.anchor as usize] {
                self.target_element_runtime.auras.remove(&key);
                continue;
            }
            let mut next = a.next;
            while next <= now && next <= a.end {
                next += a.plan.v("interval");
                let pos = self.world.pos[a.anchor as usize];
                let targets: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(owner, t, 2)
                            && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET
                                == 0
                            && crate::route::distance(pos, self.world.pos[t as usize])
                                <= a.plan.v("range_radius")
                    })
                    .collect();
                for target in targets {
                    self.target_element_runtime.aura_packet =
                        Some((owner, target, a.plan.v("element_multiplier")));
                    self.deal_damage(
                        owner,
                        target,
                        self.world.stats[owner as usize]
                            .atk
                            .mul(a.plan.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.target_element_runtime.aura_packet = None;
                }
            }
            if let Some(s) = self.target_element_runtime.auras.get_mut(&key) {
                s.next = next;
            }
            if now >= a.end {
                self.target_element_runtime.auras.remove(&key);
            }
        }
        let owners: Vec<_> = self.target_element_runtime.fields.keys().copied().collect();
        for owner in owners {
            if !self.world.alive[owner as usize] || !self.prefab_target_active(owner) {
                continue;
            }
            let p = self.prefab_target_plan(owner).unwrap();
            let elapsed = now - self.target_element_runtime.fields[&owner].last;
            self.target_element_runtime
                .fields
                .get_mut(&owner)
                .unwrap()
                .last = now;
            if p.kind == Kind::NeuralField {
                for target in self.prefab_target_enemies(owner, false) {
                    if self.world.element[target as usize].until[1] > now {
                        self.world.element[target as usize].until[1] =
                            (self.world.element[target as usize].until[1]
                                - elapsed.mul(p.v("talent@ep_break_recover_speed")))
                            .max(now);
                    }
                }
            }
            let interval = p.v(if p.kind == Kind::FearField {
                "attack@interval"
            } else {
                "interval"
            });
            while self.target_element_runtime.fields[&owner].next <= now {
                self.target_element_runtime
                    .fields
                    .get_mut(&owner)
                    .unwrap()
                    .next += interval;
                if p.kind == Kind::FearField {
                    for target in self.prefab_target_enemies(owner, false) {
                        self.deal_damage(
                            owner,
                            target,
                            self.world.stats[owner as usize]
                                .atk
                                .mul(p.v("attack@atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                } else {
                    let marks: Vec<_> = self.target_element_runtime.fields[&owner]
                        .marks
                        .iter()
                        .copied()
                        .collect();
                    for target in marks {
                        if !self.world.alive[target as usize]
                            || self.world.element[target as usize].until[1..]
                                .iter()
                                .any(|&until| until > now)
                        {
                            self.target_element_runtime
                                .fields
                                .get_mut(&owner)
                                .unwrap()
                                .marks
                                .remove(&target);
                        } else {
                            // Once marked, leaving the attack range does not
                            // remove this clause: its text ends it at burst.
                            self.element_damage(owner, target, 1, p.v("ep_damage_ratio"));
                        }
                    }
                }
            }
        }
        let cages: Vec<_> = self.target_element_runtime.cages.keys().copied().collect();
        for cage in cages {
            let c = &self.target_element_runtime.cages[&cage];
            let held = self.live_hostiles().iter().any(|&t| {
                self.world.alive[t as usize] && self.world.blocked_by[t as usize] == Some(cage)
            });
            if !self.world.alive[cage as usize] || !held || c.end.is_some_and(|end| now >= end) {
                self.target_element_runtime.cages.remove(&cage);
                self.recycle_crowd_token(cage);
            }
        }
    }

    fn target_element_make_cage(&mut self, owner: Uid, target: Uid) {
        let cell = World::cell_of(self.world.pos[target as usize]);
        if self
            .level
            .tile(cell)
            .is_none_or(|tile| tile.height_type != 0)
        {
            return;
        }
        let existing = self
            .target_element_runtime
            .cages
            .iter()
            .find_map(|(&uid, c)| {
                (c.owner == owner
                    && self.world.alive[uid as usize]
                    && self.world.op[uid as usize]
                        .as_ref()
                        .is_some_and(|o| o.tile == cell))
                .then_some(uid)
            });
        let cage = if let Some(uid) = existing {
            let c = self.target_element_runtime.cages.get_mut(&uid).unwrap();
            c.hits = 0;
            c.end = None;
            self.world.hp[uid as usize] = self.world.stats[uid as usize].max_hp;
            self.set_crowd_token_end(uid, None);
            uid
        } else {
            let direction = self.world.op[owner as usize].as_ref().unwrap().range_dir;
            let p = crate::crowd_summons::Plan {
                kind: crate::crowd_summons::Kind::EphemeralMelee,
                ..Default::default()
            };
            let Some(uid) = self.spawn_crowd_token(owner, cell, direction, &p, None) else {
                return;
            };
            self.target_element_runtime.cages.insert(
                uid,
                Cage {
                    owner,
                    hits: 0,
                    end: None,
                },
            );
            uid
        };
        let targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(owner, t, 2)
                    && World::cell_of(self.world.pos[t as usize]) == cell
                    && self.world.enemy[t as usize].is_some_and(|e| !e.flying && !e.unblockable)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_BLOCK_FREE == 0
            })
            .collect();
        let capacity: i64 = targets
            .iter()
            .map(|&t| self.world.enemy[t as usize].unwrap().block_cost)
            .sum();
        let old: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| self.world.blocked_by[t as usize] == Some(cage))
            .collect();
        for enemy in old {
            self.release_block(enemy);
        }
        self.world.blocker[cage as usize] = Some(Blocker { capacity, used: 0 });
        for enemy in targets {
            if self.world.blocked_by[enemy as usize].is_some() {
                self.release_block(enemy);
            }
            self.add_blockee(cage, enemy);
        }
    }

    pub(super) fn target_element_finish(&mut self, owner: Uid, why: &str) {
        // Buff expiration can precede the ordinary per-frame effect slot.
        // Settle a tick due exactly at the duration boundary before detaching.
        if self.target_element_runtime.fields.contains_key(&owner)
            && !matches!(why, "owner_dead" | "retreat" | "fake_death")
        {
            self.target_element_tick();
        }
        self.target_element_runtime.fields.remove(&owner);
        if let Some(p) = self
            .prefab_target_plan(owner)
            .filter(|p| p.kind == Kind::NeuralField)
        {
            let end = self.play_time + p.v("phatm2_s_3[token_cooldown].interval");
            let cages: Vec<_> = self
                .target_element_runtime
                .cages
                .iter()
                .filter_map(|(&uid, c)| (c.owner == owner).then_some(uid))
                .collect();
            for uid in cages {
                self.target_element_runtime.cages.get_mut(&uid).unwrap().end = Some(end);
                self.set_crowd_token_end(uid, Some(end));
            }
        }
        if matches!(why, "owner_dead" | "retreat" | "fake_death") {
            self.target_element_runtime
                .auras
                .retain(|&(o, _), _| o != owner);
            if let Some(b) = self
                .target_element_runtime
                .stacks
                .remove(&owner)
                .and_then(|s| s.buff)
            {
                self.remove_buff(b, "literal_erosion_owner_left");
            }
        }
    }

    /// [STUB phatm2_s_3[die]/KillTokens] The passive owner's departure
    /// destroys its cages. Only an ordinary skill end grants the extra 30 s.
    pub(crate) fn target_element_departure(&mut self, uid: Uid) {
        self.target_element_runtime
            .auras
            .retain(|&(owner, anchor), _| owner != uid && anchor != uid);
        self.target_element_runtime.fields.remove(&uid);
        for field in self.target_element_runtime.fields.values_mut() {
            field.marks.remove(&uid);
        }
        if let Some(buff) = self
            .target_element_runtime
            .stacks
            .remove(&uid)
            .and_then(|s| s.buff)
        {
            self.remove_buff(buff, "literal_erosion_owner_left");
        }
        // Remove logical ownership before ordinary token recycling can call
        // back into this departure hook for the same token.
        self.target_element_runtime.cages.remove(&uid);
        let cages: Vec<_> = self
            .target_element_runtime
            .cages
            .iter()
            .filter_map(|(&cage, state)| (state.owner == uid).then_some(cage))
            .collect();
        for cage in cages {
            self.target_element_runtime.cages.remove(&cage);
            self.recycle_crowd_token(cage);
        }
    }
}
