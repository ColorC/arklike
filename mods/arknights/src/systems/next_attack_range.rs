//! [STUB ReplacementSkill] Extra range damage accompanies the ordinary attack;
//! it neither replaces its damage nor changes its normal target range.
//! 假设：说明未规定动作时序，额外伤害沿用本次普通攻击的命中点。
use crate::{
    battle::Battle,
    data::DamageType,
    event::{Kind, Payload, Sink},
    fp::Fp,
    next_attack_range::Plan,
    skill::SkillType,
    world::{Uid, World},
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    pub(crate) fn next_attack_range_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .next_attack_range
            .clone()
    }

    pub(crate) fn begin_next_attack_range(&mut self, owner: Uid) -> bool {
        if self.next_attack_range_plan(owner).is_none()
            || !self.skill_ready(owner)
            || self.skill_locked(owner)
            || self.ops[self.skill_state(owner).unwrap().def as usize]
                .skill
                .as_ref()
                .unwrap()
                .skill_type
                != SkillType::Auto
        {
            return false;
        }
        // Called only after ordinary targeting/cast preflight succeeds. SP that
        // becomes ready during a running attack belongs to the following attack.
        self.cast_skill(owner, "auto")
    }

    pub(crate) fn cast_next_attack_range(&mut self, owner: Uid) -> bool {
        if self.next_attack_range_plan(owner).is_none() {
            return false;
        }
        self.next_attack_range_pending.insert(owner);
        true
    }

    pub(crate) fn finish_next_attack_range(&mut self, owner: Uid, reason: &'static str) {
        // 假设：攻击开始后被打断仍消耗该次技能，不向下一击遗留伤害。
        if !self.next_attack_range_pending.remove(&owner) {
            return;
        }
        self.end_next_attack_range(owner, reason);
    }

    fn end_next_attack_range(&mut self, owner: Uid, reason: &'static str) {
        let skill_id = self.ops[self.skill_state(owner).unwrap().def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let src = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(src), None, || Payload::SkillEnd {
            skill_id,
            reason,
        });
        self.env_skill_event(owner, false);
    }

    pub(crate) fn deliver_next_attack_range(&mut self, owner: Uid) {
        if !self.next_attack_range_pending.contains(&owner) {
            return;
        }
        let p = self
            .next_attack_range_plan(owner)
            .expect("armed range damage plan");
        let def = self.skill_state(owner).unwrap().def as usize;
        let grids = self.ops[def]
            .skill_range
            .as_ref()
            .expect("selected level rangeId grids");
        let op = self.world.op[owner as usize].as_ref().expect("attacker");
        let targets: Vec<_> = self
            .live_enemies
            .iter()
            .copied()
            .filter(|&target| {
                let t = target as usize;
                if !self.world.alive[t]
                    || self.world.disappeared[t]
                    || !self.target_side_matches(owner, target, 2)
                    || self.world.enemy[t].is_none()
                    || self.changeable_motion_mode(target) != 0
                {
                    return false;
                }
                // 假设：文字未指定碰撞边缘，沿用普通格范围的中心点归格；
                // 范围相对部署格旋转，不把 rangeId 当作普通攻击范围。
                let cell = World::cell_of(self.world.pos[t]);
                grids.iter().any(|&(r, c)| {
                    let (r, c) = super::deploy::rotate(r, c, op.range_dir);
                    cell.row == op.tile.row + r && cell.col == op.tile.col + c
                })
            })
            .collect();
        let atk = self.world.stats[owner as usize].atk.mul(p.scale);
        // Consume before damage callbacks: one additional packet per enemy,
        // never one packet per normal target/hit. True damage uses the host.
        self.next_attack_range_pending.remove(&owner);
        for target in targets {
            if !self.world.alive[owner as usize] {
                break;
            }
            self.deal_damage(owner, target, atk, DamageType::True, Fp::ZERO, Fp::ZERO);
        }
        self.end_next_attack_range(owner, "next_attack_complete");
    }
}
