//! [STUB BasicSkill/ReplacementSkill] Literal fixed cloud, heal and finite barrier.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    instant_damage::Plan,
    instant_damage_remaining::Effect,
    world::Uid,
};
use std::collections::BTreeMap;

struct Cloud {
    source: Uid,
    centre: (Fp, Fp),
    damage: Fp,
    next: Fp,
    end: Fp,
    members: BTreeMap<Uid, Vec<u32>>,
}
#[derive(Default)]
pub struct Runtime {
    clouds: Vec<Cloud>,
}

impl<S: Sink> Battle<S> {
    fn remaining_heal_target(&self, owner: Uid) -> Option<Uid> {
        // Assumption: ordinary single-target healing priority (lowest HP ratio),
        // with no target at full HP or with the ordinary unhealable flags.
        self.healing_targets(
            owner,
            &crate::healing_skill::Plan {
                targets: 1,
                ..Default::default()
            },
        )
        .first()
        .copied()
    }

    pub(crate) fn instant_remaining_ready(&self, owner: Uid, plan: &Plan) -> bool {
        match plan.remaining.expect("remaining instant effect") {
            Effect::Spores { .. } => !self.select_operator_targets(owner, 1).is_empty(),
            Effect::Barrier { next_heal, .. } => {
                self.remaining_heal_target(owner).is_some()
                    && (!next_heal
                        || (self.world.op_cast[owner as usize].is_none()
                            && self.normal_attack_ready(owner, false, false)))
            }
        }
    }

    pub(crate) fn cast_instant_remaining(&mut self, owner: Uid, plan: &Plan) -> bool {
        let atk = self.world.stats[owner as usize].atk;
        match plan.remaining.expect("remaining instant effect") {
            Effect::Spores { duration } => {
                let Some(&target) = self.select_operator_targets(owner, 1).first() else {
                    return false;
                };
                // Assumption: the unstated bottle travel is immediate, its cloud
                // radius is 1.1 tiles; cast-time ATK is snapshotted and the fixed
                // cloud survives caster withdrawal.
                // Text: 每秒…法术伤害; BB: atk_scale / projectile_delay_time.
                let mut cloud = Cloud {
                    source: owner,
                    centre: self.world.pos[target as usize],
                    damage: atk.mul(plan.scale),
                    next: self.play_time + Fp::ONE,
                    end: self.play_time + duration,
                    members: BTreeMap::new(),
                };
                self.sync_instant_cloud(&mut cloud);
                self.instant_remaining_runtime.clouds.push(cloud);
            }
            Effect::Barrier {
                duration, defense, ..
            } => {
                let Some(target) = self.remaining_heal_target(owner) else {
                    return false;
                };
                self.heal(owner, target, atk);
                // Text: 吸收攻击力 atk_scale 的伤害, without a damage-type limit.
                // Assumption: reapplication replaces the pool and duration.
                self.grant_healing_shield(
                    owner,
                    target,
                    atk.mul(plan.scale),
                    atk.mul(plan.scale),
                    duration,
                    None,
                );
                if let Some(defense) = defense {
                    // Text: 同时使目标防御力+def%; ends with the barrier,
                    // including depletion, replacement and target withdrawal.
                    if let Some(buff) = self.literal_cc_modifier(
                        owner,
                        target,
                        "instant_remaining_barrier_defense",
                        Some(duration),
                        vec![(Attr::Def, FormulaItem::Multiplier, defense)],
                    ) {
                        self.link_healing_shield_buff(target, buff);
                    }
                }
            }
        }
        self.complete_instant_extra(owner, plan.trigger);
        true
    }

    fn sync_instant_cloud(&mut self, cloud: &mut Cloud) {
        let targets: Vec<_> = self
            .near_instant(cloud.centre, Fp::from_data(1.1), false)
            .into_iter()
            .filter(|&t| self.world.side[t as usize] != self.world.side[cloud.source as usize])
            .collect();
        let left: Vec<_> = cloud
            .members
            .keys()
            .copied()
            .filter(|t| !targets.contains(t))
            .collect();
        for target in left {
            for buff in cloud.members.remove(&target).unwrap() {
                self.remove_buff(buff, "spore_cloud_leave");
            }
        }
        for target in targets {
            cloud.members.entry(target).or_insert_with(|| {
                ["sluggish", "silence"]
                    .into_iter()
                    .filter_map(|key| {
                        self.literal_cc_status(
                            cloud.source,
                            target,
                            key,
                            cloud.end - self.play_time,
                        )
                    })
                    .collect()
            });
        }
    }

    pub(crate) fn tick_instant_remaining(&mut self) {
        for mut cloud in std::mem::take(&mut self.instant_remaining_runtime.clouds) {
            // Each full second, including the final one, damages only enemies
            // currently inside the fixed landing area (including flying enemies).
            self.sync_instant_cloud(&mut cloud);
            while self.play_time >= cloud.next && cloud.next <= cloud.end {
                for target in cloud.members.keys().copied().collect::<Vec<_>>() {
                    self.deal_skill_damage(
                        cloud.source,
                        target,
                        cloud.damage,
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
                cloud.next += Fp::ONE;
            }
            if self.play_time >= cloud.end {
                for buffs in cloud.members.into_values() {
                    for buff in buffs {
                        self.remove_buff(buff, "spore_cloud_end");
                    }
                }
            } else {
                self.instant_remaining_runtime.clouds.push(cloud);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{AttrSet, N_ATTR},
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::Snapshot,
    };
    #[test]
    fn shared_barrier_lifecycle_removes_its_defense_on_depletion_expiry_and_finish() {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let mut b = Battle::new(&data, &snap, JsonlSink::new(vec![]), false).unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::Def.idx()] = Fp::from_int(200);
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let target = b
            .world
            .spawn(Side::Ally, 0, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
        b.buffs.ensure_owner(target);
        let u = target as usize;
        for mode in 0..4 {
            b.grant_healing_shield(
                target,
                target,
                Fp::from_int(100),
                Fp::from_int(100),
                Fp::ONE,
                None,
            );
            let buff = b
                .literal_cc_modifier(
                    target,
                    target,
                    "instant_remaining_barrier_defense",
                    Some(Fp::ONE),
                    vec![(Attr::Def, FormulaItem::Multiplier, Fp::from_data(0.5))],
                )
                .unwrap();
            b.link_healing_shield_buff(target, buff);
            assert_eq!(b.world.stats[u].def, Fp::from_int(300));
            match mode {
                0 => {
                    assert_eq!(
                        b.absorb_healing_shield(target, Fp::from_int(40), DamageType::Physical),
                        Fp::from_int(40)
                    );
                    assert_eq!(b.healing_shield_amount(target), Some(Fp::from_int(60)));
                    assert_eq!(b.world.stats[u].def, Fp::from_int(300));
                    assert_eq!(
                        b.absorb_healing_shield(target, Fp::from_int(80), DamageType::True),
                        Fp::from_int(60)
                    );
                }
                1 => {
                    b.play_time += Fp::ONE;
                    b.tick_healing_skill_hots();
                }
                2 => {
                    b.clear_healing_shield(target);
                }
                _ => {
                    b.finish_unit(target, None, "withdraw");
                }
            }
            assert_eq!(b.healing_shield_amount(target), None);
            assert_eq!(b.world.stats[u].def, Fp::from_int(200));
        }
    }
}
