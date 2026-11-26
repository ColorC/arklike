//! [STUB ReplacementSkillFixed/BoomberangBehaviour/BuffDuringCasting]
//! Literal compound attacks use ordinary skill spending, targeting, damage,
//! abnormal Buff removal and projectile flight/reach.
use crate::{
    battle::Battle,
    buff,
    data::{Cell, DamageType},
    event::{Kind as EventKind, Payload, Sink},
    fp::Fp,
    next_attack_extra::{Kind, Plan},
    world::Uid,
};
use std::sync::Arc;

const HARMFUL: u32 = buff::ABN_STUNNED
    | buff::ABN_FROZEN
    | buff::ABN_COLD
    | buff::ABN_PALSY
    | buff::ABN_SLEEP
    | buff::ABN_LEVITATE
    | buff::ABN_UNMOVABLE_ANY
    | buff::ABN_DISARMED_ANY
    | buff::ABN_DISARMED_COMBAT
    | buff::ABN_SILENCED
    | buff::ABN_FEARED;

impl<S: Sink> Battle<S> {
    fn next_attack_extra_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .next_attack_extra
            .clone()
    }
    pub(crate) fn next_attack_extra_can_cleanse(&self, owner: Uid) -> bool {
        self.next_attack_extra_plan(owner)
            .is_some_and(|p| p.kind == Kind::Cleanse)
    }
    fn next_attack_extra_charged(&self, owner: Uid) -> bool {
        // 蓄力 is a complete second SP bar, not a partially filled reserve.
        self.skill_state(owner).is_some_and(|s| {
            let def = self.ops[s.def as usize].skill.as_ref().unwrap();
            s.charges > 0 && s.sp >= def.sp_cost
        })
    }
    pub(crate) fn next_attack_extra_range_contains(&self, owner: Uid, cell: Cell) -> Option<bool> {
        let p = self.next_attack_extra_plan(owner)?;
        if p.kind != Kind::ChargedCombo
            || !self.skill_ready(owner)
            || !self.next_attack_extra_charged(owner)
        {
            return None;
        }
        let op = self.world.op[owner as usize].as_ref()?;
        // 假设：文字“攻击距离+2”沿部署朝向延长每条原范围行，保留原侧宽。
        // Start from the actual ordinary range, including other Buff extensions.
        let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
        Some((0..=2).any(|extra| {
            let row = cell.row - dr * extra;
            let col = cell.col - dc * extra;
            if row < 0 || col < 0 || row >= self.level.height || col >= self.level.width {
                return false;
            }
            let bit = (row * self.level.width + col) as usize;
            op.range_bits
                .get(bit / 64)
                .is_some_and(|v| v & (1u64 << (bit % 64)) != 0)
        }))
    }
    pub(crate) fn next_attack_extra_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.next_attack_extra_plan(owner) else {
            return true;
        };
        let u = owner as usize;
        self.world.alive[u]
            && self.world.op_state[u] != super::combat::OP_BORN
            && self.world.op_cast[u].is_none()
            && self.world.op_skill_cast[u].is_none()
            && (p.kind == Kind::Cleanse
                || self.world.abnormal[u]
                    & (buff::ABN_STUNNED
                        | buff::ABN_FROZEN
                        | buff::ABN_PALSY
                        | buff::ABN_LEVITATE
                        | buff::ABN_SLEEP
                        | buff::ABN_DISARMED_ANY
                        | buff::ABN_DISARMED_COMBAT
                        | buff::ABN_FEARED)
                    == 0)
            && self.normal_attack_ready(owner, false, false)
            && self.select_operator_target(owner).is_some()
    }
    pub(crate) fn prepare_next_attack_extra(&mut self, owner: Uid) -> bool {
        let Some(p) = self.next_attack_extra_plan(owner) else {
            return false;
        };
        let charged = p.kind == Kind::ChargedCombo && self.next_attack_extra_charged(owner);
        if let Some((target, _, _, _)) = self.select_operator_target(owner) {
            self.next_attack_extra_pending
                .insert(owner, (target, charged));
        }
        charged
    }
    pub(crate) fn cast_next_attack_extra(&mut self, owner: Uid) -> bool {
        let Some(p) = self.next_attack_extra_plan(owner) else {
            return false;
        };
        // Save the target before SP spending removes the charged range.
        let (target, charged) = self
            .next_attack_extra_pending
            .remove(&owner)
            .expect("next-attack readiness selected target");
        if p.kind == Kind::Cleanse {
            for b in self.buffs.by_owner[owner as usize].clone() {
                if self.buffs.spec_of(b).abnormal & HARMFUL != 0 {
                    self.remove_buff(b, "next_attack_cleanse");
                }
            }
            self.world.state_abn[owner as usize] &= !HARMFUL;
            let pre = self.world.attrs[owner as usize];
            self.recompute_attrs(owner, &pre);
            self.world.op_state[owner as usize] = super::combat::OP_IDLE;
        }
        // 假设：文字未规定前后摇；本次替换攻击在普通技能释放点结算，
        // 投射物仍逐段飞行，下一次普攻等待普通攻击间隔。
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        let hits = if p.kind == Kind::ChargedCombo {
            if charged {
                3
            } else {
                2
            }
        } else {
            1
        };
        if let Some((key, speed)) = &p.projectile {
            let spec = Arc::new(crate::nodes::ProjSpec {
                key: key.clone(),
                speed: *speed,
                area: None,
                actions: vec![],
                reached_actions: vec![],
                hits: None,
            });
            self.spawn_projectile(
                spec,
                Some(owner),
                target,
                self.world.pos[owner as usize],
                super::projectile::Payload::NextAttackExtra(p.clone(), p.max_hits),
            );
        } else {
            for _ in 0..hits {
                self.next_attack_extra_hit(owner, target, &p, 1);
            }
        }
        let id = self.ops[self.skill_state(owner).unwrap().def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let src = self.world.uref(owner);
        self.emit(EventKind::SkillEnd, Some(src), None, || Payload::SkillEnd {
            skill_id: id,
            reason: "next_attack_complete",
        });
        self.env_skill_event(owner, false);
        true
    }
    pub(crate) fn next_attack_extra_hit(
        &mut self,
        owner: Uid,
        target: Uid,
        p: &Arc<Plan>,
        remaining: u32,
    ) {
        if !self.world.alive[owner as usize] || !self.world.alive[target as usize] {
            return;
        }
        let attack = self.world.attack[owner as usize].unwrap();
        let dtype = if matches!(p.kind, Kind::Bounce | Kind::Cleanse) {
            DamageType::Physical
        } else {
            attack.damage_type
        };
        let (scale, pen) = self
            .cond_attack(owner, target, dtype)
            .unwrap_or((Fp::ONE, Fp::ZERO));
        let killed = self.deal_normal_damage_killed(
            owner,
            target,
            self.world.stats[owner as usize].atk.mul(p.scale).mul(scale),
            dtype,
            attack.penetrate_ratio + self.attacker_pen_ratio(owner, dtype),
            attack.penetrate_fixed + pen,
            false,
        );
        if p.kind == Kind::KillRefill && killed {
            let cost = self.ops[self.skill_state(owner).unwrap().def as usize]
                .skill
                .as_ref()
                .unwrap()
                .sp_cost;
            self.modify_entity_sp(owner, cost, true, "next_attack_kill_refill");
        }
        if p.kind == Kind::Bounce && remaining > 1 {
            // 假设：times includes first contact; each hop must select ANOTHER
            // live, normally targetable enemy in attack range, nearest then uid.
            // Previously hit enemies remain candidates, enabling A -> B -> A.
            let next = self
                .select_operator_targets(owner, usize::MAX)
                .into_iter()
                .filter(|&t| t != target)
                .min_by_key(|&t| {
                    (
                        crate::route::distance(
                            self.world.pos[target as usize],
                            self.world.pos[t as usize],
                        ),
                        t,
                    )
                });
            if let Some(next) = next {
                let (key, speed) = p.projectile.as_ref().unwrap();
                let spec = Arc::new(crate::nodes::ProjSpec {
                    key: key.clone(),
                    speed: *speed,
                    area: None,
                    actions: vec![],
                    reached_actions: vec![],
                    hits: None,
                });
                self.spawn_projectile(
                    spec,
                    Some(owner),
                    next,
                    self.world.pos[target as usize],
                    super::projectile::Payload::NextAttackExtra(p.clone(), remaining - 1),
                );
            }
        }
    }
}
