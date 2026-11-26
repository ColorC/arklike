//! [STUB CastSkillWithCost/AbilitySequenceGroup/CreateBuffStacked]
//! Callback bridge for ordinary equipment skill hosts. No new clock:
//! duration extends the actual active Buff; the existing skill owns its end.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_charge_hosts::{charge_count, Plan},
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Runtime {
    prepared: BTreeMap<Uid, State>,
    guards: BTreeMap<Uid, (u32, Fp)>,
}
struct State {
    plan: Plan,
    charges: u32,
    attack: Option<u32>,
    opened: bool,
}
impl<S: Sink> Battle<S> {
    /// Run after the ordinary readiness check, before it consumes the SP bar.
    /// The true return requests that its existing all-SP branch clears both
    /// `sp` and `charges`; a failed DP payment never applies the prepared state.
    pub(crate) fn equipment_charge_prepare(&mut self, o: Uid) -> Result<bool, ()> {
        let Some(s) = self.skill_state(o) else {
            return Ok(false);
        };
        let Some(plan) = self.ops[s.def as usize].equipment_charge_plan.clone() else {
            return Ok(false);
        };
        let Some(skill) = self.ops[s.def as usize].skill.as_ref() else {
            self.refuse(crate::backend::Mech::OperatorTalent, "charge skill definition absent".into());
            return Err(());
        };
        let count = match charge_count(s, skill.sp_cost) {
            Ok(n) => n,
            Err(e) => {
                self.refuse(crate::backend::Mech::OperatorTalent, e);
                return Err(());
            }
        };
        self.equipment_charge_runtime.prepared.insert(
            o,
            State {
                plan,
                charges: count,
                attack: None,
                opened: false,
            },
        );
        Ok(true)
    }
    /// The ordinary EquipmentAdapt host records this value as its `choice`,
    /// preserving the same consumed-layer count for the later magic followups.
    pub(crate) fn equipment_charge_layers(&self, o: Uid) -> Option<u32> {
        self.equipment_charge_runtime
            .prepared
            .get(&o)
            .map(|s| s.charges)
    }
    pub(crate) fn equipment_charge_duration(&self, o: Uid, base: Fp) -> Fp {
        self.equipment_charge_runtime
            .prepared
            .get(&o)
            .map_or(base, |s| {
                base.mul(
                    Fp::ONE
                        + s.plan
                            .talent
                            .duration_each
                            .mul(Fp::from_int(s.charges as i64)),
                )
            })
    }
    /// Call once after the existing skill attributes and actual initial DP
    /// payment, before publishing its steady-state attack mode. This is the
    /// first AbilitySequenceGroup child, from its actual MeleeAttack operands.
    pub(crate) fn equipment_charge_open(&mut self, o: Uid, active: u32) {
        let Some(mut s) = self.equipment_charge_runtime.prepared.remove(&o) else {
            return;
        };
        if s.opened {
            self.equipment_charge_runtime.prepared.insert(o, s);
            return;
        }
        let base = self.buffs.insts[active as usize].remaining;
        if let Some(base) = base {
            self.buffs.insts[active as usize].remaining = Some(
                base.mul(
                    Fp::ONE
                        + s.plan
                            .talent
                            .duration_each
                            .mul(Fp::from_int(s.charges as i64)),
                ),
            );
        }
        let per = s
            .plan
            .talent
            .attack_each
            .mul(Fp::from_int(s.charges as i64));
        if per != Fp::ZERO {
            let b = self.buffs.register(BuffSpec::simple(
                "equipment_charge_attack",
                SourceKind::Talent,
                None,
                vec![(Attr::Atk, FormulaItem::Multiplier, per)],
            ));
            s.attack = self.add_buff(b, o, Some(o));
        }
        if let Some(life) = s.plan.opener.guard_seconds {
            let b = self.buffs.register(BuffSpec::simple(
                "equipment_charge_predelay_guard",
                SourceKind::Skill,
                Some(life),
                vec![],
            ));
            if let Some(i) = self.add_buff(b, o, Some(o)) {
                self.equipment_charge_runtime
                    .guards
                    .insert(o, (i, Fp::ONE - s.plan.talent.predelay_guard));
            }
        }
        self.rebuild_range(o);
        let targets: Vec<_> = self
            .select_operator_targets(o, usize::MAX)
            .into_iter()
            .filter(|&t| {
                if self.changeable_motion_mode(t) != 0 {
                    return false;
                }
                if self.world.blocked_by[t as usize] == Some(o) {
                    return true;
                }
                let op = self.world.op[o as usize].as_ref().unwrap();
                let cell = World::cell_of(self.world.pos[t as usize]);
                s.plan.opener.grid.iter().any(|&(r, c)| {
                    let (r, c) = super::deploy::rotate(r, c, op.range_dir);
                    op.tile.row + r == cell.row && op.tile.col + c == cell.col
                })
            })
            .collect();
        let atk = self.world.attrs[o as usize].get(Attr::Atk);
        s.opened = true;
        let opener = s.plan.opener.clone();
        self.equipment_charge_runtime.prepared.insert(o, s);
        self.normal_spell_observers(o, &targets);
        for _ in 0..opener.hits {
            for &t in &targets {
                if self.world.alive[t as usize] {
                    self.deal_normal_damage_ex(
                        o,
                        t,
                        atk.mul(opener.scale),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                        false,
                    );
                    if opener.arts > Fp::ZERO && self.world.alive[t as usize] {
                        self.deal_normal_damage_ex(
                            o,
                            t,
                            atk.mul(opener.arts),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                        );
                    }
                }
            }
        }
    }
    /// A skill's native cost modifiers are the only calls to this bridge;
    /// deploy, ordinary merchant payments and positive DP changes never enter.
    pub(crate) fn equipment_charge_cost_paid(&mut self, o: Uid, amount: i64) {
        if self.world.op[o as usize].as_ref().is_some_and(|p| {
            self.ops[p.template as usize]
                .equipment_charge_plan
                .is_some()
        }) {
            self.equipment_family_paid(o, amount);
        }
    }
    pub(crate) fn equipment_charge_taken(&self, o: Uid) -> Fp {
        self.equipment_charge_runtime
            .guards
            .get(&o)
            .filter(|(i, _)| !self.buffs.insts[*i as usize].finished)
            .map_or(Fp::ONE, |(_, s)| *s)
    }
    /// Combo starts with the opener's five hits, so the existing alternating
    /// steady-state consumer starts with ten and then continues five/ten.
    pub(crate) fn equipment_charge_combo_first(&self, o: Uid, old: usize) -> usize {
        self.equipment_charge_runtime
            .prepared
            .get(&o)
            .filter(|s| s.opened && s.plan.opener.hits == 5)
            .map_or(old, |_| 1)
    }
    pub(crate) fn equipment_charge_finish(&mut self, o: Uid) {
        if let Some(s) = self.equipment_charge_runtime.prepared.remove(&o) {
            if let Some(i) = s.attack {
                if !self.buffs.insts[i as usize].finished {
                    self.remove_buff(i, "equipment_charge_skill_end");
                }
            }
        }
        if let Some((i, _)) = self.equipment_charge_runtime.guards.remove(&o) {
            if !self.buffs.insts[i as usize].finished {
                self.remove_buff(i, "equipment_charge_skill_end");
            }
        }
    }
}
