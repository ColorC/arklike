//! [STUB AuraAbility/PassiveBuffAbility] Source-owned ordinary Buff and packet consumers.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    data::DamageType,
    equipment_talent_hosts::Kind as H,
    equipment_wave48_b::Kind as K,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    healed: BTreeSet<Uid>,
    respawn: BTreeSet<usize>,
    generic_bubbles: BTreeMap<(Uid, Uid), Fp>,
}
impl<S: Sink> Battle<S> {
    fn equipment_wave48_b_small_a(
        &self,
        o: Uid,
    ) -> impl Iterator<Item = &crate::talent_small_a::Plan> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .into_iter()
            .flat_map(|op| self.ops[op.template as usize].small_a_talents.iter())
            .filter(|p| p.enabled)
    }
    pub(super) fn equipment_wave48_b_tick(
        &mut self,
        ti: usize,
        i: usize,
        o: Option<Uid>,
        k: &K,
        wanted: &mut BTreeSet<(usize, usize, Uid, u8)>,
    ) {
        let Some(o) = o else {
            return;
        };
        let u = o as usize;
        match *k {
            K::AllyCountAttack { count, attack } => {
                if self
                    .live_ops
                    .iter()
                    .filter(|&&a| {
                        a != o
                            && self.world.alive[a as usize]
                            && self.world.unit_meta[a as usize].actual_character
                            && self.world.side[a as usize] == self.world.side[u]
                            && self.equipment_host_contains(o, a, false)
                    })
                    .count()
                    >= count
                {
                    // [STUB ModifierBasedOnAttack] Text explicitly excludes skill scaling:
                    // add a fraction of the table attack, rather than multiply the skill result.
                    self.equipment_host_mod(
                        (ti, i, o, 0),
                        Some(o),
                        vec![(
                            Attr::Atk,
                            F::FinalAddition,
                            self.world.attrs[u].raw[Attr::Atk.idx()].mul(attack),
                        )],
                        wanted,
                    );
                }
            }
            K::OnceHeal {
                threshold, heal, ..
            } => {
                if self.world.hp[u] > Fp::ZERO
                    && self.world.hp[u] < self.world.stats[u].max_hp.mul(threshold)
                    && self
                        .equipment_talent_hosts_runtime
                        .wave48_b
                        .healed
                        .insert(o)
                {
                    self.heal_ex(Some(o), o, self.world.stats[u].max_hp.mul(heal), false);
                }
            }
            _ => {}
        }
    }
    fn equipment_wave48_b_behind(&self, o: Uid, t: Uid) -> bool {
        if o == t {
            return true;
        }
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return false;
        };
        let origin = World::cell_of(self.world.pos[o as usize]);
        let dst = World::cell_of(self.world.pos[t as usize]);
        let (dr, dc) = super::deploy::rotate(0, -1, op.range_dir);
        self.world.side[o as usize] == self.world.side[t as usize]
            && origin.row + dr == dst.row
            && origin.col + dc == dst.col
    }
    pub(crate) fn equipment_wave48_b_damage_scale(
        &self,
        src: Option<Uid>,
        dst: Uid,
        ty: DamageType,
        environment: bool,
    ) -> Fp {
        let mut out = Fp::ONE;
        let mut fragile_scale = Fp::ONE;
        // [STUB Modifier.SharedFlagIndex.IS_ENVIRONMENT_DAMAGE] Source
        // presence is independent of the producer's actual environment flag.
        for (_, _, o, p) in self.equipment_host_sources() {
            let Some(o) = o else {
                continue;
            };
            match p.kind {
                H::Wave48B(K::ElementWeak { fragile, .. })
                    if ty == DamageType::Elemental
                        && self.world.side[o as usize] != self.world.side[dst as usize]
                        && self.world.element[dst as usize].until[4] > self.play_time
                        && self.equipment_host_contains(o, dst, false) =>
                {
                    fragile_scale = fragile_scale.max(fragile)
                }
                H::Wave48B(K::EnvironmentImmune { duration })
                    if environment
                        && self.world.op[o as usize]
                            .as_ref()
                            .is_some_and(|s| self.play_time - s.deployed_at < duration)
                        && self.world.side[o as usize] == self.world.side[dst as usize]
                        && (o == dst || self.equipment_host_contains(o, dst, false)) =>
                {
                    return Fp::ZERO
                }
                H::Wave48B(K::TacticalTaken { scale })
                    if self.world.unit_meta[dst as usize].token_host == Some(o)
                        && src.is_some_and(|s| self.world.blocked_by[s as usize] == Some(dst)) =>
                {
                    out = out.mul(scale)
                }
                H::Wave48B(K::OnceHeal {
                    physical_reduction, ..
                }) if o == dst
                    && ty == DamageType::Physical
                    && self
                        .equipment_talent_hosts_runtime
                        .wave48_b
                        .healed
                        .contains(&o) =>
                {
                    out = out.mul(Fp::ONE - physical_reduction)
                }
                H::Wave48B(K::BehindGuard {
                    reduction,
                    physical_scale,
                }) => {
                    if matches!(ty, DamageType::Physical | DamageType::Magical)
                        && self.equipment_wave48_b_behind(o, dst)
                    {
                        out = out.mul(Fp::ONE - reduction);
                    }
                    if ty == DamageType::Physical
                        && src.is_some_and(|s| self.equipment_wave48_b_behind(o, s))
                    {
                        out = out.mul(physical_scale);
                    }
                }
                _ => {}
            }
        }
        if let Some(o) = src {
            for p in self
                .world
                .op
                .get(o as usize)
                .and_then(Option::as_ref)
                .map(|op| self.ops[op.template as usize].small_b_talents.as_slice())
                .unwrap_or(&[])
            {
                if p.kind == crate::talent_small_b::Kind::Dying
                    && p.bb.get("hp_ratio").is_some_and(|&r| {
                        self.world.hp[dst as usize] < self.world.stats[dst as usize].max_hp.mul(r)
                    })
                {
                    if let Some(&scale) = p.bb.get("damage_scale") {
                        out = out.mul(scale);
                    }
                }
            }
        }
        out.mul(fragile_scale)
    }
    pub(crate) fn equipment_wave48_b_element_scale(
        &self,
        src: Option<Uid>,
        dst: Uid,
        element: u8,
        amount: Fp,
        environment: bool,
    ) -> Fp {
        let _ = src;
        if amount <= Fp::ZERO {
            return Fp::ONE;
        }
        let mut out = Fp::ONE;
        for (_, _, o, p) in self.equipment_host_sources() {
            let Some(o) = o else {
                continue;
            };
            match p.kind {
                H::Wave48B(K::ElementWeak { increase, .. })
                    if element == 4
                        && self.world.side[o as usize] != self.world.side[dst as usize]
                        && self.equipment_host_contains(o, dst, false) =>
                {
                    out = out.max(increase)
                }
                H::Wave48B(K::EnvironmentImmune { duration })
                    if environment
                        && self.world.side[o as usize] == self.world.side[dst as usize]
                        && self.world.op[o as usize]
                            .as_ref()
                            .is_some_and(|s| self.play_time - s.deployed_at < duration)
                        && (o == dst || self.equipment_host_contains(o, dst, false)) =>
                {
                    return Fp::ZERO
                }
                _ => {}
            }
        }
        out
    }
    pub(crate) fn equipment_wave48_b_attack_scale(&self, o: Uid, t: Uid) -> Fp {
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, a, p)| {
                if a == Some(o) {
                    match p.kind {
                        H::Wave48B(K::PalsyAttack { scale })
                            if self.world.element[t as usize].palsy > 0 =>
                        {
                            Some(scale)
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(crate) fn equipment_wave48_b_sp_scale(&self, o: Uid) -> Fp {
        self.equipment_host_sources()
            .into_iter()
            .filter_map(|(_, _, a, p)| {
                if a == Some(o) && self.skill_state(o).is_some_and(|s| s.active.is_some()) {
                    if let H::Wave48B(K::SkillSpReceived { scale }) = p.kind {
                        Some(scale)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    /// [STUB Bubble/Heal] Settle real generic bubble break receipts at their
    /// authored delay; source death or target death cancels the receipt.
    pub(crate) fn equipment_wave48_b_dust_heal(&mut self) {
        let due = self
            .equipment_talent_hosts_runtime
            .wave48_b
            .generic_bubbles
            .iter()
            .filter(|(_, due)| **due <= self.play_time)
            .map(|(&(o, t), _)| (o, t))
            .collect::<Vec<_>>();
        for (o, t) in due {
            self.equipment_talent_hosts_runtime
                .wave48_b
                .generic_bubbles
                .remove(&(o, t));
            if !self.world.alive[o as usize] || !self.world.alive[t as usize] {
                continue;
            }
            let heal = self
                .equipment_host_sources()
                .into_iter()
                .find_map(|(_, _, a, p)| {
                    if a == Some(o) {
                        if let H::Wave48B(K::BubbleSp { heal, .. }) = p.kind {
                            Some(heal)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });
            if let Some(heal) = heal {
                self.heal(o, t, self.world.stats[o as usize].atk.mul(heal));
                self.equipment_wave48_b_bubble_break(o, t);
            }
        }
    }
    pub(crate) fn equipment_wave48_b_heal_scale(&self, t: Uid) -> Fp {
        self.equipment_trait_effects(t)
            .into_iter()
            .filter_map(|e| {
                if let crate::equipment_trait_hosts::Effect::Wave48B(
                    crate::equipment_wave48_b::Trait::HealReceived { scale },
                ) = e
                {
                    Some(scale)
                } else {
                    None
                }
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(crate) fn equipment_wave48_b_respawn(&mut self, o: Uid, normal: Fp) -> Fp {
        let Some(ti) = self.world.op[o as usize]
            .as_ref()
            .map(|p| p.template as usize)
        else {
            return normal;
        };
        if self
            .equipment_talent_hosts_runtime
            .wave48_b
            .respawn
            .contains(&ti)
        {
            return normal;
        }
        let scale = self.equipment_trait_effects(o).into_iter().find_map(|e| {
            if let crate::equipment_trait_hosts::Effect::Wave48B(
                crate::equipment_wave48_b::Trait::FirstRespawnExtra { scale },
            ) = e
            {
                Some(scale)
            } else {
                None
            }
        });
        if let Some(scale) = scale {
            self.equipment_talent_hosts_runtime
                .wave48_b
                .respawn
                .insert(ti);
            normal.mul(scale)
        } else {
            normal
        }
    }

    /// [STUB Bubble/ModifySp] The ordinary bubble owner calls this on a real
    /// break; the existing social host still owns the immediate HP recovery.
    pub(crate) fn equipment_wave48_b_bubble_break(&mut self, o: Uid, t: Uid) {
        for (_, _, a, p) in self.equipment_host_sources() {
            if a != Some(o) {
                continue;
            }
            if let H::Wave48B(K::BubbleSp { chance, sp, .. }) = p.kind {
                self.rng_rolls += 1;
                if self.rng.next_f64() < chance {
                    self.modify_entity_sp(t, sp, false, "module_bubble_break_sp");
                }
            }
        }
    }

    pub(crate) fn equipment_wave48_b_generic_bubble_hit(&mut self, o: Uid, t: Uid, delay: Fp) {
        if self
            .equipment_host_sources()
            .into_iter()
            .any(|(_, _, a, p)| a == Some(o) && matches!(p.kind, H::Wave48B(K::BubbleSp { .. })))
        {
            self.equipment_talent_hosts_runtime
                .wave48_b
                .generic_bubbles
                .entry((o, t))
                .or_insert(self.play_time + delay);
        }
    }
    /// [STUB Dust/Heal] Each actual microdust collision emits one receipt.
    /// Refreshing an existing six-second boost still grants its immediate heal.
    pub(crate) fn equipment_wave48_b_dust_contact(&mut self, o: Uid, t: Uid) {
        if !self.world.alive[o as usize] || !self.world.alive[t as usize] {
            return;
        }
        let heal = self
            .equipment_wave48_b_small_a(o)
            .find(|p| p.kind == crate::talent_small_a::Kind::Dust)
            .and_then(|p| p.bb.get("heal_scale").copied());
        if let Some(heal) = heal {
            self.heal(o, t, self.world.stats[o as usize].atk.mul(heal));
        }
    }
}
impl<S: Sink> Battle<S> {
    /// [STUB AbilitySelectableGroup/AbilityParallelGroup] The complete
    /// Blessing trait already owns typed enemy damage / ally healing and the
    /// ordinary floating-bubble Host owns the parallel shield-only clause.
    /// Select the actual AttackAndShield receiver record for an actual combat
    /// target; keep its authored animation/event timing, never a made-up clock.
    pub(crate) fn equipment_wave48_b_blessing_record<'a>(
        &self,
        o: Uid,
        g: &'a crate::attack_timing::GroupRec,
    ) -> Option<Result<&'a crate::attack_timing::Rec, String>> {
        if !self.support_kind(o, crate::trait_support::Kind::Blessing) {
            return None;
        }
        Some((|| {
            let bubble = self
                .equipment_wave48_b_small_a(o)
                .any(|p| p.kind == crate::talent_small_a::Kind::Bubble);
            let social = self.world.op[o as usize]
                .as_ref()
                .and_then(|op| self.ops[op.template as usize].skill.as_ref())
                .and_then(|s| s.prefab.as_ref())
                .and_then(|p| p.other_ak.as_ref())
                .and_then(|p| p.social.as_ref())
                .is_some_and(|p| {
                    p.kind == crate::prefab_other_ak_social::Kind::Bubbles
                        && p.talents.first().is_some_and(Option::is_some)
                });
            let relay = self.prefab_target_plan(o).is_some_and(|p| {
                p.kind == crate::prefab_target_cast::Kind::BubbleRelay
                    && ["damage_resistance", "interval", "max_target_shield"]
                        .iter()
                        .all(|key| p.talent.contains_key(*key))
            });
            let healing = self.world.op[o as usize]
                .as_ref()
                .and_then(|op| self.ops[op.template as usize].skill.as_ref())
                .and_then(|s| s.prefab.as_ref())
                .and_then(|p| p.healing.as_ref())
                .and_then(|p| p.mode.as_ref())
                .is_some_and(|p| p.bubbles > 0);
            if !bubble && !social && !relay && !healing {
                return Err("literal Blessing parallel bubble consumer not compiled".into());
            }
            if g.class != "AbilitySelectableGroup"
                || g.select != "first_triggered_config"
                || g.children != 2
                || g.recs.len() != 2
                || g.references.len() != 2
            {
                return Err("literal Blessing selectable structure differs".into());
            }
            if !g.references[0]
                .as_deref()
                .is_some_and(|r| r.ends_with("/AttackAndShield#AbilityParallelGroup"))
                || !g.references[1]
                    .as_deref()
                    .is_some_and(|r| r.ends_with("/ShieldOnly#AnimatedActionToOwnerAbility"))
            {
                return Err("literal Blessing typed child identities differ".into());
            }
            let record = &g.recs[0];
            let class = if self.support_blessing_heal(o) {
                "RangedHeal"
            } else {
                "RangedAttack"
            };
            if record.class != class || record.refused.is_some() {
                return Err(format!(
                    "literal Blessing {class} receiver/timing unavailable"
                ));
            }
            Ok(record)
        })())
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        battle::BattleOpts,
        data::GameData,
        event::JsonlSink,
        snapshot::{Snapshot, SquadChar},
    };
    use serde_json::json;
    fn ward() -> (Battle<JsonlSink<Vec<u8>>>, Uid) {
        let d = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let u: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(d.root.join("excel/uniequip_table.json")).unwrap(),
        )
        .unwrap();
        let id = u["equipDict"]["uniequip_002_chilc"]["charId"]
            .as_str()
            .unwrap();
        let mut s: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let owner:SquadChar=serde_json::from_value(json!({"charId":id,"evolvePhase":2,"level":d.character_table[id]["phases"][2]["maxLevel"],"skillIndex":0,"currentEquip":json!({"key":"uniequip_002_chilc","level":3}).to_string()})).unwrap();
        s.squad = vec![owner];
        let mut order = s.deploy_script[0].clone();
        order.char_id = id.into();
        order.tick = 0;
        s.deploy_script = vec![order];
        s.skill_script.clear();
        let mut b =
            Battle::new_with(&d, &s, JsonlSink::new(vec![]), false, BattleOpts::default()).unwrap();
        assert!(b.ops[0].refusals.is_empty(), "{:?}", b.ops[0].refusals);
        b.sched.done = true;
        b.cost = 9999;
        for _ in 0..90 {
            b.tick();
            if b.cards[0].on_field.is_some() {
                break;
            }
        }
        let o = b.cards[0].on_field.unwrap();
        b.world.op[o as usize]
            .as_mut()
            .unwrap()
            .range_bits
            .cover_map();
        (b, o)
    }
    // TEXT uniequip_002_chilc immune_duration "自身及攻击范围内的友方单位不会受到来自自然环境的伤害，持续60秒"
    #[test]
    fn environment_damage_uses_real_shared_flag_with_or_without_source() {
        let (mut b, o) = ward();
        let source = b.world.spawn(
            crate::event::Side::Enemy,
            0,
            b.world.pos[o as usize],
            b.world.attrs[o as usize],
        );
        b.buffs.ensure_owner(source);
        for source in [None, Some(source)] {
            let hp = b.world.hp[o as usize];
            assert!(b.environment_damage(source, o, Fp::from_int(100), DamageType::True));
            assert_eq!(b.world.hp[o as usize], hp);
        }
        let packet = crate::systems::damage::NodePacket {
            src: None,
            at: o,
            dst: o,
            atk: Fp::from_int(100),
            dtype: DamageType::True,
            attack_type: None,
            calc: true,
            skip: false,
            unhurtable: true,
            ignore_for_sp: false,
        };
        let hp = b.world.hp[o as usize];
        assert!(b.node_damage(packet));
        assert_eq!(hp - b.world.hp[o as usize], Fp::from_int(100));
        b.play_time += Fp::from_int(61);
        for source in [None, Some(source)] {
            let hp = b.world.hp[o as usize];
            assert!(b.environment_damage(source, o, Fp::from_int(100), DamageType::True));
            assert_eq!(hp - b.world.hp[o as usize], Fp::from_int(100));
        }
    }
    // TEXT Wave46::Environment own/others "自身受到自然环境伤害降低40%，范围内其他友军降低25%"
    // Shared-consumer regression only: the injected plan is not a new module
    // coverage claim; the complete ordinary damage pipeline settles the HP.
    #[test]
    fn wave46_environment_shared_damage_numbers_and_no_source_control() {
        let (mut b, o) = ward();
        b.ops[0].equipment_talent_hosts.clear();
        b.ops[0]
            .equipment_talent_hosts
            .push(std::sync::Arc::new(crate::equipment_talent_hosts::Plan {
                kind: H::Wave46(crate::equipment_wave46::Kind::Environment {
                    own: Fp::from_data(0.6),
                    others: Fp::from_data(0.75),
                    resist: Fp::ZERO,
                }),
                profession: String::new(),
                tag: String::new(),
                members: Default::default(),
                skill_index: 0,
                heal_received: Fp::ONE,
                range_override: None,
            }));
        let pos = b.world.pos[o as usize];
        let ally = b.world.spawn(
            crate::event::Side::Ally,
            0,
            (pos.0 + Fp::ONE, pos.1),
            b.world.attrs[o as usize],
        );
        b.buffs.ensure_owner(ally);
        let source = b
            .world
            .spawn(crate::event::Side::Enemy, 0, pos, b.world.attrs[o as usize]);
        b.buffs.ensure_owner(source);
        for src in [None, Some(source)] {
            let hp = b.world.hp[o as usize];
            b.environment_damage(src, o, Fp::from_int(100), DamageType::True);
            assert!((hp - b.world.hp[o as usize] - Fp::from_int(60)).abs() < Fp::from_data(0.001));
            let hp = b.world.hp[ally as usize];
            b.environment_damage(src, ally, Fp::from_int(100), DamageType::True);
            assert!(
                (hp - b.world.hp[ally as usize] - Fp::from_int(75)).abs() < Fp::from_data(0.001)
            );
        }
        for dst in [o, ally] {
            let hp = b.world.hp[dst as usize];
            let p = crate::systems::damage::NodePacket {
                src: None,
                at: dst,
                dst,
                atk: Fp::from_int(100),
                dtype: DamageType::True,
                attack_type: None,
                calc: false,
                skip: false,
                unhurtable: true,
                ignore_for_sp: false,
            };
            b.node_damage(p);
            assert_eq!(hp - b.world.hp[dst as usize], Fp::from_int(100));
        }
    }
}
