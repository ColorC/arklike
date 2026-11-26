//! [STUB PassiveBuffAbility/CheckCharSkillAffecting/DamageByDistance/GlobalAuraAbility]
//! Hooks consume ordinary settled damage and accepted forced-movement steps.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    damage_context::SourceAttackType,
    data::DamageType,
    equipment_trait_hosts::Effect,
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct Runtime {
    returns:BTreeMap<Uid,u32>,
    pub(super) wave46:super::equipment_wave46::Runtime,
    reflecting: BTreeSet<Uid>,
    held: BTreeMap<Uid, u32>,
    pulls: BTreeMap<(Uid, Uid), Pull>,
}
struct Pull {
    pending: Fp,
    next: Fp,
}
impl<S: Sink> Battle<S> {
    /// [STUB BoomberangTrait] Count actual completed returns, not shots/hits.
    pub(super) fn equipment_boomerang_return(&mut self,o:Uid) {
        for e in self.equipment_trait_effects(o){if let Effect::BoomerangSp{count,sp}=e {
            let n=self.equipment_trait_host_runtime.returns.entry(o).or_default();*n+=1;
            if *n>=count{*n=0;self.modify_entity_sp(o,sp,false,"module_boomerang_return");}
        }}
    }
    pub(crate) fn equipment_trait_splash_scale(&self, o: Uid, count: usize) -> Fp {
        self.equipment_trait_effects(o)
            .iter()
            .filter_map(|e| match e {
                Effect::SplashAttack {
                    scale,
                    count: minimum,
                } if count >= *minimum => Some(*scale),
                _ => None,
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(super) fn equipment_trait_effects(&self, o: Uid) -> Vec<Effect> {
        if self.world.unit_meta[o as usize].token_host.is_some() {
            return vec![];
        }
        self.world.op[o as usize]
            .as_ref()
            .map(|p| self.ops[p.template as usize].equipment_trait_hosts.clone())
            .unwrap_or_default()
    }
    fn equipment_trait_skill_affecting(&self, o: Uid) -> bool {
        self.skill_state(o).is_some_and(|s| s.active.is_some())
            || self.buffs.by_owner[o as usize].iter().any(|&i| {
                !self.buffs.insts[i as usize].finished
                    && self.buffs.spec_of(i).key == "hsgma2_s_3[before_dead]"
            })
    }
    /// `normal_attack` is NORMAL from the actual ATTACK_OR_COMBAT consumer,
    /// never SPLASH/BUFF/ADDITION. Received damage only requires enemy source,
    /// as the native ON_TAKE_DAMAGE event has no attack-type filter.
    pub(crate) fn equipment_trait_damage_done(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        normal_attack: bool,
    ) {
        self.equipment_wave46_hit(source,target,normal_attack);
        let Some(source) = source else {
            return;
        };
        if self.world.side[source as usize] == self.world.side[target as usize] {
            return;
        }
        if normal_attack {
            for e in self.equipment_trait_effects(source){if let Effect::BurstElement{element,scale}=e{
                if self.world.element[target as usize].until[element as usize]>self.play_time&&self.world.alive[target as usize]{self.deal_buff_damage(source,target,self.world.stats[source as usize].atk.mul(scale),DamageType::Elemental);}
            }}
            self.equipment_trait_arts(source, target, SourceAttackType::ADDITION);
        }
        self.equipment_trait_arts(target, source, SourceAttackType::NORMAL);
    }
    fn equipment_trait_arts(&mut self, o: Uid, t: Uid, attack_type: SourceAttackType) {
        if self.equipment_trait_host_runtime.reflecting.contains(&o)
            || !self.world.alive[t as usize]
            || !self.equipment_trait_skill_affecting(o)
        {
            return;
        }
        let scale = self
            .equipment_trait_effects(o)
            .iter()
            .filter_map(|e| match e {
                Effect::SkillArts { scale } => Some(*scale),
                _ => None,
            })
            .fold(Fp::ZERO, |a, b| a + b);
        if scale <= Fp::ZERO {
            return;
        }
        self.equipment_trait_host_runtime.reflecting.insert(o);
        self.deal_damage_typed(
            o,
            t,
            self.world.attrs[o as usize].get(Attr::Atk).mul(scale),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
            false,
            Some(attack_type),
        );
        self.equipment_trait_host_runtime.reflecting.remove(&o);
    }
    /// Called after collision accepts an actual pull step. Reuses the existing
    /// force/weight/wall algorithm; stores only unbilled distance and its native
    /// .066-second damage sampling deadline. Pushes never call this hook.
    pub(crate) fn equipment_trait_pull_step(
        &mut self,
        o: Uid,
        t: Uid,
        old: (Fp, Fp),
        new: (Fp, Fp),
    ) {
        let Some((per_tile, interval)) =
            self.equipment_trait_effects(o)
                .iter()
                .find_map(|e| match e {
                    Effect::PullDistanceArts { per_tile, interval } => Some((*per_tile, *interval)),
                    _ => None,
                })
        else {
            return;
        };
        let distance = crate::route::distance(old, new);
        if distance <= Fp::ZERO {
            return;
        }
        let pending = {
            let p = self
                .equipment_trait_host_runtime
                .pulls
                .entry((o, t))
                .or_insert(Pull {
                    pending: Fp::ZERO,
                    next: self.play_time + interval,
                });
            p.pending = p.pending + distance.mul(per_tile);
            if self.play_time >= p.next {
                p.next = p.next + interval;
                let v = p.pending;
                p.pending = Fp::ZERO;
                v
            } else {
                Fp::ZERO
            }
        };
        if pending > Fp::ZERO {
            self.deal_buff_damage(o, t, pending, DamageType::Magical);
        }
    }
    /// Invoke whenever the ordinary Shift is removed, reaches its centre,
    /// hits a wall, is cancelled or ends. A sub-sampling tail still belongs to
    /// the distance travelled during this pull and is settled exactly once.
    pub(crate) fn equipment_trait_pull_end(&mut self, o: Uid, t: Uid) {
        if let Some(p) = self.equipment_trait_host_runtime.pulls.remove(&(o, t)) {
            if p.pending > Fp::ZERO && self.world.alive[t as usize] {
                self.deal_buff_damage(o, t, p.pending, DamageType::Magical);
            }
        }
    }
    fn equipment_trait_defenders(&self, o: Uid, cap: u32) -> u32 {
        self.live_ops
            .iter()
            .filter(|&&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[o as usize]
                    && self.world.op[t as usize]
                        .as_ref()
                        .is_some_and(|p| self.ops[p.template as usize].profession == "TANK")
            })
            .count()
            .min(cap as usize) as u32
    }
    pub(crate) fn equipment_trait_heal_scale(&self, o: Uid) -> Fp {
        self.equipment_trait_effects(o)
            .iter()
            .filter_map(|e| match e {
                Effect::DefenderCount {
                    heal,
                    cap,
                    heal_max,
                    ..
                } => Some(
                    (Fp::ONE
                        + heal.mul(Fp::from_int(self.equipment_trait_defenders(o, *cap) as i64)))
                    .min(*heal_max),
                ),
                _ => None,
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    /// Reuse the battle's existing attribute refresh pass. No second aura timer.
    pub(crate) fn equipment_trait_tick(&mut self) {
        self.equipment_wave48_c_trait_tick();
        self.equipment_wave46_tick();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            let amount = self
                .equipment_trait_effects(o)
                .iter()
                .filter_map(|e| match e {
                    Effect::DefenderCount { hp, cap, .. } => {
                        Some(hp.mul(Fp::from_int(self.equipment_trait_defenders(o, *cap) as i64)))
                    }
                    _ => None,
                })
                .fold(Fp::ZERO, |a, b| a + b);
            if amount == Fp::ZERO && !self.equipment_trait_host_runtime.held.contains_key(&o) {
                continue;
            }
            let mods = vec![(Attr::MaxHp, FormulaItem::Multiplier, amount)];
            if let Some(&i) = self.equipment_trait_host_runtime.held.get(&o) {
                if !self.buffs.insts[i as usize].finished && self.buffs.spec_of(i).mods == mods {
                    continue;
                }
                self.remove_buff(i, "equipped_defender_count_change");
            }
            let s = self.buffs.register(BuffSpec::simple(
                "equipment_defender_count",
                SourceKind::Talent,
                None,
                mods,
            ));
            if let Some(i) = self.add_buff(s, o, Some(o)) {
                self.equipment_trait_host_runtime.held.insert(o, i);
            }
        }
    }
}
