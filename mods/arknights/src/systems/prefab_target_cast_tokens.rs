//! [STUB AnimatedActionToTargetAbility/TokenOrHostSelector]
//! Target casts share the ordinary summon, damage, healing and bubble hosts.
use crate::{
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_target_cast::{Kind, Plan},
    world::{Uid, World},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Runtime {
    costs: BTreeMap<Uid, Cost>,
    casts: BTreeMap<Uid, u32>,
    shields: BTreeMap<Uid, u32>,
    bubble_next: BTreeMap<Uid, crate::world::PeriodicTimer>,
}
struct Cost {
    start: Fp,
    end: Fp,
    total: i64,
    given: i64,
}

impl<S: Sink> Battle<S> {
    fn target_tokens_owned(&self, owner: Uid) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(owner)
            })
            .collect()
    }

    fn target_tokens_scope(&self, source: Uid, target: Uid) -> bool {
        let Some(op) = self.world.op[source as usize].as_ref() else {
            return false;
        };
        let c = World::cell_of(self.world.pos[target as usize]);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let i = (c.row * self.level.width + c.col) as usize;
        op.range_bits
            .get(i / 64)
            .is_some_and(|b| b & (1u64 << (i % 64)) != 0)
    }

    fn target_tokens_gain_cost(&mut self, owner: Uid, amount: i64) {
        if amount <= 0 {
            return;
        }
        let pre = self.cost;
        self.cost = (pre + amount).min(self.level.options.max_cost.max(pre));
        if pre != self.cost {
            self.emit_cost_change(Some(owner), "literal_target_token_cost", pre, self.cost);
        }
    }

    fn target_tokens_cost_tick(&mut self, owner: Uid) {
        let Some(c) = self.target_tokens_runtime.costs.get_mut(&owner) else {
            return;
        };
        let elapsed = (self.play_time - c.start).clamp(Fp::ZERO, c.end - c.start);
        // The description says gradually. Spread the authored integer total
        // evenly over the skill, paying a point whenever its fraction is met.
        let paid = Fp::from_int(c.total)
            .mul(elapsed)
            .div(c.end - c.start)
            .floor_int();
        let delta = paid - c.given;
        c.given = paid;
        self.target_tokens_gain_cost(owner, delta);
    }

    pub(crate) fn target_tokens_cast(&mut self, owner: Uid, p: &Plan) {
        match p.kind {
            Kind::ReinforcementShields => {
                let count = self.target_tokens_runtime.casts.entry(owner).or_default();
                let total = (p.v("cost")
                    + p.v("cost_per_add").mul(Fp::from_int(i64::from(*count))))
                .min(p.v("cost_add_max"))
                .floor_int();
                *count += 1;
                self.target_tokens_runtime.costs.insert(
                    owner,
                    Cost {
                        start: self.play_time,
                        end: self.play_time + p.duration,
                        total,
                        given: 0,
                    },
                );
                let centres = self.target_tokens_owned(owner);
                let friends: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.world.side[t as usize] == self.world.side[owner as usize]
                            && self.world.motion[t as usize].mode == 0
                            && self.world.abnormal[t as usize] & crate::buff::ABN_ALLY_TARGET_FREE
                                == 0
                            && centres
                                .iter()
                                .any(|&token| self.target_tokens_scope(token, t))
                    })
                    .collect();
                for target in friends {
                    // “不叠加”: a new cast replaces the remaining shield count.
                    self.target_tokens_runtime
                        .shields
                        .insert(target, p.v("shield_cnt").floor_int() as u32);
                }
            }
            Kind::TokenSelfDestruct => {
                self.target_tokens_gain_cost(owner, p.v("cost").floor_int());
                for token in self.target_tokens_owned(owner) {
                    self.target_token_blast(owner, token, p, true);
                    // A self-destroyed tactical summon follows the ordinary
                    // 15-second tactical-point refresh path.
                    self.finish_unit(token, None, "literal_token_self_destruct");
                }
            }
            Kind::OtterDetonate => {
                for token in self.target_tokens_owned(owner) {
                    self.target_token_blast(owner, token, p, false);
                    self.recycle_crowd_token(token);
                    self.summon_gain(owner, 1);
                }
            }
            Kind::ServantRecall => {
                let tokens = self.target_tokens_owned(owner);
                let mut places: Vec<_> = tokens
                    .iter()
                    .filter_map(|&token| {
                        self.world.op[token as usize]
                            .as_ref()
                            .map(|op| (op.tile, op.range_dir))
                    })
                    .collect();
                if places.is_empty() {
                    if let Some(cell) = self.summon_free_cells(owner, 1).first().copied() {
                        places.push((
                            cell,
                            self.world.op[owner as usize].as_ref().unwrap().range_dir,
                        ));
                    }
                }
                for token in tokens {
                    self.recycle_crowd_token(token);
                }
                let summon = crate::crowd_summons::Plan {
                    kind: crate::crowd_summons::Kind::Necras,
                    ..Default::default()
                };
                for (cell, direction) in places {
                    // Resummoning creates fresh servants; the new real entity
                    // receives the same spawn passive as a talent summon.
                    self.spawn_crowd_token(owner, cell, direction, &summon, None);
                }
            }
            _ => {}
        }
    }

    fn target_token_blast(&mut self, owner: Uid, token: Uid, p: &Plan, cross: bool) {
        let centre = World::cell_of(self.world.pos[token as usize]);
        // Authored AOEDamage: x-5 is centre + cardinal neighbours (Mitm),
        // and the otter skill's x-4 is the surrounding 3x3 including centre.
        let targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                let c = World::cell_of(self.world.pos[target as usize]);
                let dr = (c.row - centre.row).abs();
                let dc = (c.col - centre.col).abs();
                self.world.alive[target as usize]
                    && self.target_side_matches(owner, target, 2)
                    && self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && if cross {
                        dr + dc <= 1
                            && self.world.motion[target as usize].mode == 0
                            && !self.world.enemy[target as usize].is_some_and(|e| e.flying)
                    } else {
                        dr <= 1 && dc <= 1
                    }
            })
            .collect();
        let scale = p.v(if cross {
            "aoe_damage_scale"
        } else {
            "atk_scale"
        });
        for target in targets {
            self.deal_damage(
                owner,
                target,
                self.world.stats[owner as usize].atk.mul(scale),
                if cross {
                    DamageType::Physical
                } else {
                    DamageType::Magical
                },
                Fp::ZERO,
                Fp::ZERO,
            );
            if !cross && self.world.alive[target as usize] {
                self.literal_cc_status(owner, target, "stun", p.v("stun"));
            }
        }
    }

    /// Runs at spawn completion and after the shared servant upgrade host.
    pub(crate) fn target_tokens_spawned(&mut self, owner: Uid, token: Uid) {
        let Some(p) = self
            .prefab_target_plan(owner)
            .filter(|p| p.kind == Kind::ServantRecall)
        else {
            return;
        };
        let centre = self.world.pos[token as usize];
        let targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                self.world.alive[target as usize]
                    && self.target_side_matches(owner, target, 2)
                    && self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && crate::route::distance(centre, self.world.pos[target as usize])
                        <= p.v("range_radius")
            })
            .collect();
        for target in targets {
            self.deal_damage(
                owner,
                target,
                self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
    pub(crate) fn target_tokens_upgraded(&mut self, owner: Uid, token: Uid) {
        self.target_tokens_spawned(owner, token);
    }

    /// The servant talent says any enemy defeated in range, including one
    /// killed by another ally. The normal killer callback handles owner kills.
    pub(crate) fn target_tokens_enemy_died(&mut self, victim: Uid, killer: Option<Uid>) {
        for owner in self.live_ops.clone() {
            if killer == Some(owner)
                || !self.world.alive[owner as usize]
                || self.skill_state(owner).is_none()
            {
                continue;
            }
            if self
                .prefab_target_plan(owner)
                .is_some_and(|p| p.kind == Kind::ServantRecall)
            {
                self.crowd_summons_on_kill(owner, victim);
            }
        }
    }

    /// Count-based shields consume one positive packet of any damage type,
    /// matching damage_block_once's unfiltered BlockDamage node.
    pub(crate) fn target_tokens_absorb(&mut self, target: Uid, amount: Fp) -> Fp {
        if amount <= Fp::ZERO {
            return Fp::ZERO;
        }
        let Some(count) = self.target_tokens_runtime.shields.get_mut(&target) else {
            return Fp::ZERO;
        };
        if *count == 0 {
            return Fp::ZERO;
        }
        *count -= 1;
        amount
    }

    pub(crate) fn tick_target_tokens(&mut self) {
        let owners: Vec<_> = self.target_tokens_runtime.costs.keys().copied().collect();
        for owner in owners {
            if !self.world.alive[owner as usize] {
                self.target_tokens_runtime.costs.remove(&owner);
                continue;
            }
            let end = self.target_tokens_runtime.costs[&owner].end;
            if self.prefab_target_active(owner) || self.play_time >= end {
                self.target_tokens_cost_tick(owner);
            }
            if self.play_time >= end || !self.prefab_target_active(owner) {
                self.target_tokens_runtime.costs.remove(&owner);
            }
        }
        self.target_tokens_runtime
            .shields
            .retain(|&target, count| self.world.alive[target as usize] && *count > 0);
        for owner in self.live_ops.clone() {
            if !self.world.alive[owner as usize] || self.skill_state(owner).is_none() {
                continue;
            }
            let Some(p) = self
                .prefab_target_plan(owner)
                .filter(|p| p.kind == Kind::BubbleRelay && p.talent.contains_key("interval") && p.talent.contains_key("max_target_shield"))
            else {
                continue;
            };
            let Some(&ratio) = p.talent.get("damage_resistance") else {
                continue;
            };
            let Some(attack) = self.world.attack[owner as usize] else {
                continue;
            };
            let period = attack.timer.period;
            let clock = self
                .target_tokens_runtime
                .bubble_next
                .entry(owner)
                .or_insert(crate::world::PeriodicTimer {
                    period,
                    remaining: period,
                });
            if clock.period != period {
                clock.reset_keep_past(period);
            }
            if !clock.update(self.dt) {
                continue;
            }
            clock.next();
            let mut targets = self.target_bubble_allies(owner);
            targets.retain(|&target| self.target_tokens_scope(owner, target));
            let count = p
                .talent
                .get("max_target_shield")
                .copied()
                .unwrap_or(Fp::ONE)
                .floor_int()
                .max(0) as usize;
            for target in targets.into_iter().take(count) {
                // Talent interval is the authored delay from enemy damage to
                // popping; the grant cadence is the current attack interval.
                self.target_add_bubble(
                    owner,
                    target,
                    ratio,
                    p.talent.get("heal_scale").copied().unwrap_or(Fp::ZERO),
                    p.talent["interval"],
                );
            }
        }
    }

    fn target_bubble_allies(&self, owner: Uid) -> Vec<Uid> {
        let mut targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[owner as usize]
                    && self.world.abnormal[t as usize] & crate::buff::ABN_ALLY_TARGET_FREE == 0
                    && !self.healing_runtime.bubbles.contains_key(&t)
            })
            .collect();
        // The asset selects lowest HP ratio; UID resolves equal ratios.
        targets.sort_by_key(|&t| {
            (
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                t,
            )
        });
        targets
    }

    fn target_add_bubble(&mut self, owner: Uid, target: Uid, ratio: Fp, heal: Fp, delay: Fp) {
        self.healing_runtime
            .bubbles
            .entry(target)
            .or_insert(super::healing_modes::Bubble {
                source: owner,
                ratio,
                heal,
                break_at: None,
                delay,
            });
    }

    /// Called after a bubble's heal, before the next ordinary tick. The relay
    /// uses the same protection/delay/heal values and never stacks bubbles.
    pub(crate) fn target_tokens_bubble_broken(
        &mut self,
        owner: Uid,
        target: Uid,
        ratio: Fp,
        heal: Fp,
        delay: Fp,
    ) {
        if !self.prefab_target_active(owner)
            || !self
                .prefab_target_plan(owner)
                .is_some_and(|p| p.kind == Kind::BubbleRelay)
        {
            return;
        }
        let centre = World::cell_of(self.world.pos[target as usize]);
        let selected = self.target_bubble_allies(owner).into_iter().find(|&t| {
            let c = World::cell_of(self.world.pos[t as usize]);
            c != centre && (c.row - centre.row).abs() <= 1 && (c.col - centre.col).abs() <= 1
        });
        if let Some(t) = selected {
            self.target_add_bubble(owner, t, ratio, heal, delay);
        }
    }

    /// Tactical vehicles attack normally; the command centre does not. This
    /// preserves their different asset roles while sharing the refresh host.
    pub(crate) fn target_tokens_attack(&mut self, owner: Uid) -> bool {
        if let Some(host) = self.world.unit_meta[owner as usize].token_host {
            if self
                .prefab_target_plan(host)
                .is_some_and(|p| p.kind == Kind::TokenSelfDestruct)
            {
                self.op_cooldown_tick(owner);
                if !self.normal_attack_ready(owner, false, false) {
                    return true;
                }
                if let Some(target) = self.select_operator_targets(owner, 1).first().copied() {
                    self.world.attack[owner as usize]
                        .as_mut()
                        .unwrap()
                        .timer
                        .next();
                    self.deal_normal_damage_ex(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk,
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                        false,
                    );
                }
                return true;
            }
        }
        if !self.prefab_target_active(owner)
            || !self
                .prefab_target_plan(owner)
                .is_some_and(|p| p.kind == Kind::BubbleRelay)
        {
            return false;
        }
        self.op_cooldown_tick(owner);
        if !self.normal_attack_ready(owner, false, false) {
            return true;
        }
        let mut targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[owner as usize]
                    && self.world.abnormal[t as usize]
                        & (crate::buff::ABN_ALLY_TARGET_FREE | crate::buff::ABN_HEAL_FREE)
                        == 0
                    && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                    && self.target_tokens_scope(owner, t)
            })
            .collect();
        targets.sort_by_key(|&t| {
            (
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                t,
            )
        });
        if let Some(&target) = targets.first() {
            self.world.attack[owner as usize]
                .as_mut()
                .unwrap()
                .timer
                .next();
            // The abjurer trait explicitly switches attacks to 75%-ATK heals
            // during skills; the ordinary support attack remains outside it.
            self.heal(
                owner,
                target,
                self.world.stats[owner as usize]
                    .atk
                    .mul(Fp::from_data(0.75)),
            );
            self.gain_sp(owner, 2);
        }
        true
    }

    pub(crate) fn target_tokens_finish(&mut self, owner: Uid, reason: &str) {
        if reason == "time_up" && self.world.alive[owner as usize] {
            if let Some(c) = self.target_tokens_runtime.costs.get_mut(&owner) {
                let delta = c.total - c.given;
                c.given = c.total;
                self.target_tokens_gain_cost(owner, delta);
            }
        }
        self.target_tokens_runtime.costs.remove(&owner);
    }

    pub(crate) fn target_tokens_departure(&mut self, owner: Uid) {
        if self.world.unit_meta[owner as usize].token_host.is_none()
            && self.prefab_target_plan(owner).is_some_and(|p| {
                matches!(
                    p.kind,
                    Kind::ReinforcementShields
                        | Kind::TokenSelfDestruct
                        | Kind::ServantRecall
                        | Kind::OtterDetonate
                )
            })
        {
            // Target casts use summon stock without entering an ongoing
            // crowd-summon skill. Release their field entities even when no
            // skill is active, then restore that deck for a later deployment.
            for token in self.target_tokens_owned(owner) {
                self.recycle_crowd_token(token);
            }
            self.summon_gain(owner, u32::MAX);
        }
        self.target_tokens_runtime.costs.remove(&owner);
        self.target_tokens_runtime.casts.remove(&owner);
        self.target_tokens_runtime.bubble_next.remove(&owner);
        self.target_tokens_runtime.shields.remove(&owner);
        self.healing_runtime
            .bubbles
            .retain(|_, b| b.source != owner);
    }
}
