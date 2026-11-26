//! [STUB TriggeredBuff] Allied markers trigger through ordinary heal and buff paths.
use crate::{
    area_support::Plan,
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::{Kind, Payload, Sink},
    fp::Fp,
    world::Uid,
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    fn area_support_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .area_support
            .clone()
    }
    fn area_support_has_marker(&self, target: Uid, key: &str) -> bool {
        self.buffs
            .by_owner
            .get(target as usize)
            .is_some_and(|buffs| {
                buffs.iter().any(|&id| {
                    !self.buffs.insts[id as usize].finished
                        && self.buffs.specs[self.buffs.insts[id as usize].spec as usize].key == key
                })
            })
    }
    fn area_support_pedro_targets(&self, owner: Uid, count: usize) -> Vec<Uid> {
        let mut targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&target| {
                self.world.alive[target as usize] && self.multi_target_in_range(owner, target)
            })
            .collect();
        targets.sort_by_key(|&target| {
            (
                self.area_support_has_marker(target, "pedro_s_2[trigger]"),
                target,
            )
        });
        targets.truncate(count);
        targets
    }
    fn area_support_zebra_target(&self, owner: Uid) -> Option<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&target| {
                self.world.alive[target as usize]
                    && self.world.hp[target as usize].mul(Fp::from_int(2))
                        < self.world.stats[target as usize].max_hp
                    && !self.area_support_has_marker(target, "zebra_s_1[effect]")
                    && self.multi_target_in_range(owner, target)
            })
            .min_by_key(|&target| {
                (
                    self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp),
                    target,
                )
            })
    }
    pub(crate) fn area_support_ready(&self, owner: Uid) -> bool {
        let Some(plan) = self.area_support_plan(owner) else {
            return true;
        };
        match plan.as_ref() {
            Plan::Pedro { targets, .. } => {
                !self.area_support_pedro_targets(owner, *targets).is_empty()
            }
            Plan::Zebra { .. } => {
                self.normal_attack_ready(owner, false, false)
                    && self.area_support_zebra_target(owner).is_some()
            }
        }
    }
    pub(crate) fn cast_area_support(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.area_support_plan(owner) else {
            return false;
        };
        match plan.as_ref() {
            Plan::Pedro { targets, .. } => {
                for target in self.area_support_pedro_targets(owner, *targets) {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "pedro_s_2[trigger]",
                        SourceKind::Skill,
                        None,
                        vec![],
                    ));
                    self.add_buff(spec, target, Some(owner));
                }
            }
            Plan::Zebra { duration, hot } => {
                if let Some(target) = self.area_support_zebra_target(owner) {
                    let mut spec = BuffSpec::simple(
                        "zebra_s_1[effect]",
                        SourceKind::Skill,
                        Some(*duration),
                        vec![(Attr::HpRecoveryPerSec, FormulaItem::Addition, *hot)],
                    );
                    spec.abnormal = crate::buff::ABN_CAMOUFLAGE;
                    spec.native_abnormal_flags = Ok(1i64 << 17); // [STUB Camouflage] 获得迷彩。
                    let spec = self.buffs.register(spec);
                    self.add_buff(spec, target, Some(owner));
                }
                if let Some(attack) = self.world.attack[owner as usize].as_mut() {
                    attack.timer.next();
                }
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
            reason: "literal_support_complete",
        });
        true
    }
    pub(crate) fn tick_area_support(&mut self) {
        let mut markers = Vec::new();
        for target in self.live_ops.clone() {
            for id in self
                .buffs
                .by_owner
                .get(target as usize)
                .cloned()
                .unwrap_or_default()
            {
                if self.buffs.specs[self.buffs.insts[id as usize].spec as usize].key
                    == "pedro_s_2[trigger]"
                {
                    markers.push((target, id));
                }
            }
        }
        for (target, marker) in markers {
            let Some(source) = self.buffs.insts[marker as usize].source else {
                continue;
            };
            let Some(plan) = self.area_support_plan(source) else {
                continue;
            };
            let Plan::Pedro {
                hp_ratio,
                scale,
                duration,
                taunt,
                ..
            } = plan.as_ref()
            else {
                continue;
            };
            if !self.world.alive[target as usize]
                || self.world.hp[target as usize]
                    >= self.world.stats[target as usize].max_hp.mul(*hp_ratio)
            {
                continue;
            }
            self.heal(
                source,
                target,
                self.world.stats[source as usize].atk.mul(*scale),
            );
            let spec = self.buffs.register(BuffSpec::simple(
                "pedro_s_2[taunt]",
                SourceKind::Skill,
                Some(*duration),
                vec![(Attr::TauntLevel, FormulaItem::Addition, *taunt)],
            ));
            self.add_buff(spec, target, Some(source));
            self.remove_buff(marker, "literal_support_triggered");
        }
    }
}
