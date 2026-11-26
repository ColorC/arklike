//! [STUB ListenAmmoConsumeAbility/CheckContainsBuff/AOEDamage]
//! Only real consumption and projectile hit stages enter these shared hosts.
use crate::{
    battle::Battle,
    data::DamageType,
    equipment_attack_hosts::Kind as Host,
    equipment_projectile_hosts::Kind,
    event::Sink,
    fp::Fp,
    world::Uid,
};

impl<S: Sink> Battle<S> {
    fn equipment_projectile_plans(&self, o: Uid) -> Vec<Kind> {
        self.world.op[o as usize]
            .as_ref()
            .map(|op| {
                self.ops[op.template as usize]
                    .equipment_attack_hosts
                    .iter()
                    .filter_map(|p| match &p.kind {
                        Host::Projectile(k) => Some(k.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn equipment_projectile_splash(
        &mut self,
        o: Uid,
        center: Uid,
        radius: Fp,
        scale: Fp,
        stun: Option<Fp>,
    ) {
        let pos = self.world.pos[center as usize];
        let targets: Vec<_> = self.live_hostiles().iter()
            .chain(self.live_ops.iter())
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] != self.world.side[o as usize]
                    && crate::route::distance(pos, self.world.pos[t as usize]) <= radius
            })
            .collect();
        for t in targets {
            // AOEDamage._attackType=NORMAL is a packet classification; it
            // never emits another normal spell or consumes another ammo round.
            self.deal_normal_damage_ex(
                o,
                t,
                self.world.stats[o as usize].atk.mul(scale),
                DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
            if let Some(duration) = stun {
                self.literal_cc_status(o, t, "stun", duration);
            }
        }
    }
    pub(crate) fn equipment_projectile_ammo_consumed(&mut self, consumer: Uid, count: u32) {
        if count == 0
            || !self.world.alive[consumer as usize]
            || !self.world.unit_meta[consumer as usize].actual_character
            || self.world.unit_meta[consumer as usize].token_host.is_some()
        {
            return;
        }
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || self.world.side[o as usize] != self.world.side[consumer as usize]
            {
                continue;
            }
            for p in self.equipment_projectile_plans(o) {
                let Kind::AmmoBombardment {
                    heal,
                    chance,
                    scale,
                    radius,
                } = p
                else {
                    continue;
                };
                // ListenAmmoConsumeAbility stores the actual consumed count;
                // self/target templates each Loop exactly `times` times.
                for _ in 0..count {
                    self.heal(o, o, self.world.stats[o as usize].max_hp.mul(heal));
                }
                let mut successes = 0;
                for _ in 0..count {
                    self.rng_rolls += 1;
                    if self.rng.next_f64() < chance {
                        successes += 1;
                    }
                }
                if successes == 0 {
                    continue;
                }
                // CreateBuffInRange uses the consumer's attack range; the
                // TalentBomb selector subsequently picks one marked enemy.
                let mut candidates: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.world.side[t as usize] != self.world.side[o as usize]
                            && self.multi_target_in_range(consumer, t)
                    })
                    .collect();
                candidates.sort_by(|&a, &b| {
                    crate::selector_source::weighted_compare(
                        &crate::selector_source::WeightedTarget {
                            target: a,
                            prior_weight: Fp::ZERO,
                            weight: self.selector_weight(a, o, 4),
                        },
                        &crate::selector_source::WeightedTarget {
                            target: b,
                            prior_weight: Fp::ZERO,
                            weight: self.selector_weight(b, o, 4),
                        },
                        crate::selector_source::weight_gap(4),
                        1_000_000,
                    )
                });
                // [STUB MultiRangedAttack] The literal “立即” clause settles
                // this bombardment now with its authored projectile footprint;
                // it does not fabricate flight or an additional spell clock.
                if let Some(&target) = candidates.first() {
                    for _ in 0..successes {
                        self.equipment_projectile_splash(o, target, radius, scale, None);
                    }
                }
            }
        }
    }
}
