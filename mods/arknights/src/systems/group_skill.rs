use crate::{
    battle::Battle,
    buff::{SourceKind, ABN_UNBALANCE_IMMUNE},
    component::CBuff,
    data::DamageType,
    event::Sink,
    fp::Fp,
    group_skill::{Plan, Pull},
    world::Uid,
};
use std::sync::Arc;

pub(crate) struct State {
    plan: Arc<Plan>,
    frame: u32,
    elapsed: Fp,
    next: Vec<usize>,
    started: Vec<bool>,
    ended: Vec<bool>,
    during: Vec<Vec<u32>>,
    targets: Vec<u32>,
    pulls: Vec<(Uid, Pull)>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn group_pull_is_unbalanced(&self,target:Uid)->bool {self.group_skill_casts.values().any(|s|s.pulls.iter().any(|(u,p)|*u==target&&p.duration>Fp::ZERO))}
    fn group_plan(&self, uid: Uid) -> Option<Arc<Plan>> {
        let s = self.skill_state(uid)?;
        self.ops[s.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .group_cast
            .clone()
    }
    fn group_targets(
        &mut self,
        uid: Uid,
        selector: &crate::selector_runtime::SelectorSpec,
    ) -> Result<Vec<Uid>, String> {
        let s = self.skill_state(uid).ok_or("group skill state absent")?;
        let range = self.ops[s.def as usize]
            .skill_range
            .clone()
            .ok_or("group skill range absent")?;
        self.set_range_grid(uid, &range);
        let result = self.find_selector_targets_rng(uid, uid, selector, &[]);
        self.rebuild_range(uid);
        result
    }
    pub(crate) fn group_skill_ready(&mut self, uid: Uid) -> bool {
        let Some(plan) = self.group_plan(uid) else {
            return true;
        };
        match self.group_targets(uid, &plan.selector) {
            Ok(t) => !t.is_empty(),
            Err(e) => {
                self.refuse(crate::backend::Mech::SkillCastOther, e);
                false
            }
        }
    }
    pub(crate) fn start_group_skill(&mut self, uid: Uid, spec: u32) -> bool {
        let Some(plan) = self.group_plan(uid) else {
            return false;
        };
        let u = uid as usize;
        self.world.op_cast[u] = None;
        self.world.op_state[u] = crate::systems::combat::OP_SKILL;
        self.world.op_skill_cast[u] = Some((5, self.frame, Fp::ZERO));
        self.env_skill_event(uid, true);
        let Some(mut s) = self.skill_state(uid) else {
            return false;
        };
        s.active = self.add_buff(spec, uid, Some(uid));
        self.set_skill_state(uid, s);
        self.skill_active_since.insert(uid, self.frame);
        for id in self.skill_buff_specs[s.def as usize].clone() {
            if let Some(b) = self.add_buff(id, uid, Some(uid)) {
                self.world.op[u].as_mut().unwrap().skill_buffs.push(b);
            }
        }
        let n = plan.leaves.len();
        self.group_skill_casts.insert(
            uid,
            State {
                plan,
                frame: self.frame,
                elapsed: Fp::ZERO,
                next: vec![0; n],
                started: vec![false; n],
                ended: vec![false; n],
                during: vec![Vec::new(); n],
                targets: Vec::new(),
                pulls: Vec::new(),
            },
        );
        true
    }
    fn group_add(&mut self, source: Uid, target: Uid, buff: &CBuff) -> Option<u32> {
        let spec = crate::systems::components::spec_of(buff, SourceKind::Skill, &mut self.programs);
        if let Some(g) = &spec.graph {
            self.graph_ev_mask |= g.ev_mask();
        }
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source))
    }
    fn group_remove(&mut self, buffs: impl IntoIterator<Item = u32>) {
        for id in buffs {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "group_skill_end");
            }
        }
    }
    pub(crate) fn clear_group_skill(&mut self, uid: Uid) {
        if let Some(s) = self.group_skill_casts.remove(&uid) {
            self.group_remove(s.targets);
            for held in s.during {
                self.group_remove(held);
            }
            for (target,_) in s.pulls {self.route_lifecycle_unbalance_finished(target,false);}
        }
        if self.world.op_skill_cast[uid as usize].is_some_and(|(stage, _, _)| stage == 5) {
            self.world.op_skill_cast[uid as usize] = None;
            self.world.op_state[uid as usize] = crate::systems::combat::OP_IDLE;
        }
    }
    pub(crate) fn step_group_skill(&mut self, uid: Uid) -> bool {
        let Some(mut state) = self.group_skill_casts.remove(&uid) else {
            return false;
        };
        self.op_cooldown_tick(uid);
        let active = self.skill_state(uid).and_then(|s| s.active);
        if active.is_none() || !self.world.alive[uid as usize] {
            self.group_skill_casts.insert(uid, state);
            self.clear_group_skill(uid);
            return true;
        }
        if self.frame <= state.frame {
            self.group_skill_casts.insert(uid, state);
            return true;
        }
        state.elapsed += self.dt;
        let plan = state.plan.clone();
        // [STUB AbilitySequenceGroup/AbilityParallelGroup] Normal skill SP,
        // marker Buffs and physical settlement remain shared with other skills.
        for (i, leaf) in plan.leaves.iter().enumerate() {
            if !state.started[i] && state.elapsed >= leaf.start {
                for b in &leaf.during {
                    if let Some(id) = self.group_add(uid, uid, b) {
                        state.during[i].push(id);
                    }
                }
                state.started[i] = true;
            }
            while state.next[i] < leaf.hits.len() && state.elapsed >= leaf.hits[state.next[i]] {
                let targets = match self.group_targets(uid, &leaf.selector) {
                    Ok(t) => t,
                    Err(e) => {
                        self.refuse(crate::backend::Mech::SkillCastOther, e);
                        break;
                    }
                };
                for target in targets {
                    for b in &leaf.buffs {
                        if let Some(id) = self.group_add(uid, target, b) {
                            state.targets.push(id);
                        }
                    }
                    if leaf.damage {
                        let (scale, fixed) = self
                            .cond_attack(uid, target, leaf.damage_type)
                            .unwrap_or((Fp::ONE, Fp::ZERO));
                        let mut proc_scale = Fp::ONE;
                        let mut pen = Fp::ZERO;
                        if let Some(proc) = &plan.proc {
                            self.rng_rolls += 1;
                            if self.rng.next_f64() < proc.probability.to_f64() {
                                proc_scale = proc.scale;
                                let mut spec = crate::buff::BuffSpec::simple(
                                    "group_tremble",
                                    SourceKind::Talent,
                                    Some(proc.duration),
                                    vec![],
                                );
                                spec.abnormal = crate::buff::ABN_DISARMED_COMBAT;
                                spec.native_abnormal_flags = Ok(1i64 << 31); // [STUB AbnormalFlag.DISARMED_COMBAT] 战栗。
                                let id = self.buffs.register(spec);
                                self.add_buff(id, target, Some(uid));
                            }
                            if self.world.abnormal[target as usize]
                                & crate::buff::ABN_DISARMED_COMBAT
                                != 0
                            {
                                pen = proc.penetration;
                            }
                        }
                        self.deal_damage(
                            uid,
                            target,
                            self.world.stats[uid as usize]
                                .atk
                                .mul(leaf.scale)
                                .mul(scale)
                                .mul(proc_scale),
                            leaf.damage_type,
                            pen,
                            fixed,
                        );
                    }
                    if let Some(pull) = &leaf.pull {
                        state.pulls.retain(|(t, _)| *t != target);
                        state.pulls.push((target, pull.clone()));
                        self.stats_displaced(uid, target);
                    }
                }
                state.next[i] += 1;
            }
            if !state.ended[i] && state.elapsed >= leaf.end {
                self.group_remove(std::mem::take(&mut state.during[i]));
                state.ended[i] = true;
            }
        }
        let center = self.world.pos[uid as usize];
        let ending_targets=state.pulls.iter().map(|(target,_)|*target).collect::<Vec<_>>();
        for (target, pull) in &mut state.pulls {
            pull.duration -= self.dt;
            let t = *target as usize;
            if !self.world.alive[t] || self.world.abnormal[t] & ABN_UNBALANCE_IMMUNE != 0 {
                continue;
            }
            let Some(_enemy) = self.world.enemy[t] else {
                continue;
            };
            let mass = self.effective_enemy_mass(t as u32);
            let speed = crate::group_skill::pull_speed(
                pull.force
                    + self.world.attrs[uid as usize].get(crate::attributes::Attr::BaseForceLevel),
                mass,
            );
            let (x, y) = self.world.pos[t];
            let (dx, dy) = ((center.0 - x).to_f64(), (center.1 - y).to_f64());
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < 1e-6 || speed <= Fp::ZERO {
                continue;
            }
            // [STUB HarpoonProjectile] Description says pull toward the owner
            // centre. Constant tier speed, clamped at centre; never overshoot.
            let step = speed.mul(self.dt).to_f64().min(distance);
            if step>0.0 {self.enemy_route_movement.unbalanced.insert(*target);}
            let pos = (
                x + Fp::from_data(dx / distance * step),
                y + Fp::from_data(dy / distance * step),
            );
            self.world.pos[t] = pos;
            self.spatial_unbalanced_step(*target,(x,y),pos);
            if let Some(st) = &mut self.world.steer[t] {
                st.pos = crate::steering::V2 {
                    x: pos.0.to_f64() as f32,
                    y: pos.1.to_f64() as f32,
                };
                st.velocity = crate::steering::V2::ZERO;
            }
        }
        state.pulls.retain(|(_, p)| p.duration > Fp::ZERO);
        let done = state.elapsed >= plan.duration;
        self.group_skill_casts.insert(uid, state);
        for target in ending_targets {self.route_lifecycle_unbalance_finished(target,false);}
        if done {
            if let Some(active) = active {
                self.remove_buff(active, "time_up");
            }
        }
        true
    }
}
