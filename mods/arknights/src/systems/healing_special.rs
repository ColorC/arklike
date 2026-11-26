//! [STUB AbilityParallelGroup/RangedHeal/ProjectileToTileAbility]
//! Literal compound clauses from skill descriptions and level blackboards.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind, Payload, Sink},
    fp::Fp,
    healing_special::Plan,
    world::Uid,
};
use std::collections::BTreeMap;
#[derive(Clone)]
pub(crate) struct Zone {
    source: Uid,
    origin: (Fp, Fp),
    direction: (Fp, Fp),
    start: Fp,
    next: Fp,
    atk: Fp,
    plan: Plan,
    held: BTreeMap<Uid, u32>,
}
impl<S: Sink> Battle<S> {
    /// [STUB ProjectileAuraAbility] S2 carriers share their actual expiry.
    pub(crate) fn healing_has_friendly_alchemy(&self,o:Uid)->bool{
        self.healing_runtime.zones.iter().any(|z|self.world.side[z.source as usize]==self.world.side[o as usize]&&matches!(z.plan,Plan::Zone{duration,extend,..}if self.play_time<=z.start+duration+extend))
    }

    pub(crate) fn healing_special_ready(&self, owner: Uid) -> bool {
        match self.healing_plan(owner).and_then(|p| p.special.clone()) {
            Some(Plan::HitHeal { .. }) => {
                self.select_operator_target(owner).is_some()
                    && self.world.op_cast[owner as usize].is_none()
                    && self.normal_attack_ready(owner, false, false)
            }
            _ => true,
        }
    }
    fn healing_direction(&self, owner: Uid) -> (Fp, Fp) {
        use crate::snapshot::Direction;
        match self.world.op[owner as usize].as_ref().unwrap().range_dir {
            Direction::Left => (-Fp::ONE, Fp::ZERO),
            Direction::Right => (Fp::ONE, Fp::ZERO),
            Direction::Up => (Fp::ZERO, Fp::ONE),
            Direction::Down => (Fp::ZERO, -Fp::ONE),
        }
    }
    pub(crate) fn cast_healing_special(&mut self, owner: Uid) -> bool {
        let Some(p) = self.healing_plan(owner) else {
            return false;
        };
        let Some(mut special) = p.special.clone() else {
            return false;
        };
        let u = owner as usize;
        let atk = self.world.stats[u].atk;
        if let Plan::Zone { extend, .. } = &mut special {
            *extend=self.aura_alchemy_extend(owner);
            let mut scope = (*p).clone();
            scope.include_full = true;
            scope.allow_heal_free = true;
            scope.targets = usize::MAX;
            if !self
                .healing_targets(owner, &scope)
                .into_iter()
                .any(|t| t != owner && self.world.unit_meta[t as usize].actual_character)
            {
                *extend = Fp::ZERO;
            }
        }
        match special.clone() {
            Plan::HitHeal { attack, heal } => {
                if let Some((enemy, ..)) = self.select_operator_target(owner) {
                    self.deal_damage(
                        owner,
                        enemy,
                        atk.mul(attack),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
                let mut scope = (*p).clone();
                scope.targets = 1;
                if let Some(target) = self.healing_targets(owner, &scope).first().copied() {
                    self.heal(owner, target, atk.mul(heal));
                }
                self.world.attack[u].as_mut().unwrap().timer.next();
                self.gain_sp(owner, 2);
            }
            Plan::Beam { heal, .. } => {
                let dir = self.healing_direction(owner);
                let pos = self.world.pos[u];
                // Assumption: unspecified flight time settles at the first
                // collider in the authored straight, one-tile-wide skill range.
                let reach = self.ops[self.world.op[u].as_ref().unwrap().template as usize]
                    .skill_range
                    .as_ref()
                    .map(|r| {
                        r.iter()
                            .map(|&(r, c)| r.abs().max(c.abs()))
                            .max()
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                let target = self
                    .world
                    .registered_units
                    .iter()
                    .copied()
                    .filter_map(|t| {
                        if t == owner
                            || !self.world.alive[t as usize]
                            || self.world.unit_meta[t as usize].category & 1 == 0
                        {
                            return None;
                        }
                        let d = (
                            self.world.pos[t as usize].0 - pos.0,
                            self.world.pos[t as usize].1 - pos.1,
                        );
                        let forward = d.0.mul(dir.0) + d.1.mul(dir.1);
                        let sideways = (d.0.mul(dir.1) - d.1.mul(dir.0)).abs();
                        (forward > Fp::ZERO
                            && forward <= Fp::from_int(i64::from(reach))
                            && sideways < Fp::from_data(0.5))
                        .then_some((forward, t))
                    })
                    .min()
                    .map(|(_, t)| t);
                if let Some(t) = target.filter(|&t| {
                    self.world.side[t as usize] == self.world.side[u]
                        && self.world.op[t as usize].is_some()
                        && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE == 0
                }) {
                    self.heal(owner, t, atk.mul(heal));
                }
            }
            Plan::ChainHot {
                loss,
                hot,
                duration,
                self_scale,
            } => {
                self.world.hp[u] = self.world.hp[u].mul(Fp::ONE - loss);
                let mut scope = (*p).clone();
                scope.targets = 3;
                scope.chain = true;
                scope.scale = Fp::ONE;
                let mut targets = self.healing_targets(owner, &scope);
                if targets.contains(&owner) {
                    // The owner's documented talent permits one additional,
                    // undiminished link when the chain reaches the owner.
                    scope.targets = 4;
                    targets = self.healing_targets(owner, &scope);
                }
                let mut scale = Fp::ONE;
                let mut previous = None;
                for target in targets {
                    if previous.is_some() && previous != Some(owner) {
                        scale = scale.mul(Fp::from_data(0.75));
                    }
                    self.heal(
                        owner,
                        target,
                        atk.mul(scale)
                            .mul(if target == owner { self_scale } else { Fp::ONE }),
                    );
                    self.healing_runtime
                        .hots
                        .retain(|s| s.source != owner || s.target != target);
                    self.healing_runtime
                        .hots
                        .push(super::healing_skill::HotState {
                            source: owner,
                            target,
                            atk,
                            plan: crate::healing_skill::Hot {
                                scale: hot,
                                low_scale: hot,
                                duration,
                                interval: Fp::ONE,
                                element: false,
                            },
                            next: self.play_time + Fp::ONE,
                            end: self.play_time + duration,
                        });
                    let id = self.buffs.register(BuffSpec::simple(
                        "healing_camouflage",
                        SourceKind::Skill,
                        Some(duration),
                        vec![],
                    ));
                    self.add_buff(id, target, Some(owner));
                    previous = Some(target);
                }
            }
            Plan::Zone { .. } => {
                // Assumption without an explicit input tile: aim at the nearest
                // in-range ground enemy, or the caster tile on an empty field.
                let origin = self
                    .select_operator_targets(owner, usize::MAX)
                    .into_iter()
                    .filter(|&t| self.world.enemy[t as usize].is_none_or(|e| !e.flying))
                    .min_by_key(|&t| {
                        (
                            crate::route::distance(self.world.pos[u], self.world.pos[t as usize]),
                            t,
                        )
                    })
                    .map_or(self.world.pos[u], |t| self.world.pos[t as usize]);
                self.healing_runtime.zones.push(Zone {
                    source: owner,
                    origin,
                    direction: self.healing_direction(owner),
                    start: self.play_time,
                    next: self.play_time + Fp::ONE,
                    atk,
                    plan: special,
                    held: BTreeMap::new(),
                });
            }
        }
        let s = self.skill_state(owner).unwrap();
        let skill_id = self.ops[s.def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let r = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(r), None, || Payload::SkillEnd {
            skill_id,
            reason: "heal_complete",
        });
        self.env_skill_event(owner, false);
        true
    }
    fn zone_geometry(&self, z: &Zone) -> ((Fp, Fp), Fp) {
        // Assumption for unspecified expansion units: bb value is radial
        // growth per second, for the same remaining_time as the movement.
        let Plan::Zone {
            speed,
            moving,
            radius,
            growth,
            ..
        } = z.plan
        else {
            unreachable!()
        };
        let age = (self.play_time - z.start).max(Fp::ZERO).min(moving);
        let shift = age.mul(speed);
        (
            (
                z.origin.0 + z.direction.0.mul(shift),
                z.origin.1 + z.direction.1.mul(shift),
            ),
            radius + age.mul(growth),
        )
    }
    fn zone_contains(&self, z: &Zone, target: Uid) -> bool {
        let (centre, radius) = self.zone_geometry(z);
        self.world.alive[target as usize]
            && self.world.enemy[target as usize].is_none_or(|e| !e.flying)
            && crate::route::distance(centre, self.world.pos[target as usize]) <= radius
    }
    pub(crate) fn tick_healing_zones(&mut self) {
        let count = self.healing_runtime.zones.len();
        for _ in 0..count {
            let mut z = self.healing_runtime.zones.remove(0);
            // Modifier callbacks during this carrier's pulse still see its
            // active field, including the heal reduction on enemy self-heals.
            let visible = self.healing_runtime.zones.len();
            self.healing_runtime.zones.push(z.clone());
            let Plan::Zone {
                duration,
                extend,
                damage,
                heal,
                hp_regen,
                ratio_regen,
                ..
            } = z.plan
            else {
                unreachable!()
            };
            let end = z.start + duration + extend;
            let mut enemies: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| self.zone_contains(&z, t))
                .collect();
            if self.play_time > end {
                enemies.clear();
            }
            for &t in &enemies {
                if !z.held.contains_key(&t) {
                    let b = BuffSpec::simple(
                        "alchemy_healing_reduction",
                        SourceKind::Skill,
                        None,
                        vec![
                            (Attr::HpRecoveryPerSec, FormulaItem::Multiplier, hp_regen),
                            (
                                Attr::HpRecoveryPerSecByMaxHpRatio,
                                FormulaItem::Multiplier,
                                ratio_regen,
                            ),
                        ],
                    );
                    let id = self.buffs.register(b);
                    if let Some(id) = self.add_buff(id, t, Some(z.source)) {
                        z.held.insert(t, id);
                    }
                }
            }
            for t in z
                .held
                .keys()
                .copied()
                .filter(|t| !enemies.contains(t))
                .collect::<Vec<_>>()
            {
                if let Some(id) = z.held.remove(&t) {
                    if !self.buffs.insts[id as usize].finished {
                        self.remove_buff(id, "alchemy_range_exit");
                    }
                }
            }
            while crate::nodes::Cmp::Ge.test_source(self.play_time, z.next, true) && z.next <= end {
                for &t in &enemies {
                    self.deal_damage(
                        z.source,
                        t,
                        z.atk.mul(damage),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
                for t in self.live_ops.clone() {
                    if self.zone_contains(&z, t) {
                        self.heal(z.source, t, z.atk.mul(heal));
                    }
                }
                z.next += Fp::ONE;
            }
            self.healing_runtime.zones.remove(visible);
            if self.play_time <= end {
                self.healing_runtime.zones.push(z);
            }
        }
    }
    pub(crate) fn healing_received_scale(&self, target: Uid) -> Fp {
        self.healing_runtime
            .zones
            .iter()
            .filter(|z| {
                let live = match z.plan {
                    Plan::Zone {
                        duration, extend, ..
                    } => crate::nodes::Cmp::Le.test_source(
                        self.play_time,
                        z.start + duration + extend,
                        true,
                    ),
                    _ => false,
                };
                live && self.zone_contains(z, target)
                    && self.world.side[target as usize] != self.world.side[z.source as usize]
            })
            .filter_map(|z| match z.plan {
                Plan::Zone { heal_received, .. } => Some(Fp::ONE - heal_received),
                _ => None,
            })
            .min()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn healing_camouflaged(&self, target: Uid) -> bool {
        // [STUB AbnormalImmune/CAMOUFLAGE] A normal concealment immunity
        // temporarily suppresses this marker-based provider as well.
        self.buffs.owner_immune(target)&crate::buff::ABN_CAMOUFLAGE==0 && !self.world.blocked_by.iter().any(|&b| b == Some(target))
            && self
                .buffs
                .by_owner
                .get(target as usize)
                .is_some_and(|buffs| {
                    buffs.iter().any(|&id| {
                        !self.buffs.insts[id as usize].finished
                            && self.buffs.insts[id as usize].enabled
                            && self.buffs.spec_of(id).key == "healing_camouflage"
                    })
                })
    }
}
