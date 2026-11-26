//! [STUB AuraAbility] Ticks duration auras and on-kill first-talent effects.
use crate::{
    area_mode::Plan,
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, OverrideType, SourceKind},
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Current {
    pub pos: crate::data::Cell,
    pub dr: i32,
    pub dc: i32,
    pub next: Fp,
    pub steps: u8,
}

impl<S: Sink> Battle<S> {
    fn area_mode_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .area_mode
            .clone()
    }
    pub(crate) fn cast_area_mode(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(plan) = self.area_mode_plan(owner) else {
            return false;
        };
        let active = self.add_buff(spec, owner, Some(owner));
        if let Some(skill) = self.world.op[owner as usize]
            .as_mut()
            .and_then(|op| op.skill.as_mut())
        {
            skill.active = active;
        }
        self.skill_active_since.insert(owner, self.frame);
        if let Plan::Ascalon { atk, .. } = plan.as_ref() {
            let spec = self.buffs.register(BuffSpec::simple(
                "literal_ascalon_atk",
                SourceKind::Skill,
                None,
                vec![(Attr::Atk, FormulaItem::Multiplier, *atk)],
            ));
            if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
                self.world.op[owner as usize]
                    .as_mut()
                    .unwrap()
                    .skill_buffs
                    .push(buff);
            }
        }
        if let Plan::Siege {
            atk, max_target, ..
        } = plan.as_ref()
        {
            let spec = self.buffs.register(BuffSpec::simple(
                "literal_siege_atk",
                SourceKind::Skill,
                None,
                vec![(Attr::Atk, FormulaItem::Multiplier, *atk)],
            ));
            if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
                self.world.op[owner as usize]
                    .as_mut()
                    .unwrap()
                    .skill_buffs
                    .push(buff);
            }
            let mut spec =
                BuffSpec::simple("literal_siege_targets", SourceKind::Skill, None, vec![]);
            spec.effect = crate::buff::Effect::AttackModifier(crate::buff::AttackMod {
                scale: Fp::ONE,
                times: 1,
                max_target: *max_target,
                dtype: None,
            });
            let spec = self.buffs.register(spec);
            if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
                self.world.op[owner as usize]
                    .as_mut()
                    .unwrap()
                    .skill_buffs
                    .push(buff);
            }
        }
        if let Plan::Leizi { base_attack_time, .. } = plan.as_ref() {
            let spec = self.buffs.register(BuffSpec::simple(
                "literal_leizi_interval",
                SourceKind::Skill,
                None,
                vec![(Attr::BaseAttackTime, FormulaItem::Addition, *base_attack_time)],
            ));
            if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
                self.world.op[owner as usize]
                    .as_mut()
                    .unwrap()
                    .skill_buffs
                    .push(buff);
            }
        }
        self.rebuild_range(owner);
        true
    }
    pub(crate) fn area_mode_normal_attack(&mut self, owner: Uid) -> bool {
        let Some(plan) = self.area_mode_plan(owner) else {
            return false;
        };
        let max_target = match plan.as_ref() {
            Plan::Siege { max_target, .. } => *max_target,
            Plan::Leizi { .. } => 1,
            _ => return false,
        };
        if self
            .skill_state(owner)
            .is_none_or(|skill| skill.active.is_none())
        {
            return false;
        }
        if let Some(cast) = self.world.op_cast[owner as usize].as_ref() {
            if cast.hit.is_some() && cast.spells_done == 0 && cast.replacement.is_none() {
                self.world.op_cast[owner as usize] = None;
                self.world.op_state[owner as usize] = crate::systems::combat::OP_IDLE;
            } else {
                return false;
            }
        }
        if !self.normal_attack_ready(owner, false, false) {
            return true;
        }
        if let Plan::Leizi { attack_scale, radius, .. } = plan.as_ref() {
            let targets = self.select_operator_targets(owner, 1);
            if targets.is_empty() {
                return true;
            }
            self.world.attack[owner as usize]
                .as_mut()
                .unwrap()
                .timer
                .next();
            let centre = self.world.pos[targets[0] as usize];
            for target in self.live_hostiles() {
                if self.world.alive[target as usize]
                    && self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && crate::route::distance(centre, self.world.pos[target as usize]) <= *radius
                {
                    self.deal_damage(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk.mul(*attack_scale),
                        crate::data::DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            let cell = crate::world::World::cell_of(centre);
            let currents = self.area_mode_currents.entry(owner).or_default();
            for (dr, dc) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                currents.push(Current {
                    pos: cell,
                    dr,
                    dc,
                    next: self.play_time + Fp::from_data(0.6),
                    steps: 0,
                });
            }
            self.gain_sp(owner, 2);
            return true;
        }
        let targets = self.select_operator_targets(owner, max_target as usize);
        if targets.is_empty() {
            return true;
        }
        let input_target = targets[0];
        let dtype = self.world.attack[owner as usize].unwrap().damage_type;
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        self.op_deliver(
            owner,
            crate::world::OpHit {
                recover_sp: true,
                selector: None,
                replacement_targets: None,
                input_target,
                targets,
                times: 1,
                scale: Fp::ONE,
                dtype,
                healer: false,
                cc: vec![],
                proj: None,
                reselect: None,
                area: None,
            },
        );
        true
    }
    pub(crate) fn tick_area_mode(&mut self) {
        for owner in self.live_ops.clone() {
            if !self.world.alive[owner as usize]
                || self
                    .skill_state(owner)
                    .is_none_or(|skill| skill.active.is_none())
            {
                continue;
            }
            let Some(plan) = self.area_mode_plan(owner) else {
                continue;
            };
            match plan.as_ref() {
                Plan::Ascalon { slow, .. } => {
                    for target in self.live_hostiles() {
                        if !self.world.alive[target as usize]
                            || self.world.enemy[target as usize].is_some_and(|enemy| enemy.flying)
                            || self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE != 0
                            || !self.multi_target_in_range(owner, target)
                        {
                            continue;
                        }
                        let spec = self.buffs.register(BuffSpec::simple(
                            "literal_ascalon_ground_aura",
                            SourceKind::Skill,
                            Some(self.dt.mul(Fp::from_int(2))),
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, *slow)],
                        ));
                        self.add_buff(spec, target, Some(owner));
                    }
                }
                Plan::Swire { scale, talent_atk } => {
                    for target in self.live_ops.clone() {
                        let Some(op) = self.world.op[target as usize].as_ref() else {
                            continue;
                        };
                        if !self.world.alive[target as usize]
                            || !self.ops[op.template as usize].melee
                            || !self.multi_target_in_range(owner, target)
                        {
                            continue;
                        }
                        let spec = self.buffs.register(BuffSpec::simple(
                            "literal_swire_talent_aura",
                            SourceKind::Skill,
                            Some(self.dt.mul(Fp::from_int(2))),
                            vec![(Attr::Atk, FormulaItem::Multiplier, talent_atk.mul(*scale))],
                        ));
                        self.add_buff(spec, target, Some(owner));
                    }
                }
                Plan::Siege {
                    sp_recovery,
                    ally_count,
                    ..
                } => {
                    let centre = self.world.op[owner as usize].as_ref().unwrap().tile;
                    let allies = self.live_ops.iter().filter(|&&target| {
                        if !self.world.alive[target as usize] {
                            return false;
                        }
                        let cell = crate::world::World::cell_of(self.world.pos[target as usize]);
                        (cell.row - centre.row).abs() <= 1 && (cell.col - centre.col).abs() <= 1
                    });
                    if allies.count() >= *ally_count {
                        let spec = self.buffs.register(BuffSpec::simple(
                            "literal_siege_sp_recovery",
                            SourceKind::Skill,
                            Some(self.dt.mul(Fp::from_int(2))),
                            vec![(Attr::SpRecoveryPerSec, FormulaItem::Addition, *sp_recovery)],
                        ));
                        self.add_buff(spec, owner, Some(owner));
                    }
                }
                Plan::Leizi {
                    current_scale,
                    prob,
                    tremble,
                    ..
                } => self.tick_leizi_currents(owner, *current_scale, *prob, *tremble),
            }
        }
    }
    fn tick_leizi_currents(&mut self, owner: Uid, scale: Fp, prob: Fp, tremble: Fp) {
        let mut currents = self.area_mode_currents.remove(&owner).unwrap_or_default();
        let mut kept = Vec::new();
        for mut current in currents {
            if self.play_time < current.next {
                kept.push(current);
                continue;
            }
            for target in self.live_hostiles() {
                if !self.world.alive[target as usize]
                    || crate::world::World::cell_of(self.world.pos[target as usize]) != current.pos
                {
                    continue;
                }
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[owner as usize].atk.mul(scale),
                    crate::data::DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                if self.roll(prob) {
                    let mut spec = BuffSpec::simple(
                        "literal_leizi_tremble",
                        SourceKind::Skill,
                        Some(tremble),
                        vec![],
                    );
                    spec.abnormal = crate::buff::ABN_DISARMED_COMBAT;
                    spec.native_abnormal_flags = Ok(1i64 << 31); // [STUB AbnormalFlag.DISARMED_COMBAT] 战栗。
                    spec.status_resistable = true;
                    let spec = self.buffs.register(spec);
                    self.add_buff(spec, target, Some(owner));
                }
            }
            if current.steps >= 3 {
                continue;
            }
            let candidate = crate::data::Cell {
                row: current.pos.row + current.dr,
                col: current.pos.col + current.dc,
            };
            let outside = candidate.row < 0
                || candidate.col < 0
                || candidate.row >= self.level.height
                || candidate.col >= self.level.width;
            let self_hit = candidate == self.world.op[owner as usize].as_ref().unwrap().tile;
            let blocked = outside
                || !self.level.tiles
                    [(candidate.row * self.level.width + candidate.col) as usize]
                    .walkable();
            if self_hit || blocked {
                current.dr = -current.dr;
                current.dc = -current.dc;
                current.steps = 0;
            }
            let next = crate::data::Cell {
                row: current.pos.row + current.dr,
                col: current.pos.col + current.dc,
            };
            if next.row < 0
                || next.col < 0
                || next.row >= self.level.height
                || next.col >= self.level.width
                || !self.level.tiles[(next.row * self.level.width + next.col) as usize].walkable()
            {
                continue;
            }
            current.pos = next;
            current.steps += 1;
            current.next = self.play_time + Fp::from_data(0.6);
            kept.push(current);
        }
        self.area_mode_currents.insert(owner, kept);
    }
    pub(crate) fn finish_area_mode(&mut self, owner: Uid) {
        self.area_mode_currents.remove(&owner);
    }
    pub(crate) fn area_mode_on_kill(&mut self, killer: Uid, victim: Uid) {
        let Some(plan) = self.area_mode_plan(killer) else {
            return;
        };
        if self
            .skill_state(killer)
            .is_none_or(|skill| skill.active.is_none())
            || self.world.enemy[victim as usize].is_some_and(|enemy| enemy.flying)
            || self.world.abnormal[victim as usize] & crate::buff::ABN_LEVITATE != 0
            || !self.multi_target_in_range(killer, victim)
        {
            return;
        }
        let Plan::Ascalon { radius, talent, .. } = plan.as_ref() else {
            return;
        };
        let Some(talent) = talent else {
            return;
        };
        let centre = self.world.pos[victim as usize];
        for target in self.live_hostiles() {
            if target == victim
                || !self.world.alive[target as usize]
                || crate::route::distance(centre, self.world.pos[target as usize]) > *radius
            {
                continue;
            }
            let mut spec = BuffSpec::simple(
                "literal_ascalon_first_talent",
                SourceKind::Skill,
                Some(talent.duration),
                vec![(Attr::MoveSpeed, FormulaItem::Multiplier, talent.slow)],
            );
            spec.override_type = OverrideType::Stack;
            spec.max_stack = talent.max_stack;
            spec.clear_all_when_time_up = true;
            let spec = self.buffs.register(spec);
            let stack = self
                .add_buff(spec, target, Some(killer))
                .map(|buff| self.buffs.insts[buff as usize].stack)
                .unwrap_or(1);
            self.add_literal_area_dot(
                killer,
                target,
                talent.ratio.mul(Fp::from_int(stack as i64)),
                talent.duration,
            );
        }
    }
}
