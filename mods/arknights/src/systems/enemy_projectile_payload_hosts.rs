//! [STUB Projectile/ActionController] Shared real projectile flight and contacts.
use super::projectile::{Payload, Projectile};
use crate::{
    battle::Battle,
    enemy_projectile_payload_hosts::{Motion, Plan, Shape},
    event::Sink,
    fp::Fp,
    nodes::{Op, ProjSpec},
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Debug)]
pub enum Content {
    Ability(Arc<crate::enemy_casting_buff::Plan>),
    Nodes(Vec<Op>),
    BuffNodes{actions:Vec<Op>,buff:u32,blackboard:Option<Box<[Option<f32>]>>},
}
#[derive(Clone, Debug)]
pub struct Flight {
    pub plan: Arc<Plan>,
    pub content: Content,
    pub born: Fp,
    pub last: Fp,
    pub next: Fp,
    pub goal: (Fp, Fp),
    pub dir: (Fp, Fp),
    pub reached: bool,
    pub hits: u32,
    pub hit: BTreeMap<Uid, Fp>,
    pub held: Vec<crate::buff::BuffUid>,
    pub angle: f64,
    pub cached_atk: Fp,
}
impl<S: Sink> Battle<S> {
    /// [STUB //] Shelters are removed from the
    /// candidate list and hide unexposed targets further along the same line.
    /// The readable native chain records shelter positions before filtering.
    pub(crate) fn payload_shelter_target(
        &self,
        owner: Uid,
        target: Uid,
        shelter: &str,
        exposed: &str,
        line: bool,
        offsets: [Fp; 4],
    ) -> bool {
        let origin = self.world.pos[owner as usize];
        let goal = self.world.pos[target as usize];
        let a = World::cell_of(origin);
        let b = World::cell_of(goal);
        let dx = origin.0 - goal.0;
        let dy = origin.1 - goal.1;
        if line && !(dx >= offsets[0] && dx <= offsets[1] || dy >= offsets[2] && dy <= offsets[3]) {
            return false;
        }
        if self.buffs.contains_enabled(target, shelter, None) {
            return false;
        }
        if self.buffs.contains_enabled(target, exposed, None) {
            return true;
        }
        !self.world.registered_units.iter().copied().any(|s| {
            if !self.world.alive[s as usize]
                || self.world.side[s as usize] != self.world.side[target as usize]
                || !self.buffs.contains_enabled(s, shelter, None)
            {
                return false;
            }
            let pos = self.world.pos[s as usize];
            let c = World::cell_of(pos);
            if c == a {
                return b != a;
            }
            a.row == b.row
                && c.row == a.row
                && (pos.0 - origin.0).mul(goal.0 - origin.0) > Fp::ZERO
                && (pos.0 - origin.0).abs() <= (goal.0 - origin.0).abs()
                || a.col == b.col
                    && c.col == a.col
                    && (pos.1 - origin.1).mul(goal.1 - origin.1) > Fp::ZERO
                    && (pos.1 - origin.1).abs() <= (goal.1 - origin.1).abs()
        })
    }
    pub(crate) fn payload_launch(
        &mut self,
        owner: Uid,
        target: Uid,
        plan: Arc<Plan>,
        content: Content,
    ) {
        let start = self.world.pos[owner as usize];
        let target_pos = self.world.pos[target as usize];
        let d = crate::route::distance(start, target_pos);
        let base = if d > Fp::ZERO {
            (
                (target_pos.0 - start.0).div(d),
                (target_pos.1 - start.1).div(d),
            )
        } else {
            (
                Fp::from_int(if self.world.facing[owner as usize] < 0 {
                    -1
                } else {
                    1
                }),
                Fp::ZERO,
            )
        };
        for i in 0..plan.count {
            let angle = std::f64::consts::TAU * i as f64 / plan.count as f64;
            let dir = if plan.arc {
                (Fp::from_data(angle.cos()), Fp::from_data(angle.sin()))
            } else {
                match crate::enemy_skill_binding_equipment_hosts::projectile_direction(&plan.key) {
                    Ok(Some(direction))=>direction,Ok(None)=>base,
                    Err(why)=>{self.refuse(crate::backend::Mech::Component,why.into());return;}
                }
            };
            let edge = |dir: (Fp, Fp)| {
                let axis = |at: Fp, v: Fp, size: i32| {
                    if v > Fp::ZERO {
                        Some((Fp::from_int(i64::from(size)) - at).div(v))
                    } else if v < Fp::ZERO {
                        Some((-at).div(v))
                    } else {
                        None
                    }
                };
                let distance = [
                    axis(start.0, dir.0, self.level.width),
                    axis(start.1, dir.1, self.level.height),
                ]
                .into_iter()
                .flatten()
                .filter(|&d| d >= Fp::ZERO)
                .min()
                .expect("nonzero ray direction");
                (start.0 + dir.0.mul(distance), start.1 + dir.1.mul(distance))
            };
            let goal = match plan.motion {
                Motion::Stationary => target_pos,
                Motion::Attach { .. } => target_pos,
                Motion::Orbit { radius, .. } => (
                    start.0 + radius.mul(Fp::from_data(angle.cos())),
                    start.1 + radius.mul(Fp::from_data(angle.sin())),
                ),
                Motion::Ray => edge(dir),
                Motion::Travel | Motion::Landing => target_pos,
            };
            let pos = if matches!(plan.motion, Motion::Attach { .. } | Motion::Stationary) {
                goal
            } else {
                start
            };
            let spec = Arc::new(ProjSpec {
                key: plan.key.clone(),
                speed: plan.speed,
                area: None,
                actions: vec![],
                reached_actions: vec![],
                hits: None,
            });
            let now = self.play_time;
            self.spawn_projectile(
                spec,
                Some(owner),
                target,
                pos,
                Payload::EnemyPayload(Flight {
                    plan: plan.clone(),
                    content: content.clone(),
                    born: now,
                    last: now,
                    next: now + plan.delay + plan.first,
                    goal,
                    dir,
                    reached: false,
                    hits: 0,
                    hit: BTreeMap::new(),
                    held: vec![],
                    angle,
                    cached_atk: self.world.stats[owner as usize].atk,
                }),
            );
        }
    }
    /// [STUB StopInMagicCircuitBehavior] Reorganised beams block the shot.
    /// Assume the visible beam is the centreline joining its authored route cells.
    fn payload_crosses_circuit(&self, from: (Fp, Fp), to: (Fp, Fp)) -> bool {
        let a = (from.0.to_f64(), from.1.to_f64());
        let b = (to.0.to_f64(), to.1.to_f64());
        self.enemy_passive_events.routes.iter().any(|route| {
            route.windows(2).any(|cells| {
                let c = crate::route::centre(cells[0]);
                let d = crate::route::centre(cells[1]);
                let c = (c.0.to_f64(), c.1.to_f64());
                let d = (d.0.to_f64(), d.1.to_f64());
                let cross = |x: (f64, f64), y: (f64, f64)| x.0 * y.1 - x.1 * y.0;
                let r = (b.0 - a.0, b.1 - a.1);
                let s = (d.0 - c.0, d.1 - c.1);
                let q = (c.0 - a.0, c.1 - a.1);
                let den = cross(r, s);
                if den.abs() < 1e-9 {
                    return cross(q, r).abs() < 1e-9
                        && a.0.min(b.0) <= c.0.max(d.0)
                        && a.0.max(b.0) >= c.0.min(d.0)
                        && a.1.min(b.1) <= c.1.max(d.1)
                        && a.1.max(b.1) >= c.1.min(d.1);
                }
                let t = cross(q, s) / den;
                let u = cross(q, r) / den;
                (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
            })
        })
    }
    fn payload_shape(&self, shape: &Shape, origin: (Fp, Fp), target: Uid) -> bool {
        let p = self.world.pos[target as usize];
        match shape {
            Shape::Trace => false,
            Shape::Circle(radius) => crate::route::distance(origin, p) <= *radius,
            Shape::Box(x, y) => (origin.0 - p.0).abs() <= *x && (origin.1 - p.1).abs() <= *y,
            Shape::CrossBox(x, y) => {
                let dx = (origin.0 - p.0).abs();
                let dy = (origin.1 - p.1).abs();
                dx <= *x && dy <= *y || dx <= *y && dy <= *x
            }
            Shape::Grid(grid) => {
                let a = World::cell_of(origin);
                let b = World::cell_of(p);
                grid.contains(&(b.row - a.row, b.col - a.col))
            }
        }
    }
    fn payload_hit(&mut self, p: &Projectile, f: &mut Flight, target: Uid) {
        let Some(owner) = p.source else {
            return;
        };
        if f.plan.stop_only {self.projectile_extra_stop_hit(p,target);}
        let content=f.plan.hit_actions.as_ref().map(|a|Content::Nodes(a.clone())).unwrap_or_else(||f.content.clone());
        match &content {
            Content::Nodes(actions) | Content::BuffNodes{actions,..} => {
                let first = self.buffs.insts.len();
                let mut cx = p.action_context(Some(target), true);
                let previous=if let Content::BuffNodes{buff,blackboard,..}=&content {
                    cx.buff=Some(*buff);
                    Some((*buff,match blackboard {Some(values)=>self.rt_bb.insert(*buff,values.clone()),None=>self.rt_bb.remove(buff)}))
                }else{None};
                self.run_list(&cx, actions);
                if let Some((buff,values))=previous {match values{Some(values)=>{self.rt_bb.insert(buff,values);},None=>{self.rt_bb.remove(&buff);}}}
                // Only BuffUIDs made by this payload belong to its controller.
                // Leaving/stopping one projectile cannot remove a sibling's Buff.
                for id in first..self.buffs.insts.len() {
                    let inst = self.buffs.insts[id];
                    if inst.owner == target && inst.source == Some(owner) && !inst.finished {
                        f.held.push(id as u32);
                    }
                }
            }
            Content::Ability(a) => {
                if f.plan.buffs {
                    for id in self.casting_specs(owner, &a.path, 0, &a.active) {
                        if let Some(id) = self.add_buff(id, target, Some(owner)) {
                            f.held.push(id);
                        }
                    }
                }
                if f.plan.attachments {
                    self.comp_on_attack_hit_attachments(owner, target);
                }
                if let Some((dtype, scale)) = a.damage.filter(|_|!f.plan.no_damage) {
                    let atk = if a.cached_atk {
                        f.cached_atk
                    } else {
                        self.world.stats[owner as usize].atk
                    };
                    let ok = self.node_damage(super::damage::NodePacket {
                        src: Some(owner),
                        at: target,
                        dst: target,
                        atk: atk.mul(scale).mul(f.plan.chain.map_or(Fp::ONE,|(_,ratio)|(0..f.hits).fold(Fp::ONE,|v,_|v.mul(ratio)))),
                        dtype,
                        attack_type: a.special.as_ref().map(|d| d.attack_type),
                        calc: true,
                        skip: false,
                        unhurtable: true,
                        ignore_for_sp: false,
                    });
                    if ok {
                        if let Some((kind, ratio, _)) = a.element {
                            self.element_add(owner, target, kind, atk.mul(ratio), ratio);
                        }
                    }
                }
            }
        }
        f.hits += 1;
        f.hit.insert(target, self.play_time);
    }
    /// [STUB Projectile.Stop] Stop through the same controller cleanup as
    /// expiry, including exact BuffUIDs. Managed removal cannot leave fire marks.
    pub(crate) fn payload_stop_ids(&mut self, ids:&std::collections::BTreeSet<u32>) {
        let mut i=0;
        while i<self.projectiles.len(){
            if !ids.contains(&self.projectiles[i].id){i+=1;continue;}
            let p=self.projectiles.remove(i);
            if let Payload::EnemyPayload(mut f)=p.payload.clone(){self.payload_finish(&p,&mut f);}
        }
    }
    /// [STUB AttachToTarget] Restart a unit-managed attached aura when its
    /// owning channel selects a replacement target, retaining real entity IDs.
    pub(crate) fn payload_retarget_managed(&mut self,owner:Uid,target:Option<Uid>){
        let ids=self.projectiles.iter().filter(|p|p.source==Some(owner)&&matches!(&p.payload,Payload::EnemyPayload(f) if f.plan.managed&&f.plan.aura&&matches!(f.plan.motion,Motion::Attach{..}))).map(|p|p.id).collect::<std::collections::BTreeSet<_>>();
        let shots=self.projectiles.iter().filter(|p|ids.contains(&p.id)).cloned().collect::<Vec<_>>();
        self.payload_stop_ids(&ids);
        if let Some(target)=target {for p in shots {if let Payload::EnemyPayload(f)=p.payload {self.payload_launch(owner,target,f.plan,f.content);}}}
    }
    fn payload_finish(&mut self, p: &Projectile, f: &mut Flight) {
        if f.plan.detach {
            for id in f.held.drain(..) {
                self.remove_buff(id, "projectile_stopped");
            }
        }
        self.projectile_extra_finish(p,false);
        self.enemy_projectile_reach_event(p, f.hits);
        self.ability_group_projectile_finished(p.id);
    }
    pub(super) fn projectile_payload_step(&mut self, index: usize) -> Option<bool> {
        let Payload::EnemyPayload(f) = &self.projectiles[index].payload else {
            return None;
        };
        let mut f = f.clone();
        let mut p = self.projectiles[index].clone();
        let now = self.play_time;
        let owner = p.source.expect("payload owner");
        let link_stopped = f.plan.linked && match &f.content {
            Content::Ability(a)=> !self.enemy_casting_held.casts.iter().any(|((u,_),c)|*u==owner && c.plan.path==a.path)
                || self.world.abnormal[owner as usize]&crate::buff::ABN_SILENCED!=0,
            _=>false,
        };
        if link_stopped || (f.plan.stop_source
            && (!self.world.alive[owner as usize] || self.world.disappeared[owner as usize]))
            || (f.plan.stop_target
                && (!self.world.alive[p.trace as usize]
                    || self.world.disappeared[p.trace as usize]))
        {
            self.projectiles.remove(index);
            self.payload_finish(&p, &mut f);
            return Some(true);
        }
        // Tests and normal ticks both supply dt; launch time itself never advances flight.
        let elapsed = (now - f.last).max(self.dt);
        f.last = now;
        if now < f.born + f.plan.delay {
            self.projectiles[index].payload = Payload::EnemyPayload(f);
            return Some(false);
        }
        let expired = (if f.reached {f.plan.landed_life.or(f.plan.life)}else{f.plan.life}).is_some_and(|life| now >= f.born + life);
        let mut reached = false;
        let old = p.pos;
        match f.plan.motion {
            Motion::Stationary => {
                reached = true;
            }
            Motion::Attach { follow } => {
                if follow {
                    p.pos = self.world.pos[p.trace as usize];
                }
                reached = !f.plan.reach_on_expiry || expired;
            }
            Motion::Orbit { radius, speed } => {
                f.angle += speed.to_radians() * elapsed.to_f64();
                let root = self.world.pos[owner as usize];
                p.pos = (
                    root.0 + radius.mul(Fp::from_data(f.angle.cos())),
                    root.1 + radius.mul(Fp::from_data(f.angle.sin())),
                );
            }
            Motion::Travel | Motion::Ray | Motion::Landing => {
                let goal = if matches!(f.plan.motion,Motion::Landing) && f.reached {p.pos} else if matches!(f.plan.motion, Motion::Travel | Motion::Landing) {
                    self.world.pos[p.trace as usize]
                } else {
                    f.goal
                };
                let distance = crate::route::distance(p.pos, goal);
                let step = f.plan.speed.mul(elapsed);
                reached = distance <= step;
                if reached {
                    p.pos = goal;
                } else if distance > Fp::ZERO {
                    let r = step.div(distance);
                    p.pos = (
                        p.pos.0 + (goal.0 - p.pos.0).mul(r),
                        p.pos.1 + (goal.1 - p.pos.1).mul(r),
                    );
                }
            }
        }
        if f.plan.stop_circuit && self.payload_crosses_circuit(old, p.pos) {
            self.projectiles.remove(index);
            self.projectile_extra_finish(&p,true);
            self.payload_finish(&p, &mut f);
            return Some(true);
        }
        if f.plan.detach_leave {
            let mut leaving = std::collections::BTreeSet::new();
            for &id in &f.held {
                let target = self.buffs.insts[id as usize].owner;
                if !self.world.alive[target as usize]
                    || self.world.disappeared[target as usize]
                    || f.plan
                        .filter
                        .is_some_and(|filter| !self.passes(owner, target, filter))
                    || !self.payload_shape(&f.plan.shape, p.pos, target)
                {
                    leaving.insert(target);
                }
            }
            let remove = f
                .held
                .iter()
                .copied()
                .filter(|&id| leaving.contains(&self.buffs.insts[id as usize].owner))
                .collect::<Vec<_>>();
            f.held.retain(|id| !remove.contains(id));
            for id in remove {
                self.remove_buff(id, "projectile_target_left");
            }
            for target in leaving {
                f.hit.remove(&target);
            }
        }
        let due = f.plan.interval.is_none_or(|_| now >= f.next);
        let aura_ready=!f.plan.aura_after_reach || reached || f.reached;
        let hit_now = !(f.plan.linked && expired || f.plan.aura && expired) && aura_ready && if f.plan.stop_only {
            expired
        } else if f.plan.contact {
            due && (!matches!(f.plan.motion,Motion::Landing) || reached)
        } else {
            reached && due
                && (f.plan.linked || !matches!(self.projectiles[index].payload,Payload::EnemyPayload(ref old) if old.reached))
        };
        let mut stopped = false;
        if hit_now {
            let mut targets = if f.plan.chain.is_some() {
                if self.world.alive[p.trace as usize] && !self.world.disappeared[p.trace as usize]
                    && (!f.plan.chain_exclude_owner || p.trace!=owner)
                    && f.plan.filter.is_none_or(|filter|self.passes(owner,p.trace,filter)){vec![p.trace]}else{vec![]}
            }else if matches!(f.plan.shape, Shape::Trace) {
                if f.plan.trace_reach {
                    vec![p.trace]
                } else {
                    vec![]
                }
            } else {
                self.world
                    .registered_units
                    .iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && f.plan
                                .filter
                                .is_none_or(|filter| self.passes(owner, t, filter))
                            && self.passes_masks(t,(f.plan.profession_mask,0))
                    })
                    .filter(|&t| {
                        if f.plan.contact && matches!(f.plan.motion, Motion::Travel | Motion::Ray) {
                            if let Shape::Circle(radius) = f.plan.shape {
                                let distance = crate::route::distance(old, p.pos);
                                if distance > Fp::ZERO {
                                    let dir = (
                                        (p.pos.0 - old.0).div(distance),
                                        (p.pos.1 - old.1).div(distance),
                                    );
                                    return super::projectile::segment_hit(
                                        old,
                                        dir,
                                        distance,
                                        self.world.pos[t as usize],
                                        radius,
                                    )
                                    .is_some();
                                }
                            }
                        }
                        self.payload_shape(&f.plan.shape, p.pos, t)
                    })
                    .collect::<Vec<_>>()
            };
            // [STUB ChainedSelector] Nearest legal unvisited unit from the
            // previous hop. The text leaves equal-distance ties unspecified.
            if let Some((limit,_))=f.plan.chain {
                while !targets.is_empty() && targets.len()<limit {
                    let at=self.world.pos[*targets.last().unwrap() as usize];
                    let next=self.world.registered_units.iter().copied().filter(|&t|
                        (!f.plan.chain_exclude_owner || t!=owner) && !targets.contains(&t) && self.world.alive[t as usize] && !self.world.disappeared[t as usize]
                        && f.plan.filter.is_none_or(|filter|self.passes(owner,t,filter))
                        && self.payload_shape(&f.plan.shape,at,t))
                        .min_by_key(|&t|(crate::route::distance(at,self.world.pos[t as usize]),t));
                    if let Some(next)=next {targets.push(next);}else{break;}
                }
            } else {
            targets.sort_by_key(|&t| (crate::route::distance(old, self.world.pos[t as usize]), t));
            if f.plan.select_post == 15 {
                targets.sort_by_key(|&t| (std::cmp::Reverse(self.world.hp[t as usize]), t));
            }
            targets.truncate(f.plan.select_max);
            }
            for target in targets {
                if !self.world.alive[target as usize] {
                    continue;
                }
                if f.hit.get(&target).is_some_and(|at| {
                    !f.plan.repeat || f.plan.keep < Fp::ZERO || now - *at < f.plan.keep
                }) {
                    continue;
                }
                if f.plan.detonate {
                    if let Some((shape, filter)) = &f.plan.splash {
                        let centre = self.world.pos[target as usize];
                        let victims = self
                            .world
                            .registered_units
                            .iter()
                            .copied()
                            .filter(|&u| {
                                self.world.alive[u as usize]
                                    && self.passes(owner, u, *filter)
                                    && self.payload_shape(shape, centre, u)
                            })
                            .collect::<Vec<_>>();
                        for victim in victims {
                            self.payload_hit(&p, &mut f, victim);
                        }
                    }
                    stopped = true;
                    break;
                }
                self.payload_hit(&p, &mut f, target);
                if f.plan.max_hits.is_some_and(|n| f.hits >= n) && f.plan.stop_hit {
                    stopped = true;
                    break;
                }
                // Passerby contact is one physical collision, then optional splash.
                if matches!(f.plan.motion, Motion::Travel | Motion::Ray)
                    && f.plan.contact
                    && f.plan.stop_hit
                {
                    stopped = true;
                    break;
                }
            }
            if let Some(period) = f.plan.interval {
                f.next = now + period;
            }
        }
        // [STUB HitBehaviour] A swept interception precedes arrival even
        // when one logical step spans both positions (PingPong must not
        // restore its original trace target's SP after being intercepted).
        if reached && !f.reached && !stopped {
            self.projectile_extra_reached(&p);
            let cx = p.action_context(None, true);
            self.run_list(&cx, &f.plan.actions);
            for child in &f.plan.reach_children {
                let first=self.projectiles.len();
                self.payload_launch(owner,p.trace,child.clone(),f.content.clone());
                for shot in &mut self.projectiles[first..] {
                    shot.pos=p.pos;
                    if let Payload::EnemyPayload(state)=&mut shot.payload {state.goal=p.pos;}
                }
            }
            if f.plan.landed_life.is_some(){f.born=now;}
            f.reached = true;
        }
        let persistent = f.plan.interval.is_some() || f.plan.aura || f.plan.detach || f.plan.stop_only;
        if expired
            || stopped
            || (reached && !persistent && !matches!(f.plan.motion, Motion::Orbit { .. }))
        {
            self.projectiles.remove(index);
            self.payload_finish(&p, &mut f);
            Some(true)
        } else {
            p.payload = Payload::EnemyPayload(f);
            self.projectiles[index] = p;
            Some(false)
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_projectile_payload_hosts_runtime.rs"]
mod tests;

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_projectile_hit_heal_hosts_runtime.rs"]
mod hit_heal_tests;

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_persistent_projectile_hosts_runtime.rs"]
mod persistent_tests;
