//! [STUB FunnelAttack] Locks targets and ramps each floating unit independently.
use crate::{
    area_funnel::{Kind, Plan},
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
}
struct State {
    plan: Arc<Plan>,
    drones: Vec<Drone>,
    next: Fp,
    start: Fp,
    overdrive: bool,
    overdrive_since: Option<Fp>,
}
#[derive(Clone)]
struct Drone {
    target: Option<Uid>,
    hits: u32,
}

impl<S: Sink> Battle<S> {
    pub fn area_floating_unit_count(&self,owner:Uid)->usize{self.area_funnel_runtime.states.get(&owner).map_or(0,|s|s.drones.len())}

    fn area_funnel_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .area_funnel
            .clone()
    }
    pub(crate) fn cast_area_funnel(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(plan) = self.area_funnel_plan(owner) else {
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
        let spec = self.buffs.register(BuffSpec::simple(
            "literal_funnel_attributes",
            SourceKind::Skill,
            None,
            vec![
                (
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    if matches!(plan.kind, Kind::Rockr | Kind::Tmslot) {
                        Fp::ZERO
                    } else {
                        plan.atk
                    },
                ),
                (
                    Attr::AttackSpeed,
                    FormulaItem::Addition,
                    if plan.kind == Kind::Tmslot {
                        Fp::ZERO
                    } else {
                        plan.attack_speed
                    },
                ),
            ],
        ));
        if let Some(buff) = self.add_buff(spec, owner, Some(owner)) {
            self.world.op[owner as usize]
                .as_mut()
                .unwrap()
                .skill_buffs
                .push(buff);
        }
        if plan.kind == Kind::Whitw2 {
            if let Some(state) = self.area_funnel_runtime.states.get_mut(&owner) {
                for drone in &mut state.drones {
                    drone.target = None;
                    drone.hits = 0;
                }
                self.rebuild_range(owner);
                return true;
            }
        }
        self.area_funnel_runtime.states.insert(
            owner,
            State {
                drones: (0..plan.drones)
                    .map(|_| Drone {
                        target: None,
                        hits: 0,
                    })
                    .collect(),
                next: self.play_time + Fp::ONE,
                start: self.play_time,
                overdrive: false,
                overdrive_since: None,
                plan,
            },
        );
        self.rebuild_range(owner);
        true
    }
    pub(crate) fn tick_area_funnel(&mut self) {
        let mut states = std::mem::take(&mut self.area_funnel_runtime.states);
        for owner in self.live_ops.clone() {
            let Some(plan) = self.area_funnel_plan(owner) else {
                continue;
            };
            if plan.kind == Kind::Whitw2 && !states.contains_key(&owner) {
                states.insert(
                    owner,
                    State {
                        drones: (0..plan.drones)
                            .map(|_| Drone {
                                target: None,
                                hits: 0,
                            })
                            .collect(),
                        next: self.play_time + Fp::ONE,
                        start: self.play_time,
                        overdrive: false,
                        overdrive_since: None,
                        plan,
                    },
                );
            }
        }
        states.retain(|owner, _| self.world.alive[*owner as usize]);
        for (owner, state) in states.iter_mut() {
            if !self.world.alive[*owner as usize] {
                continue;
            }
            let (talent_cap,talent_silence,talent_extra)=self.small_b_funnel_stage(*owner);
            while state.drones.len()<state.plan.drones+talent_extra{state.drones.push(Drone{target:None,hits:0});}
            if !state.overdrive {
                let outside = state.drones.iter().any(|drone| {
                    drone.target.is_some_and(|target| {
                        self.world.alive[target as usize]
                            && !self.multi_target_in_range(*owner, target)
                    })
                });
                let ready = self.play_time - state.start >= Fp::from_int(20)
                    || (state.plan.kind == Kind::Tmslot && outside);
                if ready && matches!(state.plan.kind, Kind::Rockr | Kind::Tmslot) {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "literal_funnel_overdrive",
                        SourceKind::Skill,
                        None,
                        vec![
                            (Attr::Atk, FormulaItem::Multiplier, state.plan.atk),
                            (
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                if state.plan.kind == Kind::Tmslot {
                                    state.plan.attack_speed
                                } else {
                                    Fp::ZERO
                                },
                            ),
                        ],
                    ));
                    if let Some(buff) = self.add_buff(spec, *owner, Some(*owner)) {
                        self.world.op[*owner as usize]
                            .as_mut()
                            .unwrap()
                            .skill_buffs
                            .push(buff);
                    }
                    state.overdrive = true;
                    state.overdrive_since = Some(self.play_time);
                }
            }
            if self.play_time < state.next {
                continue;
            }
            state.next += Fp::ONE;
            let plan = state.plan.clone();
            let global_random = state.plan.kind == Kind::Whitw2
                && self.world.op[*owner as usize]
                    .as_ref()
                    .and_then(|op| op.skill)
                    .is_some_and(|skill| skill.active.is_some());
            for drone in &mut state.drones {
                let reselect = drone.target.is_none_or(|target| {
                    !self.world.alive[target as usize]
                        || (global_random
                            && (self.enemy_is_moving_by_self(target)
                                || self.world.abnormal[target as usize]
                                    & crate::buff::ABN_TARGET_FREE_SET
                                    != 0))
                });
                if reselect {
                    if global_random {
                        let candidates: Vec<_> = self.live_hostiles().iter()
                            .copied()
                            .filter(|&target| {
                                self.world.alive[target as usize]
                                    && self.world.abnormal[target as usize]
                                        & crate::buff::ABN_TARGET_FREE_SET
                                        == 0
                                    && !self.enemy_is_moving_by_self(target)
                            })
                            .collect();
                        drone.target = if candidates.is_empty() {
                            None
                        } else {
                            let index = (self.rng.next_f64() * candidates.len() as f64) as usize;
                            self.rng_rolls += 1;
                            Some(candidates[index])
                        };
                    } else {
                        drone.target = self.multi_target_enemies(*owner, false).into_iter().next();
                    }
                    drone.hits = 0;
                }
                let Some(target) = drone.target else {
                    continue;
                };
                let scale = (plan.init + plan.delta.mul(Fp::from_int(drone.hits as i64)))
                    .min(plan.max.mul(talent_cap))
                    .mul(if state.overdrive {
                        plan.overdrive_scale
                    } else {
                        Fp::ONE
                    });
                if self.misc_funnel_burst(*owner,target){drone.target=None;drone.hits=0;continue;}
                self.deal_damage(
                    *owner,
                    target,
                    self.world.stats[*owner as usize].atk.mul(scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                self.wave53_floating_hit(*owner,target);
                if talent_silence>Fp::ZERO{self.literal_cc_status(*owner,target,"silence",talent_silence);}
                drone.hits = (drone.hits + 1).min(plan.max_hits);
            }
        }
        self.area_funnel_runtime.states = states;
    }
    pub(crate) fn area_funnel_stop_attack(&self, owner: Uid) -> bool {
        self.area_funnel_runtime
            .states
            .get(&owner)
            .is_some_and(|state| state.plan.kind == Kind::Tmslot && state.overdrive)
    }
    pub(crate) fn finish_area_funnel(&mut self, owner: Uid, _why: &str) {
        let Some(state) = self.area_funnel_runtime.states.get(&owner) else {
            return;
        };
        if state.plan.kind == Kind::Whitw2 {
            let state = self.area_funnel_runtime.states.get_mut(&owner).unwrap();
            for drone in &mut state.drones {
                drone.target = None;
                drone.hits = 0;
            }
            return;
        }
        if state.plan.kind == Kind::Gdglow2 {
            return;
        }
        if state.plan.kind == Kind::Rockr && state.overdrive {
            let duration = state
                .overdrive_since
                .map_or(Fp::ZERO, |since| self.play_time - since);
            let spec = self.stun_spec(duration);
            self.add_buff(spec, owner, Some(owner));
        }
        self.area_funnel_runtime.states.remove(&owner);
    }
}

impl<S:Sink> Battle<S>{pub fn literal_area_funnel_count(&self,o:Uid)->usize{self.area_funnel_runtime.states.get(&o).map_or(0,|s|s.drones.len())}}
