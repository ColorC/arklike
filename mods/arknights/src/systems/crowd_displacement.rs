//! [STUB ForceMove/HarpoonProjectile/ForceMoveByDistance]
//! Description-driven force, damage, status and carrier lifetimes.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind, ABN_UNBALANCE_IMMUNE},
    crowd_displacement::{Plan, Trigger},
    data::DamageType,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default)]
pub struct Runtime {
    states: BTreeMap<Uid, State>,
    moves: Vec<Shift>,
    trails: Vec<Trail>,
    waves: Vec<Wave>,
    snow_cells: BTreeMap<(i32, i32), SnowCell>,
}
struct SnowCell {
    source: Uid,
    activate: Fp,
    layers: usize,
    talent: crate::crowd_displacement::SnowTalent,
    first: Option<Uid>,
    held: BTreeMap<Uid, u32>,
    skill_extra: bool,
    frozen: bool,
    damage: Fp,
    cold: Fp,
    next_damage: Fp,
    entered: BTreeSet<Uid>,
}
struct State {
    plan: Arc<Plan>,
    start: Fp,
    next: Fp,
    target: Option<Uid>,
    centre: (Fp, Fp),
    held: Vec<u32>,
    aura: BTreeMap<Uid, u32>,
    active: Option<u32>,
}
struct Shift {
    motion_lock: Option<u32>,
    stop_source: bool,
    source: Uid,
    target: Uid,
    force: Fp,
    centre: Option<(Fp, Fp)>,
    direction: (Fp, Fp),
    end: Fp,
    wall_stun: Fp,
    brush_stun: Fp,
    brushed: BTreeSet<Uid>,
}
struct Trail {
    source: Uid,
    target: Uid,
    last: (Fp, Fp),
    end: Fp,
    per_tile: Fp,
}
struct Wave {
    source: Uid,
    plan: Arc<Plan>,
    start: Fp,
    pos: (Fp, Fp),
    direction: (Fp, Fp),
    travel: Fp,
    next: Fp,
    hit: BTreeSet<Uid>,
}

impl<S: Sink> Battle<S> {
    pub(super) fn literal_is_unbalanced(&self,t:Uid)->bool {self.displacement_runtime.moves.iter().any(|m|m.target==t&&m.end>self.play_time)}
    pub(crate) fn cancel_literal_shift(&mut self,target:Uid){
        let existed=self.displacement_runtime.moves.iter().any(|m|m.target==target);
        let locks:Vec<_>=self.displacement_runtime.moves.iter().filter(|m|m.target==target).filter_map(|m|m.motion_lock).collect();
        let ended:Vec<_>=self.displacement_runtime.moves.iter().filter(|m|m.target==target&&m.centre.is_some()).map(|m|(m.source,m.target)).collect();
        self.displacement_runtime.moves.retain(|m|m.target!=target);
        for lock in locks{self.remove_buff(lock,"spatial_drag_cancelled");}
        if existed{self.route_lifecycle_unbalance_finished(target,false);}
        for (source,target) in ended{self.equipment_trait_pull_end(source,target);}
    }
    fn displacement_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let s = self.skill_state(owner)?;
        self.ops[s.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .displacement
            .clone()
    }
    pub(crate) fn displacement_talent_probability(&self, owner: Uid) -> Option<Fp> {
        self.displacement_runtime
            .states
            .get(&owner)?
            .plan
            .talent_probability
    }
    fn displacement_direction(&self, owner: Uid) -> (Fp, Fp) {
        match self.world.op[owner as usize].as_ref().map(|o| o.range_dir) {
            Some(crate::snapshot::Direction::Left) => (-Fp::ONE, Fp::ZERO),
            Some(crate::snapshot::Direction::Up) => (Fp::ZERO, Fp::ONE),
            Some(crate::snapshot::Direction::Down) => (Fp::ZERO, -Fp::ONE),
            _ => (Fp::ONE, Fp::ZERO),
        }
    }
    fn displacement_in_range(&self, owner: Uid, target: Uid) -> bool {
        if !self.world.alive[target as usize]
            || self.world.side[owner as usize] == self.world.side[target as usize]
            || self.world.abnormal[target as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
        {
            return false;
        }
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let cell = World::cell_of(self.world.pos[target as usize]);
        if let Some(range) = self.ops[op.template as usize].skill_range.as_ref() {
            range.iter().any(|&(r, c)| {
                let (r, c) = crate::systems::deploy::rotate(r, c, op.range_dir);
                cell.row == op.tile.row + r && cell.col == op.tile.col + c
            })
        } else if cell.row >= 0
            && cell.col >= 0
            && cell.row < self.level.height
            && cell.col < self.level.width
        {
            let bit = (cell.row * self.level.width + cell.col) as usize;
            op.range_bits
                .get(bit / 64)
                .is_some_and(|bits| bits & (1u64 << (bit % 64)) != 0)
        } else {
            false
        }
    }
    fn displacement_targets(&self, owner: Uid, p: &Plan) -> Vec<Uid> {
        let mut targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| self.displacement_in_range(owner, t))
            .collect();
        // Assumption where the description omits a ranking: ordinary exit
        // priority; an explicit nearest/farthest statement replaces that rank.
        targets.sort_by_key(|&t| (self.remaining_distance(t), t));
        if p.farthest {
            let point = targets
                .first()
                .map_or(self.world.pos[owner as usize], |&t| {
                    self.world.pos[t as usize]
                });
            targets.sort_by_key(|&t| {
                (
                    std::cmp::Reverse(crate::route::distance(point, self.world.pos[t as usize])),
                    t,
                )
            });
        }
        targets.truncate(p.targets);
        targets
    }
    fn displacement_around(&self, centre: (Fp, Fp), radius: Fp) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && crate::route::distance(centre, self.world.pos[t as usize]) <= radius
            })
            .collect()
    }
    fn displacement_modifier(
        &mut self,
        owner: Uid,
        target: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        let spec = BuffSpec::simple(key, SourceKind::Skill, life, mods);
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(owner))
    }
    /// Shared literal push/pull host, also used by other skill carriers.
    /// Assumption: prose without a force duration uses a 0.5-second impulse;
    /// speed tiers and enemy weight are the existing shared force table.
    pub(crate) fn literal_cc_shift(&mut self, source: Uid, target: Uid, force: Fp, pull: bool) {
        let force=force+self.small_a_pull_bonus(source,target,pull)+self.equipment_wave47_pull_bonus(source,target,pull);
        if self.world.abnormal[target as usize]&ABN_UNBALANCE_IMMUNE==0 && crate::group_skill::pull_speed(force,self.effective_enemy_mass(target))>Fp::ZERO {self.enemy_route_movement.unbalanced.insert(target);self.lifecycle_signal(target,super::relic_buff_lifecycle::Signal::Unbalance);}
        let centre = self.world.pos[source as usize];
        let pos = self.world.pos[target as usize];
        let dx = (pos.0 - centre.0).to_f64();
        let dy = (pos.1 - centre.1).to_f64();
        let d = (dx * dx + dy * dy).sqrt();
        let direction = if d > 1e-6 {
            (Fp::from_data(dx / d), Fp::from_data(dy / d))
        } else {
            self.displacement_direction(source)
        };
        self.stats_displaced(source, target);
        self.displacement_runtime.moves.push(Shift {
            motion_lock: None,
            stop_source: false,
            source,
            target,
            force,
            centre: pull.then_some(centre),
            direction,
            end: self.play_time + Fp::from_data(0.5),
            wall_stun: Fp::ZERO,
            brush_stun: Fp::ZERO,
            brushed: BTreeSet::new(),
        });
    }
    /// [STUB DragTowardSource] "拖拽至面前": force/mass chooses speed,
    /// dist is the authored separation from the caster. Assumption: the
    /// unspecified front position lies on the actual caster-to-target line.
    pub(crate) fn literal_cc_drag_to_front(&mut self,source:Uid,target:Uid,force:Fp,separation:Fp)->bool{
        if self.world.abnormal[target as usize]&ABN_UNBALANCE_IMMUNE!=0{return false;}
        let start=self.world.pos[target as usize];let source_pos=self.world.pos[source as usize];
        let distance=crate::route::distance(start,source_pos);
        if distance<=separation{return false;}
        let speed=crate::group_skill::pull_speed(force+self.world.attrs[source as usize].get(Attr::BaseForceLevel),self.effective_enemy_mass(target));
        if speed<=Fp::ZERO{return false;}
        let ratio=separation.div(distance);
        let centre=(source_pos.0+(start.0-source_pos.0).mul(ratio),source_pos.1+(start.1-source_pos.1).mul(ratio));
        self.cancel_literal_shift(target);
        self.literal_cc_shift_to(source,target,force,centre);
        let mut spec=BuffSpec::simple("spatial_drag_motion_lock",SourceKind::EnemyTalent,None,vec![]);
        spec.abnormal=crate::buff::ABN_UNMOVABLE|crate::buff::ABN_DISARMED;spec.native_abnormal_flags=Ok((1i64<<13)|(1i64<<11)); // [STUB MotionLock] 拖拽期间束缚并停止攻击。
        let spec=self.buffs.register(spec);let lock=self.add_buff(spec,target,Some(source));
        let shift=self.displacement_runtime.moves.last_mut().unwrap();
        shift.motion_lock=lock;shift.stop_source=true;shift.end=self.play_time+(distance-separation).div(speed)+self.dt;
        true
    }
    /// [STUB CoopApplyForceByTarget] Same force/weight impulse, with the actual input-target direction.
    pub(crate) fn literal_cc_shift_direction(&mut self,source:Uid,target:Uid,force:Fp,direction:(Fp,Fp)){
        self.literal_cc_shift(source,target,force,false);
        self.displacement_runtime.moves.last_mut().unwrap().direction=direction;
    }
    /// Literal "toward the attack direction" uses facing instead of a radial vector.
    pub(crate) fn literal_cc_shift_forward(&mut self, source: Uid, target: Uid, force: Fp) {
        self.literal_cc_shift(source,target,force,false);
        let direction=self.displacement_direction(source);
        self.displacement_runtime.moves.last_mut().unwrap().direction=direction;
    }
    pub(crate) fn literal_cc_shift_to(
        &mut self,
        source: Uid,
        target: Uid,
        force: Fp,
        centre: (Fp, Fp),
    ) {
        self.literal_cc_shift(source, target, force, true);
        self.displacement_runtime.moves.last_mut().unwrap().centre = Some(centre);
    }
    fn displacement_shift(&mut self, source: Uid, target: Uid, p: &Plan, centre: Option<(Fp, Fp)>) {
        self.literal_cc_shift(source, target, p.force, p.pull);
        let direction = self.displacement_direction(source);
        let s = self.displacement_runtime.moves.last_mut().unwrap();
        s.centre = if p.pull {
            Some(centre.unwrap_or(self.world.pos[source as usize]))
        } else {
            None
        };
        if !p.radial {
            s.direction = direction;
        }
        s.wall_stun = p.wall_stun;
        s.brush_stun = p.brush_stun;
        s.end = self.play_time + p.shift_duration;
    }
    fn displacement_hit(
        &mut self,
        source: Uid,
        target: Uid,
        p: &Plan,
        scale: Fp,
        centre: Option<(Fp, Fp)>,
    ) {
        if !self.world.alive[target as usize] {
            return;
        }
        // cond_attack returns None when the caster has no conditional parts;
        // it is an optional modifier, not a failed damage/condition query.
        let (bonus, penetration) = self
            .cond_attack(source, target, p.dtype)
            .unwrap_or((Fp::ONE, Fp::ZERO));
        for _ in 0..p.times {
            if scale > Fp::ZERO {
                self.deal_damage(
                    source,
                    target,
                    self.world.stats[source as usize].atk.mul(scale).mul(bonus),
                    p.dtype,
                    Fp::ZERO,
                    penetration,
                );
            }
            if p.magic_scale > Fp::ZERO {
                self.deal_damage(
                    source,
                    target,
                    self.world.stats[source as usize].atk.mul(p.magic_scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if !self.world.alive[target as usize] {
            return;
        }
        if p.stun > Fp::ZERO {
            self.literal_cc_status(source, target, "stun", p.stun);
        }
        if p.sluggish > Fp::ZERO {
            self.literal_cc_status(source, target, "sluggish", p.sluggish);
        }
        if p.cold > Fp::ZERO {
            self.literal_cc_status(source, target, "cold", p.cold);
        }
        if p.move_slow != Fp::ZERO && p.trigger != Trigger::Vortex {
            self.displacement_modifier(
                source,
                target,
                "displacement_move_slow",
                Some(p.debuff_time),
                vec![(Attr::MoveSpeed, FormulaItem::Multiplier, p.move_slow)],
            );
        }
        if let Some(talent) = p.attack_talent.as_ref() {
            self.displacement_modifier(
                source,
                target,
                "literal_first_attack_talent_atk",
                Some(talent.duration),
                vec![(Attr::Atk, FormulaItem::Multiplier, talent.target_atk)],
            );
        }
        self.displacement_shift(source, target, p, centre);
        if p.distance_damage > Fp::ZERO {
            self.displacement_runtime
                .trails
                .retain(|s| s.target != target || s.source != source);
            self.displacement_runtime.trails.push(Trail {
                source,
                target,
                last: self.world.pos[target as usize],
                end: self.play_time + p.distance_life,
                per_tile: p.distance_damage,
            });
        }
    }
    fn displacement_packet(&mut self, owner: Uid, p: &Plan) {
        let mut targets = self.displacement_targets(owner, p);
        if p.dash {
            targets.sort_by_key(|&t| {
                (
                    crate::route::distance(
                        self.world.pos[owner as usize],
                        self.world.pos[t as usize],
                    ),
                    t,
                )
            });
            if let Some(&target) = targets.first() {
                let pos = self.world.pos[target as usize];
                let dir = self.displacement_direction(owner);
                let stop = (
                    pos.0 - dir.0.mul(Fp::from_data(0.5)),
                    pos.1 - dir.1.mul(Fp::from_data(0.5)),
                );
                if self
                    .level
                    .tile(World::cell_of(stop))
                    .is_some_and(|t| t.walkable())
                {
                    self.world.pos[owner as usize] = stop;
                }
                targets = self.displacement_around(pos, Fp::from_data(1.5));
            }
        } else if p.splash && p.targets != usize::MAX {
            if let Some(&target) = targets.first() {
                targets =
                    self.displacement_around(self.world.pos[target as usize], Fp::from_data(1.5));
            }
        }
        for target in targets {
            let point = self.world.pos[target as usize];
            self.displacement_hit(owner, target, p, p.scale, None);
            if p.chain > 0 {
                let mut links = self.displacement_around(point, p.chain_radius);
                links.retain(|&t| t != target);
                links.sort_by_key(|&t| {
                    (crate::route::distance(point, self.world.pos[t as usize]), t)
                });
                links.truncate(p.chain);
                for linked in links {
                    self.displacement_hit(owner, linked, p, p.scale, Some(point));
                }
            }
        }
        if p.cannon {
            let cannon = self.live_ops.iter().copied().find(|&t| {
                self.world.unit_meta[t as usize].token_host == Some(owner)
                    && crate::route::distance(
                        self.world.pos[owner as usize],
                        self.world.pos[t as usize],
                    ) <= Fp::from_data(1.01)
            });
            if let Some(cannon) = cannon {
                let target = self.select_operator_target(cannon).map(|t| t.0);
                if let Some(target) = target {
                    for t in self
                        .displacement_around(self.world.pos[target as usize], Fp::from_data(1.5))
                    {
                        self.displacement_hit(cannon, t, p, p.scale, None);
                    }
                }
            }
        }
    }
    pub(crate) fn cast_crowd_displacement(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.displacement_plan(owner) else {
            return false;
        };
        let Some(mut s) = self.skill_state(owner) else {
            return false;
        };
        let active = self.add_buff(spec, owner, Some(owner));
        s.active = active;
        self.set_skill_state(owner, s);
        self.skill_active_since.insert(owner, self.frame);
        self.world.op_cast[owner as usize] = None;
        let held = if p.mods.is_empty() {
            vec![]
        } else {
            self.displacement_modifier(
                owner,
                owner,
                "displacement_skill_attributes",
                None,
                p.mods.clone(),
            )
            .into_iter()
            .collect()
        };
        let mut state = State {
            plan: p.clone(),
            start: self.play_time,
            next: self.play_time + p.interval,
            target: None,
            centre: self.world.pos[owner as usize],
            held,
            aura: BTreeMap::new(),
            active,
        };
        match p.trigger {
            Trigger::Tether | Trigger::Vortex => {
                if let Some(target) = self.displacement_targets(owner, &p).first().copied() {
                    state.target = Some(target);
                    state.centre = self.world.pos[target as usize];
                    if let Some(buff) = self.literal_cc_status(owner, target, "root", p.duration) {
                        state.held.push(buff);
                    }
                }
            }
            Trigger::Instant | Trigger::Snow => {
                self.displacement_packet(owner, &p);
                if p.trigger == Trigger::Snow {
                    let dir = self.displacement_direction(owner);
                    let start = self.world.pos[owner as usize];
                    // Assumption for the unstated expansion cadence/layers:
                    // one new ground tile per second and one added layer.
                    // The selected first-talent text defines snow's actual
                    // entry damage, per-layer slow and first-enemy-exit end.
                    for i in 1..=p.snow_tiles {
                        let pos = (
                            start.0 + dir.0.mul(Fp::from_int(i as i64)),
                            start.1 + dir.1.mul(Fp::from_int(i as i64)),
                        );
                        let c = World::cell_of(pos);
                        if !self
                            .level
                            .tile(c)
                            .is_some_and(|t| t.walkable() && t.height_type == 0)
                        {
                            break;
                        }
                        let Some(talent) = p.snow_talent.clone() else {
                            continue;
                        };
                        let old = self.displacement_runtime.snow_cells.remove(&(c.row, c.col));
                        let (layers, activate, first, held, entered) = if let Some(mut old) = old {
                            let layers = (old.layers + 1).min(talent.max_layers);
                            for (_, buff) in std::mem::take(&mut old.held) {
                                if !self.buffs.insts[buff as usize].finished {
                                    self.remove_buff(buff, "snow_layer_changed");
                                }
                            }
                            (layers, old.activate, old.first, BTreeMap::new(),old.entered)
                        } else {
                            (
                                1,
                                self.play_time + Fp::from_int(i as i64),
                                None,
                                BTreeMap::new(),
                                BTreeSet::new(),
                            )
                        };
                        self.displacement_runtime.snow_cells.insert(
                            (c.row, c.col),
                            SnowCell {
                                source: owner,
                                activate,
                                layers,
                                talent,
                                first,
                                held,
                                skill_extra: false,
                                frozen: false,
                                damage: Fp::ZERO,
                                cold: Fp::ZERO,
                                next_damage: self.play_time + Fp::ONE,
                                entered,
                            },
                        );
                    }
                }
            }
            Trigger::Wave => {
                self.displacement_runtime.waves.push(Wave {
                    source: owner,
                    plan: p.clone(),
                    start: self.play_time + p.charge,
                    pos: self.world.pos[owner as usize],
                    direction: self.displacement_direction(owner),
                    travel: Fp::ZERO,
                    next: Fp::ZERO,
                    hit: BTreeSet::new(),
                });
            }
            _ => {}
        }
        self.displacement_runtime.states.insert(owner, state);
        if matches!(p.trigger, Trigger::Instant | Trigger::Snow) {
            if let Some(b) = active {
                self.remove_buff(b, "displacement_complete");
            }
        }
        true
    }
    pub(crate) fn crowd_displacement_attack(&mut self, owner: Uid) -> bool {
        let Some(state) = self.displacement_runtime.states.get(&owner) else {
            return false;
        };
        let p = state.plan.clone();
        if !matches!(p.trigger, Trigger::Next | Trigger::Mode) {
            if p.trigger == Trigger::Wave && self.play_time >= state.start + p.charge {
                return false;
            }
            self.op_cooldown_tick(owner);
            return true;
        }
        if !self.normal_attack_ready(owner, false, false)
            || self.displacement_targets(owner, &p).is_empty()
        {
            self.op_cooldown_tick(owner);
            return true;
        }
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        self.run_owner_event(owner, crate::nodes::Ev::BeforeAttack, None);
        let mut attack = (*p).clone();
        if let Some(talent) = p.attack_talent.as_ref() {
            // Assumption for the unspecified multi-packet correlation: one
            // first-talent roll per attack; its two hits and selected targets
            // share the enhanced attack and non-stacking target debuff.
            if self.roll(p.talent_probability.expect("bound enhanced probability")) {
                attack.scale = attack.scale.mul(talent.scale);
            } else {
                attack.attack_talent = None;
            }
        }
        self.displacement_packet(owner, &attack);
        self.gain_sp(owner, 2);
        self.run_owner_event(owner, crate::nodes::Ev::AfterAttack, None);
        if p.trigger == Trigger::Next {
            if let Some(active) = self.skill_state(owner).and_then(|s| s.active) {
                self.remove_buff(active, "displacement_consumed");
            }
        }
        true
    }
    pub(crate) fn finish_crowd_displacement(&mut self, owner: Uid, why: &str) {
        let Some(state) = self.displacement_runtime.states.remove(&owner) else {
            return;
        };
        let p = state.plan;
        if p.trigger == Trigger::Wave && why != "displacement_launch" {
            self.displacement_runtime
                .waves
                .retain(|wave| wave.source != owner || wave.start <= self.play_time);
        }
        if p.dash {
            // Assumption: this is a lunge from the deployment tile; the
            // operator returns after the instantaneous impact, like its
            // ordinary attack animation, rather than changing its tile.
            self.world.pos[owner as usize] = state.centre;
        }
        if matches!(p.trigger, Trigger::Tether | Trigger::Vortex) {
            self.displacement_runtime
                .moves
                .retain(|s| s.source != owner);
        }
        if self.world.alive[owner as usize]
            && !matches!(why, "owner_dead" | "fake_death" | "withdraw")
        {
            if p.trigger == Trigger::Mode && p.end_scale > Fp::ZERO {
                for target in self.displacement_targets(owner, &p) {
                    self.deal_damage(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk.mul(p.end_scale),
                        p.dtype,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            if p.trigger == Trigger::Vortex {
                for target in self.displacement_around(state.centre, Fp::from_data(1.5)) {
                    self.displacement_shift(owner, target, &p, None);
                }
            }
        }
        for id in state.held {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "displacement_skill_end");
            }
        }
        for (_, id) in state.aura {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "vortex_range_exit");
            }
        }
        if matches!(why, "owner_dead" | "fake_death" | "withdraw") {
            self.clear_displacement_snow(owner);
        }
    }
    fn clear_displacement_snow(&mut self, owner: Uid) {
        let cells: Vec<_> = self
            .displacement_runtime
            .snow_cells
            .iter()
            .filter_map(|(cell, snow)| (snow.source == owner).then_some(*cell))
            .collect();
        for cell in cells {
            if let Some(snow) = self.displacement_runtime.snow_cells.remove(&cell) {
                for (_, buff) in snow.held {
                    if !self.buffs.insts[buff as usize].finished {
                        self.remove_buff(buff, "snow_removed");
                    }
                }
            }
        }
    }
    pub fn active_snow_layers(&self,owner:Uid,row:i32,col:i32)->usize{
        self.displacement_runtime.snow_cells.get(&(row,col)).filter(|s|s.source==owner).map_or(0,|s|s.layers)
    }
    pub fn active_snow_frozen(&self,owner:Uid,row:i32,col:i32)->bool{
        self.displacement_runtime.snow_cells.get(&(row,col)).is_some_and(|s|s.source==owner&&s.frozen)
    }
    pub(super) fn add_active_snow(&mut self,owner:Uid,cell:crate::data::Cell,talent:crate::crowd_displacement::SnowTalent,skill_extra:bool,damage:Fp,cold:Fp)->bool{
        let old=self.displacement_runtime.snow_cells.remove(&(cell.row,cell.col));let previous=old.as_ref().map_or(0,|s|s.layers);
        let (first,activate,next_damage,entered)=if let Some(old)=old{for(_,b)in old.held{self.remove_buff(b,"literal_snow_layer_change");}(old.first,old.activate,old.next_damage,old.entered)}else{(None,self.play_time,self.play_time+Fp::ONE,BTreeSet::new())};
        let layers=(previous+1).min(talent.max_layers);
        // Frozen ground keeps its five layers until this skill ends. This
        // is the assumed gameplay meaning of freezing a tile, not a unit.
        self.displacement_runtime.snow_cells.insert((cell.row,cell.col),SnowCell{source:owner,activate,layers,talent,first,held:BTreeMap::new(),skill_extra,frozen:skill_extra&&layers>=5,damage,cold,next_damage,entered});previous>=5
    }
    pub(super) fn finish_active_snow(&mut self,owner:Uid){for s in self.displacement_runtime.snow_cells.values_mut().filter(|s|s.source==owner){s.skill_extra=false;s.frozen=false;s.damage=Fp::ZERO;s.cold=Fp::ZERO;}}
    fn tick_displacement_snow(&mut self) {
        let cells = std::mem::take(&mut self.displacement_runtime.snow_cells);
        for (cell, mut snow) in cells {
            let occupants: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.enemy[t as usize].is_some_and(|e| !e.flying)
                        && self.world.abnormal[t as usize] & crate::buff::ABN_LEVITATE == 0
                        && {
                            let root = World::cell_of(self.world.pos[t as usize]);
                            root.row == cell.0 && root.col == cell.1
                        }
                })
                .collect();
            if snow.skill_extra&&self.skill_state(snow.source).is_none_or(|s|s.active.is_none()){snow.skill_extra=false;snow.frozen=false;snow.damage=Fp::ZERO;snow.cold=Fp::ZERO;}
            if !self.world.alive[snow.source as usize]
                || !snow.frozen&&snow.first.is_some_and(|first| !occupants.contains(&first))
            {
                if snow.cold>Fp::ZERO{if let Some(t)=snow.first.filter(|&t|self.world.alive[t as usize]){self.literal_cc_status(snow.source,t,"cold",snow.cold);}}
                for (_, buff) in snow.held {
                    if !self.buffs.insts[buff as usize].finished {
                        self.remove_buff(buff, "snow_first_enemy_exit");
                    }
                }
                continue;
            }
            if self.play_time >= snow.activate {
                for t in snow
                    .entered
                    .iter()
                    .copied()
                    .filter(|t| !occupants.contains(t))
                    .collect::<Vec<_>>()
                {
                    if let Some(buff) = snow.held.remove(&t) {
                        if !self.buffs.insts[buff as usize].finished {
                            self.remove_buff(buff, "snow_range_exit");
                        }
                    }
                    snow.entered.remove(&t);
                    if snow.cold>Fp::ZERO&&self.world.alive[t as usize]{self.literal_cc_status(snow.source,t,"cold",snow.cold);}
                }
                let tick_damage=snow.damage>Fp::ZERO&&self.play_time>=snow.next_damage;
                if tick_damage{snow.next_damage+=Fp::ONE;}
                for target in occupants {
                    if tick_damage{self.deal_damage(snow.source,target,self.world.stats[snow.source as usize].atk.mul(snow.damage),DamageType::Magical,Fp::ZERO,Fp::ZERO);}
                    if !snow.held.contains_key(&target) {
                        snow.first.get_or_insert(target);
                        if snow.entered.insert(target){
                        self.deal_damage(
                            snow.source,
                            target,
                            self.world.stats[snow.source as usize]
                                .atk
                                .mul(snow.talent.damage),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        }
                        if self.world.alive[target as usize] {
                            if let Some(buff) = self.displacement_modifier(
                                snow.source,
                                target,
                                &format!("literal_snow_slow_{}_{}", cell.0, cell.1),
                                None,
                                vec![(
                                    Attr::MoveSpeed,
                                    FormulaItem::Multiplier,
                                    snow.talent.slow.mul(Fp::from_int(snow.layers as i64)),
                                )],
                            ) {
                                snow.held.insert(target, buff);
                            }
                        }
                    }
                }
            }
            self.displacement_runtime.snow_cells.insert(cell, snow);
        }
    }
    pub(crate) fn tick_crowd_displacement(&mut self) {
        self.tick_displacement_snow();
        let owners: Vec<_> = self.displacement_runtime.states.keys().copied().collect();
        for owner in owners {
            let Some(mut s) = self.displacement_runtime.states.remove(&owner) else {
                continue;
            };
            if !self.world.alive[owner as usize] {
                self.displacement_runtime.states.insert(owner, s);
                self.finish_crowd_displacement(owner, "owner_dead");
                continue;
            }
            if s.plan.trigger == Trigger::Vortex {
                let recipients = self.displacement_around(s.centre, Fp::from_data(1.5));
                for target in s
                    .aura
                    .keys()
                    .copied()
                    .filter(|target| !recipients.contains(target))
                    .collect::<Vec<_>>()
                {
                    if let Some(id) = s.aura.remove(&target) {
                        if !self.buffs.insts[id as usize].finished {
                            self.remove_buff(id, "vortex_range_exit");
                        }
                    }
                }
                for target in recipients {
                    if !s.aura.contains_key(&target) {
                        if let Some(id) = self.displacement_modifier(
                            owner,
                            target,
                            "vortex_move_slow",
                            None,
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, s.plan.move_slow)],
                        ) {
                            s.aura.insert(target, id);
                        }
                    }
                }
            }
            while matches!(s.plan.trigger, Trigger::Tether | Trigger::Vortex)
                && self.play_time >= s.next
                && self.play_time <= s.start + s.plan.duration
            {
                let targets = if s.plan.trigger == Trigger::Tether {
                    s.target
                        .filter(|&t| self.world.alive[t as usize])
                        .into_iter()
                        .collect()
                } else {
                    self.displacement_around(s.centre, Fp::from_data(1.5))
                };
                for target in targets {
                    self.displacement_hit(
                        owner,
                        target,
                        &s.plan,
                        s.plan.scale,
                        (s.plan.trigger == Trigger::Vortex).then_some(s.centre),
                    );
                }
                s.next += s.plan.interval;
            }
            self.displacement_runtime.states.insert(owner, s);
        }
        let ending_targets=self.displacement_runtime.moves.iter().map(|m|m.target).collect::<BTreeSet<_>>();
        let mut moves = std::mem::take(&mut self.displacement_runtime.moves);
        for shift in &mut moves {
            let t = shift.target as usize;
            if self.play_time > shift.end
                || (shift.stop_source && (!self.world.alive[shift.source as usize] || self.world.disappeared[shift.source as usize]))
                || self.world.disappeared[t]
                || !self.world.alive[t]
                || self.world.abnormal[t] & ABN_UNBALANCE_IMMUNE != 0
            {
                if shift.centre.is_some(){self.equipment_trait_pull_end(shift.source,shift.target);}
                shift.end=self.play_time;
                continue;
            }
            let mass = self.effective_enemy_mass(t as u32);
            let speed = crate::group_skill::pull_speed(
                shift.force + self.world.attrs[shift.source as usize].get(Attr::BaseForceLevel),
                mass,
            );
            let pos = self.world.pos[t];
            let (direction, distance) = if let Some(centre) = shift.centre {
                let dx = (centre.0 - pos.0).to_f64();
                let dy = (centre.1 - pos.1).to_f64();
                let d = (dx * dx + dy * dy).sqrt();
                if d < 1e-6 {
                    self.equipment_trait_pull_end(shift.source,shift.target);
                    shift.end=self.play_time;
                    continue;
                }
                (
                    (Fp::from_data(dx / d), Fp::from_data(dy / d)),
                    Fp::from_data(d),
                )
            } else {
                (shift.direction, Fp::from_int(1000))
            };
            let impulse_dt = (shift.end - self.play_time).max(Fp::ZERO).min(self.dt);
            let step = speed.mul(impulse_dt).min(distance);
            let next = (pos.0 + direction.0.mul(step), pos.1 + direction.1.mul(step));
            let old_tile = self.level.tile(World::cell_of(pos));
            let new_tile = self.level.tile(World::cell_of(next));
            let wall = new_tile.is_none_or(|tile| {
                !tile.walkable()
                    || (tile.height_type > 0 && old_tile.is_some_and(|old| old.height_type == 0))
            });
            if wall {
                shift.end = self.play_time;
                if shift.centre.is_some(){self.equipment_trait_pull_end(shift.source,shift.target);}
                if shift.wall_stun > Fp::ZERO {
                    self.literal_cc_status(shift.source, shift.target, "stun", shift.wall_stun);
                }
                continue;
            }
            self.release_block(shift.target);
            self.world.pos[t] = next;
            self.spatial_unbalanced_step(shift.target,pos,next);
            if shift.centre.is_some(){
                self.equipment_trait_pull_step(shift.source,shift.target,pos,next);
                if step>=distance{shift.end=self.play_time;}
            }
            if let Some(st) = self.world.steer[t].as_mut() {
                st.pos = crate::steering::V2 {
                    x: next.0.to_f64() as f32,
                    y: next.1.to_f64() as f32,
                };
                st.velocity = crate::steering::V2::ZERO;
            }
            self.update_enemy_current_tile(shift.target, true);
            if shift.brush_stun > Fp::ZERO {
                for other in self.displacement_around(next, Fp::from_data(0.3)) {
                    if other != shift.target && shift.brushed.insert(other) {
                        self.literal_cc_status(shift.source, other, "stun", shift.brush_stun);
                    }
                }
            }
        }
        for shift in &moves{if shift.centre.is_some()&&(self.play_time>=shift.end||!self.world.alive[shift.target as usize]){self.equipment_trait_pull_end(shift.source,shift.target);}}
        for shift in &mut moves{if (self.play_time>=shift.end||!self.world.alive[shift.target as usize])&&shift.motion_lock.is_some(){self.remove_buff(shift.motion_lock.take().unwrap(),"spatial_drag_finished");}}
        moves.retain(|s| self.play_time < s.end && self.world.alive[s.target as usize]);
        self.displacement_runtime.moves.extend(moves);
        for target in ending_targets {self.route_lifecycle_unbalance_finished(target,false);}
        let trails = std::mem::take(&mut self.displacement_runtime.trails);
        for mut trail in trails {
            if !self.world.alive[trail.target as usize] || self.play_time > trail.end {
                continue;
            }
            let pos = self.world.pos[trail.target as usize];
            let distance = crate::route::distance(trail.last, pos);
            if distance > Fp::ZERO {
                self.deal_damage(
                    trail.source,
                    trail.target,
                    distance.mul(trail.per_tile),
                    DamageType::True,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            trail.last = pos;
            self.displacement_runtime.trails.push(trail);
        }
        let waves = std::mem::take(&mut self.displacement_runtime.waves);
        for mut wave in waves {
            if self.play_time < wave.start {
                self.displacement_runtime.waves.push(wave);
                continue;
            }
            if let Some(active) = self
                .displacement_runtime
                .states
                .get(&wave.source)
                .and_then(|s| s.active)
            {
                self.remove_buff(active, "displacement_launch");
            }
            // Assumption: unspecified projectile speed is 6 tiles/second;
            // authored dist_interval controls damage density independently.
            let step = Fp::from_int(6).mul(self.dt);
            while wave.next <= wave.travel + step && wave.next <= wave.plan.max_distance {
                let delta = wave.next - wave.travel;
                let point = (
                    wave.pos.0 + wave.direction.0.mul(delta),
                    wave.pos.1 + wave.direction.1.mul(delta),
                );
                let targets = self.displacement_around(point, Fp::from_data(0.75));
                for target in targets {
                    self.deal_damage(
                        wave.source,
                        target,
                        self.world.stats[wave.source as usize]
                            .atk
                            .mul(wave.plan.scale),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.deal_damage(
                        wave.source,
                        target,
                        self.world.stats[wave.source as usize]
                            .atk
                            .mul(wave.plan.magic_scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    if wave.hit.insert(target) {
                        self.displacement_shift(wave.source, target, &wave.plan, None);
                    }
                }
                wave.next += wave.plan.distance_interval;
            }
            wave.pos = (
                wave.pos.0 + wave.direction.0.mul(step),
                wave.pos.1 + wave.direction.1.mul(step),
            );
            wave.travel += step;
            if wave.travel < wave.plan.max_distance
                && self.level.tile(World::cell_of(wave.pos)).is_some()
            {
                self.displacement_runtime.waves.push(wave);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod neutral_tests {
    // TEXT char_1046_sbell2 talent: "地面敌人经过时立即受到……法术伤害" and the
    // slow. enemy_3003_alymot-like neutral units ("友好单位", side mask 4)
    // sit in live_enemies so enemies can hit them, but our snow must not.
    use crate::{battle::{Battle, BattleOpts}, event::{NullSink, Side}, fp::Fp, world::Uid};

    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let data = crate::c10e_tests::data().expect("gamedata");
        let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_1-1", "rogue_4");
        let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        let neutral_t = b.level.enemies.iter().position(|e| e.key == "enemy_2088_skzdwz").unwrap();
        let neutral = b.world.len() as Uid;
        b.spawn_enemy(neutral_t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        assert_eq!(b.world.side[neutral as usize], Side::Neutral);
        let mut hostile = None;
        for t in 0..b.level.enemies.len() {
            let u = b.world.len() as Uid;
            b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
            if b.world.len() > u as usize && b.world.side[u as usize] == Side::Enemy
                && b.world.enemy[u as usize].is_some_and(|e| !e.flying) {
                hostile = Some(u);
                break;
            }
        }
        let hostile = hostile.expect("a ground hostile enemy in the level");
        let pos = b.world.pos[hostile as usize];
        b.world.pos[neutral as usize] = pos;
        (b, neutral, hostile)
    }

    #[test]
    fn our_snow_hurts_the_enemy_but_not_the_neutral_unit() {
        let (mut b, neutral, hostile) = field();
        let pos = b.world.pos[hostile as usize];
        let src = b.world.spawn(Side::Ally, 0, pos, b.world.attrs[hostile as usize]);
        b.buffs.ensure_owner(src);
        let cell = crate::world::World::cell_of(pos);
        let talent = crate::crowd_displacement::SnowTalent { damage: Fp::ONE, slow: Fp::ZERO, max_layers: 5 };
        b.add_active_snow(src, cell, talent, false, Fp::ZERO, Fp::ZERO);
        b.tick_displacement_snow();
        let (h, n) = (hostile as usize, neutral as usize);
        assert!(b.world.hp[h] < b.world.stats[h].max_hp, "the enemy on the snow is hurt");
        assert_eq!(b.world.hp[n], b.world.stats[n].max_hp, "the neutral unit on the snow is not hurt");
        assert!(b.live_hostiles().contains(&hostile) && !b.live_hostiles().contains(&neutral));
        assert!(b.live_enemies.contains(&neutral), "enemies can still target it");
    }
}
