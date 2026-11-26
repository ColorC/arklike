//! [STUB AroundTargetRangedAttack/RotateAroundMovement] Shared orbit lifecycle;
//! ordinary skill orders, damage mitigation, healing and Buff cleanup.
use crate::{
    battle::Battle,
    data::DamageType,
    event::{Kind as Event, Payload, Sink},
    fp::Fp,
    prefab_around_target::{Kind, Plan},
    world::Uid,
};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
}
struct State {
    plan: Arc<Plan>,
    buff: u32,
    last: Fp,
    end: Option<Fp>,
    orbs: Vec<Orb>,
}
struct Orb {
    id: u32,
    target: Uid,
    start_angle: Fp,
    angle: Fp,
    ready: Fp,
    contacts: BTreeMap<Uid, Contact>,
}
struct Contact {
    next: Fp,
    slow: Option<u32>,
}

fn position(origin: (Fp, Fp), radius: Fp, angle: Fp) -> (Fp, Fp) {
    let a = angle.to_f64().to_radians();
    (
        origin.0 + radius.mul(Fp::from_data(a.cos())),
        origin.1 + radius.mul(Fp::from_data(a.sin())),
    )
}
impl<S: Sink> Battle<S> {
    fn around_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .around_target
            .clone()
    }
    fn around_active_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let b = self.skill_state(owner)?.active?;
        if !self.world.alive[owner as usize] || self.buffs.insts[b as usize].finished {
            return None;
        }
        self.around_plan(owner)
    }
    fn around_targets(&self, owner: Uid, p: &Plan) -> Vec<Uid> {
        if p.kind == Kind::Shield {
            return vec![owner];
        }
        let mut targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(owner, t, 1)
                    && self.world.unit_meta[t as usize].actual_character
                    && self.world.unit_meta[t as usize].token_host.is_none()
                    && self.world.abnormal[t as usize] & crate::buff::ABN_ALLY_TARGET_FREE == 0
                    && self.multi_target_in_range(owner, t)
            })
            .collect();
        // Prose specifies ground preference, but no equal-priority tie break.
        // Use deployment tile height, then stable registration order.
        targets.sort_by_key(|&t| {
            let ground = self.world.op[t as usize]
                .as_ref()
                .and_then(|o| self.level.tile(o.tile))
                .is_some_and(|tile| tile.height_type == 0);
            (!ground, t)
        });
        targets.truncate(p.v("max_target").floor_int() as usize);
        targets
    }
    pub(crate) fn around_target_ready(&self, owner: Uid) -> bool {
        self.around_plan(owner).is_none_or(|p| {
            !self.around_targets(owner, &p).is_empty()
                && (p.kind != Kind::Fireballs || p.trait_scale.is_some())
        })
    }
    pub(crate) fn cast_around_target(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.around_plan(owner) else {
            return false;
        };
        self.finish_around_target(owner);
        let Some(buff) = self.add_buff(spec, owner, Some(owner)) else {
            return true;
        };
        self.buffs.insts[buff as usize].remaining = p.duration;
        if let Some(mut s) = self.skill_state(owner) {
            s.active = Some(buff);
            self.set_skill_state(owner, s);
        }
        self.skill_active_since.insert(owner, self.frame);
        self.rebuild_range(owner);
        let mut orbs = Vec::new();
        for target in self.around_targets(owner, &p) {
            for n in 0..p.input.projectile_count {
                self.proj_seq += 1;
                let start_angle = if p.input.use_character_direction_as_forward {
                    use crate::snapshot::Direction;
                    Fp::from_int(
                        match self.world.op[owner as usize].as_ref().unwrap().range_dir {
                            Direction::Right => 0,
                            Direction::Up => 90,
                            Direction::Left => 180,
                            Direction::Down => 270,
                        },
                    )
                } else {
                    Fp::ZERO
                } + Fp::from_int(360 * n as i64)
                    .div(Fp::from_int(p.input.projectile_count as i64));
                let orb = Orb {
                    id: self.proj_seq,
                    target,
                    start_angle,
                    angle: Fp::ZERO,
                    ready: self.play_time,
                    contacts: BTreeMap::new(),
                };
                self.around_event(Event::ProjectileEmit, owner, &p, &orb, "orbit_start", 0);
                orbs.push(orb);
            }
        }
        self.around_target_runtime.states.insert(
            owner,
            State {
                plan: p.clone(),
                buff,
                last: self.play_time,
                end: p.duration.map(|d| self.play_time + d),
                orbs,
            },
        );
        true
    }
    fn around_event(
        &mut self,
        ev: Event,
        owner: Uid,
        p: &Plan,
        orb: &Orb,
        reason: &'static str,
        hits: usize,
    ) {
        let pos = position(
            self.world.pos[orb.target as usize],
            Fp::from_data(p.input.projectile_around_radius as f64),
            orb.start_angle + if p.clockwise { -orb.angle } else { orb.angle },
        );
        let (src, dst) = (self.world.uref(owner), self.world.uref(orb.target));
        self.emit(ev, Some(src), Some(dst), || Payload::Raw {
            logic:
                json!({"id":orb.id,"key":p.input.base_projectile_key,"reason":reason,"hits":hits,
                "angle":orb.angle.to_f64(),"speed":p.speed.to_f64(),"path_id":p.input.path_id,
                "component_ordinal":p.input.component_ordinal})
                .as_object()
                .unwrap()
                .clone(),
            pre: Default::default(),
            post: json!({"x":pos.0.to_f64(),"y":pos.1.to_f64()})
                .as_object()
                .unwrap()
                .clone(),
        });
    }
    fn stop_around_orb(&mut self, owner: Uid, p: &Plan, mut orb: Orb, reason: &'static str) {
        for (_, c) in std::mem::take(&mut orb.contacts) {
            if let Some(b) = c.slow {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "orbit_contact_end");
                }
            }
        }
        self.around_event(Event::ProjectileReach, owner, p, &orb, reason, 0);
    }
    pub(crate) fn finish_around_target(&mut self, owner: Uid) {
        if let Some(s) = self.around_target_runtime.states.remove(&owner) {
            for orb in s.orbs {
                self.stop_around_orb(owner, &s.plan, orb, "orbit_end");
            }
        }
    }
    pub(crate) fn tick_around_target(&mut self) {
        let states = std::mem::take(&mut self.around_target_runtime.states);
        for (owner, mut s) in states {
            let running = self.world.alive[owner as usize]
                && self
                    .skill_state(owner)
                    .is_some_and(|v| v.active == Some(s.buff))
                && !self.buffs.insts[s.buff as usize].finished
                && s.end.is_none_or(|t| self.play_time < t);
            if !running {
                for orb in s.orbs {
                    self.stop_around_orb(owner, &s.plan, orb, "orbit_end");
                }
                continue;
            }
            let elapsed = (self.play_time - s.last).max(Fp::ZERO);
            s.last = self.play_time;
            let p = &s.plan;
            let mut kept = Vec::new();
            for mut orb in s.orbs {
                if !self.world.alive[orb.target as usize] {
                    self.stop_around_orb(owner, p, orb, "target_lost");
                    continue;
                }
                // Prose leaves collision slowdown unspecified: use the asset's
                // reduction while in contact, and integrate actual angle.
                let speed = p.speed.mul(if orb.contacts.is_empty() {
                    Fp::ONE
                } else {
                    Fp::ONE - p.slowdown
                });
                orb.angle += speed.mul(elapsed);
                if let Some(max) = p.max_angle {
                    orb.angle = orb.angle.min(max);
                }
                let pos = position(
                    self.world.pos[orb.target as usize],
                    Fp::from_data(p.input.projectile_around_radius as f64),
                    orb.start_angle + if p.clockwise { -orb.angle } else { orb.angle },
                );
                let mut contacts: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(owner, t, 2)
                            && !self.world.enemy[t as usize].is_some_and(|e| e.flying)
                            && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET
                                == 0
                            && crate::route::distance(pos, self.world.pos[t as usize])
                                <= p.contact_radius
                    })
                    .collect();
                contacts.sort_by_key(|&t| (self.remaining_distance(t), t));
                if p.kind == Kind::Shield {
                    let left: Vec<_> = orb
                        .contacts
                        .keys()
                        .copied()
                        .filter(|t| !contacts.contains(t))
                        .collect();
                    for t in left {
                        if let Some(c) = orb.contacts.remove(&t) {
                            if let Some(b) = c.slow {
                                self.remove_buff(b, "orbit_target_left");
                            }
                        }
                    }
                    for t in contacts {
                        let c = orb.contacts.entry(t).or_insert_with(|| Contact {
                            next: self.play_time,
                            slow: None,
                        });
                        if c.slow.is_none_or(|b| self.buffs.insts[b as usize].finished) {
                            c.slow = self.literal_cc_status(owner, t, "sluggish", p.v("sluggish"));
                        }
                        if c.next <= self.play_time {
                            c.next += p.v("interval");
                            self.around_damage(
                                owner,
                                t,
                                owner,
                                p.v("shield_atk_scale"),
                                p.v("heal_ratio"),
                            );
                        }
                    }
                } else if orb.ready <= self.play_time {
                    if let Some(&t) = contacts.first() {
                        orb.ready = self.play_time + p.v("cooldown");
                        self.around_damage(
                            owner,
                            t,
                            orb.target,
                            p.v("atk_scale"),
                            p.trait_scale.expect("bound orbit trait"),
                        );
                        self.around_event(Event::ProjectileReach, owner, p, &orb, "orbit_hit", 1);
                    }
                }
                if p.max_angle.is_some_and(|max| orb.angle >= max) {
                    self.stop_around_orb(owner, p, orb, "orbit_complete");
                } else {
                    kept.push(orb);
                }
            }
            s.orbs = kept;
            if s.orbs.is_empty() {
                self.remove_buff(s.buff, "orbit_complete");
                self.flush_finished_buff_native(s.buff);
            } else {
                self.around_target_runtime.states.insert(owner, s);
            }
        }
    }
    fn around_damage(&mut self, owner: Uid, target: Uid, recipient: Uid, scale: Fp, heal: Fp) {
        let before = self.world.hp[target as usize];
        self.deal_damage(
            owner,
            target,
            self.world.stats[owner as usize].atk.mul(scale),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
        );
        // HP storage can retain a negative value after a lethal packet. Only
        // HP actually lost is available for these damage-to-healing clauses.
        let dealt = (before - self.world.hp[target as usize].max(Fp::ZERO)).max(Fp::ZERO);
        if dealt > Fp::ZERO && self.world.alive[recipient as usize] {
            self.heal(owner, recipient, dealt.mul(heal));
        }
    }
    pub(crate) fn around_target_attack(
        &self,
        owner: Uid,
        scale: Fp,
        times: u32,
        dtype: DamageType,
    ) -> (Fp, u32, DamageType) {
        if let Some(p) = self
            .around_active_plan(owner)
            .filter(|p| p.kind == Kind::Shield)
        {
            // "三连击攻击所有阻挡的敌人"; ordinary attacks stay in the common
            // attack timing / hit / mitigation path while the shield is out.
            (scale.mul(p.v("attack@atk_scale")), 3, DamageType::Magical)
        } else {
            (scale, times, dtype)
        }
    }
    pub(crate) fn around_target_attack_targets(&self, owner: Uid, targets: Vec<Uid>) -> Vec<Uid> {
        if self
            .around_active_plan(owner)
            .is_some_and(|p| p.kind == Kind::Shield)
        {
            self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize] && self.world.blocked_by[t as usize] == Some(owner)
                })
                .collect()
        } else {
            targets
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn orbit_uses_angle_and_translated_centre() {
        let p = position(
            (Fp::from_int(3), Fp::from_int(2)),
            Fp::ONE,
            Fp::from_int(90),
        );
        assert!((p.0 - Fp::from_int(3)).abs() < Fp::from_data(0.00001));
        assert!((p.1 - Fp::from_int(3)).abs() < Fp::from_data(0.00001));
    }
}
