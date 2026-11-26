//! [STUB AuraAbility/SkillSyncedTalent/PassiveBuffAbility]
//! Existing battle clocks, target ranges, skill receipts and damage settle.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_family_hosts::{Kind, Plan},
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct Runtime {
    held: BTreeMap<(Uid, &'static str), u32>,
    paid: BTreeMap<Uid, u32>,
    down: BTreeSet<Uid>,
    reflecting: BTreeSet<Uid>,
}
impl<S: Sink> Battle<S> {
    fn module_family_plans(&self, o: Uid) -> Vec<Plan> {
        if self.world.unit_meta[o as usize].token_host.is_some() {
            return vec![];
        }
        self.world.op[o as usize]
            .as_ref()
            .map(|x| self.ops[x.template as usize].equipment_family_hosts.clone())
            .unwrap_or_default()
    }
    fn module_family_range(&self, o: Uid, t: Uid) -> bool {
        self.multi_target_in_range(o, t)
    }
    fn module_family_water(&self) -> bool {
        self.level
            .rune_map_data
            .as_ref()
            .and_then(|x| x["tags"].as_array())
            .is_some_and(|a| a.iter().any(|x| x == "water"))
            || self.level.tiles.iter().any(|x| x.key.contains("water"))
    }
    fn module_family_hold(
        &mut self,
        o: Uid,
        key: &'static str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) {
        if let Some(&i) = self.equipment_family_host_runtime.held.get(&(o, key)) {
            if !self.buffs.insts[i as usize].finished && self.buffs.spec_of(i).mods == mods {
                return;
            }
            self.remove_buff(i, "module_family_refresh");
        }
        if mods.is_empty() {
            self.equipment_family_host_runtime.held.remove(&(o, key));
            return;
        }
        let s = self
            .buffs
            .register(BuffSpec::simple(key, SourceKind::Talent, None, mods));
        if let Some(i) = self.add_buff(s, o, Some(o)) {
            self.equipment_family_host_runtime.held.insert((o, key), i);
        }
    }
    pub(crate) fn equipment_family_deploy(&mut self, new: Uid) {
        for p in self.module_family_plans(new) {
            if let Kind::InitialLiberator { value } = p.kind {
                self.support_liberator_init(new, value);
            }
        }
        if !self.world.unit_meta[new as usize].actual_character || self.world.unit_meta[new as usize].token_host.is_some() {
            return;
        }
        for o in self.live_ops.clone() {
            if o == new
                || !self.world.alive[o as usize]
                || self.world.side[o as usize] != self.world.side[new as usize]
                || !self.module_family_range(o, new)
            {
                continue;
            }
            if let Some(sp) = self
                .module_family_plans(o)
                .iter()
                .find_map(|p| match p.kind {
                    Kind::SeaStats { sp, .. } => Some(sp),
                    _ => None,
                })
            {
                self.node_modify_sp(o, sp, false);
            }
        }
    }
    pub(crate) fn equipment_family_paid(&mut self, o: Uid, amount: i64) {
        let Some((per, cap)) = self
            .module_family_plans(o)
            .iter()
            .find_map(|p| match p.kind {
                Kind::PaidSkillAttack { per, cap } => Some((per, cap)),
                _ => None,
            })
        else {
            return;
        };
        if amount <= 0 {
            return;
        }
        let n = self
            .equipment_family_host_runtime
            .paid
            .entry(o)
            .or_default();
        *n = n.saturating_add(amount as u32).min(cap);
        let n = *n;
        self.module_family_hold(
            o,
            "module_paid_skill_attack",
            vec![(
                Attr::Atk,
                FormulaItem::Multiplier,
                per.mul(Fp::from_int(n as i64)),
            )],
        );
    }
    pub(crate) fn equipment_family_skill_finish(&mut self, o: Uid) {
        let continuing = self.buffs.by_owner[o as usize].iter().any(|&i| {
            !self.buffs.insts[i as usize].finished
                && self.buffs.spec_of(i).key == "catap2_s2[extra_ability_mark]"
        });
        if !continuing {
            self.equipment_family_host_runtime.paid.remove(&o);
            self.module_family_hold(o, "module_paid_skill_attack", vec![]);
        }
    }
    pub(crate) fn equipment_family_protect(&self,t:Uid,ty:DamageType)->Fp {
        if !matches!(ty,DamageType::Physical|DamageType::Magical){return Fp::ZERO;}
        self.module_family_plans(t).into_iter().filter_map(|p|match p.kind {
            Kind::ProtectBelow{hp,reduction} if self.world.hp[t as usize]<self.world.stats[t as usize].max_hp.mul(hp)=>Some(reduction),
            _=>None,
        }).max().unwrap_or(Fp::ZERO)
    }
    pub(crate) fn equipment_family_flat_guard(&self, t: Uid, ty: DamageType) -> Fp {
        if !matches!(ty, DamageType::Physical | DamageType::Magical) {
            return Fp::ZERO;
        }
        self.live_ops
            .iter()
            .filter(|&&o| {
                self.world.alive[o as usize]
                    && self.world.side[o as usize] == self.world.side[t as usize]
                    && self.skill_state(o).is_some_and(|s| s.active.is_some())
                    && self.module_family_range(o, t)
            })
            .flat_map(|&o| self.module_family_plans(o))
            .filter_map(|p| match p.kind {
                Kind::SkillFlatGuard { amount } => Some(amount),
                _ => None,
            })
            .max()
            .unwrap_or(Fp::ZERO)
    }
    pub(crate) fn equipment_family_output(&self, source: Option<Uid>) -> Fp {
        let Some(o) = source else {
            return Fp::ONE;
        };
        self.module_family_plans(o)
            .iter()
            .filter_map(|p| match p.kind {
                Kind::RangeCountDamage { per, cap } => {
                    let n = self.live_hostiles().iter()
                        .filter(|&&t| {
                            self.world.alive[t as usize]
                                && !self.world.disappeared[t as usize]
                                && self.world.abnormal[t as usize]
                                    & crate::buff::ABN_TARGET_FREE_SET
                                    == 0
                                && self.multi_target_in_range(o, t)
                        })
                        .count()
                        .min(cap as usize);
                    Some(Fp::ONE + per.mul(Fp::from_int(n as i64)))
                }
                _ => None,
            })
            .fold(Fp::ONE, |a, b| a.mul(b))
    }
    pub(crate) fn equipment_family_take_damage(&mut self, source: Option<Uid>, t: Uid) {
        let Some(source) = source else {
            return;
        };
        if !self.small_c_no_attack(t)
            || self.equipment_family_host_runtime.reflecting.contains(&t)
            || self.world.side[source as usize] == self.world.side[t as usize]
        {
            return;
        }
        let Some((scale, element)) =
            self.module_family_plans(t)
                .iter()
                .find_map(|p| match p.kind {
                    Kind::DownExtra { scale, element, .. } => Some((scale, element)),
                    _ => None,
                })
        else {
            return;
        };
        self.equipment_family_host_runtime.reflecting.insert(t);
        let hp = self.world.hp[source as usize];
        self.deal_normal_damage_ex(
            t,
            source,
            self.world.attrs[t as usize].get(Attr::Atk).mul(scale),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        let damage = (hp - self.world.hp[source as usize]).max(Fp::ZERO);
        if damage > Fp::ZERO {
            self.element_add(t, source, 3, damage.mul(element), element);
        }
        self.equipment_family_host_runtime.reflecting.remove(&t);
    }
    pub(crate) fn equipment_family_tick(&mut self) {
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            let plans = self.module_family_plans(o);
            if plans.is_empty() {
                continue;
            }
            let mut sea = None;
            let mut burst = None;
            let mut water = None;
            for p in plans {
                match p.kind {
                    Kind::SeaStats {
                        normal,
                        abyssal,
                        def,
                        ..
                    } => {
                        let allies: Vec<_> = self
                            .live_ops
                            .iter()
                            .copied()
                            .filter(|&t| {
                                t != o
                                    && self.world.alive[t as usize]
                                    && self.world.unit_meta[t as usize].actual_character
                                    && self.world.unit_meta[t as usize].token_host.is_none()
                                    && self.world.side[o as usize] == self.world.side[t as usize]
                                    && self.module_family_range(o, t)
                            })
                            .collect();
                        sea = Some(if allies.is_empty() {
                            vec![]
                        } else {
                            let tag = allies
                                .iter()
                                .any(|&t| p.abyssal.contains(&self.world.unit_meta[t as usize].id));
                            vec![
                                (
                                    Attr::Atk,
                                    FormulaItem::Multiplier,
                                    if tag { abyssal } else { normal },
                                ),
                                (Attr::Def, FormulaItem::Multiplier, def),
                            ]
                        });
                    }
                    Kind::BurstSp { value } => {
                        let yes = self.live_hostiles().iter().any(|&t| {
                            self.world.alive[t as usize]
                                && self.multi_target_in_range(o, t)
                                && self.world.element[t as usize]
                                    .until
                                    .iter()
                                    .skip(1)
                                    .any(|&end| end > self.play_time)
                        });
                        burst = Some(if yes {
                            vec![(Attr::SpRecoveryPerSec, FormulaItem::Addition, value)]
                        } else {
                            vec![]
                        });
                    }
                    Kind::WaterStats {
                        atk,
                        speed,
                        water_atk,
                        water_speed,
                        skill_water,
                    } => {
                        let yes = self.module_family_water()
                            || (skill_water
                                && self.skill_state(o).is_some_and(|s| s.active.is_some()));
                        water = Some(vec![
                            (
                                Attr::Atk,
                                FormulaItem::Multiplier,
                                if yes { water_atk } else { atk },
                            ),
                            (
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                if yes { water_speed } else { speed },
                            ),
                        ]);
                    }
                    Kind::DownExtra { sp, .. } => {
                        if self.small_c_no_attack(o) {
                            self.equipment_family_host_runtime.down.insert(o);
                        } else if self.equipment_family_host_runtime.down.remove(&o) {
                            self.node_modify_sp(o, sp, false);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(m) = sea {
                self.module_family_hold(o, "module_sea_stats", m);
            }
            if let Some(m) = burst {
                self.module_family_hold(o, "module_burst_sp", m);
            }
            if let Some(m) = water {
                self.module_family_hold(o, "module_water_stats", m);
            }
        }
    }
}
