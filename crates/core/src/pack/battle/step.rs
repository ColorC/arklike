//! The per-tick simulation systems. The order is part of the determinism
//! contract; see `docs/DESIGN.md`.

use super::effects::Ctx;
use super::*;
use crate::data::Direction;
use crate::engine::{self, BattleDriver};
use crate::event::Outcome as CoreOutcome;
use crate::pack::content::model::*;
use crate::pack::content::ScheduleKind;
use crate::slots::{
    BlockCandidate, RulePolicies, RulesBox, SpTrigger, TargetCandidate,
};
use crate::steering::V2;

fn dir_from_core(d: Direction) -> Dir {
    match d {
        Direction::Right => Dir::Right,
        Direction::Down => Dir::Down,
        Direction::Left => Dir::Left,
        Direction::Up => Dir::Up,
    }
}

impl BattleDriver for Battle {
    type Policies = RulesBox;

    fn policies(&self) -> &Self::Policies {
        &self.rules
    }

    fn on_frame_advance(&mut self, _dt: Fp) {
        self.s.tick += 1;
    }

    fn on_cost(&mut self) {
        let dt = self.dt();
        let regen = self.level().def.cost_regen.mul(dt);
        let max = self.level().def.max_cost;
        if self.s.cost < max {
            self.s.cost = (self.s.cost + regen).min(max);
        }
    }

    fn on_deck(&mut self) {
        for slot in self.s.squad.iter_mut() {
            slot.cooldown = slot.cooldown.saturating_sub(1);
        }
    }

    fn on_units(&mut self) {
        if self.rules.phases().post_fsm_buff_order() {
            self.sys_movement();
            self.sys_attacks();
            self.sys_projectiles();
            self.sys_behaviors();
            self.sys_buffs();
            self.sys_skills();
        } else {
            self.sys_buffs();
            self.sys_skills();
            self.sys_movement();
            self.sys_attacks();
            self.sys_projectiles();
            self.sys_behaviors();
        }
    }

    fn on_map(&mut self) {
        self.sys_auras();
    }

    fn on_player_input(&mut self) {}

    fn on_scheduler(&mut self) {
        self.sys_schedule();
    }

    fn on_late_update(&mut self) {
        self.sys_cleanup();
        self.sys_end_check();
    }

    fn outcome(&self) -> Option<CoreOutcome> {
        match self.s.outcome {
            Outcome::Running => None,
            Outcome::Won => Some(CoreOutcome::Win),
            Outcome::Lost => Some(CoreOutcome::Lose),
        }
    }
}

impl Battle {
    /// Advances the battle by one tick through the single [`crate::engine::step_tick`] loop.
    pub fn step(&mut self) {
        if self.s.outcome != Outcome::Running {
            return;
        }
        engine::step_tick(self);
    }

    /// Advances up to `n` ticks through [`crate::engine::run_ticks`].
    pub fn run_ticks(&mut self, n: u32) {
        engine::run_ticks(self, n);
    }

    fn sys_schedule(&mut self) {
        let c = self.content.clone();
        let lvl = &c.levels[self.level];
        while self.s.next_sched < lvl.schedule.len()
            && lvl.schedule[self.s.next_sched].tick <= self.s.tick
        {
            let item = lvl.schedule[self.s.next_sched];
            self.s.next_sched += 1;
            match item.kind {
                ScheduleKind::WaveStart { wave } => {
                    self.s.current_wave = wave as u32 + 1;
                    self.emit(Event::WaveStarted { wave: wave as u32 });
                }
                ScheduleKind::Spawn {
                    wave,
                    fragment,
                    action,
                } => {
                    let act = &lvl.def.waves[wave].fragments[fragment].actions[action];
                    if let Some(cond) = &act.condition {
                        if !self.spawn_condition_holds(cond) {
                            continue;
                        }
                    }
                    let (enemy, route) = if act.choose.is_empty() {
                        (
                            act.enemy.as_ref().expect("validated"),
                            act.route.as_ref().expect("validated"),
                        )
                    } else {
                        let total: u32 = act.choose.iter().map(|c| c.weight).sum();
                        let mut roll = self.s.rng.below(total);
                        let mut pick = &act.choose[0];
                        for ch in &act.choose {
                            if roll < ch.weight {
                                pick = ch;
                                break;
                            }
                            roll -= ch.weight;
                        }
                        (&pick.enemy, &pick.route)
                    };
                    let e = c.enemy_index(enemy).expect("validated") as u32;
                    let r = lvl.route_index(route).expect("validated") as u32;
                    self.spawn_enemy(e, r, Fp::ZERO);
                }
            }
        }
    }

    fn spawn_condition_holds(&self, c: &SpawnCond) -> bool {
        let alive = self
            .s
            .entities
            .iter()
            .filter(|e| e.alive && e.team == Team::Hostile)
            .count() as u32;
        let leaked = self.s.leaked_total;
        c.leaked_at_least.is_none_or(|v| leaked >= v)
            && c.leaked_at_most.is_none_or(|v| leaked <= v)
            && c.alive_at_most.is_none_or(|v| alive <= v)
            && c.alive_at_least.is_none_or(|v| alive >= v)
    }

    fn sys_auras(&mut self) {
        let c = self.content.clone();
        let lvl = &c.levels[self.level];
        let n = self.s.entities.len();
        for ix in 0..n {
            let e = &self.s.entities[ix];
            if !e.alive {
                continue;
            }
            let (x, y) = Self::tile_of(e);
            let Some(cell) = lvl.grid.get(x, y) else {
                continue;
            };
            let Some(aura) = &c.tiles[cell as usize].aura else {
                continue;
            };
            let applies = match aura.affects {
                Side::Enemies => e.team == Team::Hostile,
                Side::Allies => e.team == Team::Player,
                Side::Any => true,
            };
            if !applies {
                continue;
            }
            let id = e.id;
            let bi = c.buff_index(&aura.buff).expect("validated");
            let dt = self.dt();
            self.add_buff(
                id,
                bi,
                Some(aura.linger.max(dt)),
                1,
                0,
            );
        }
    }

    fn sys_buffs(&mut self) {
        let c = self.content.clone();
        let n = self.s.entities.len();
        for ix in 0..n {
            if !self.s.entities[ix].alive || self.s.entities[ix].buffs.is_empty() {
                continue;
            }
            let id = self.s.entities[ix].id;
            let mut fires: Vec<(u32, usize)> = Vec::new();
            let mut any_expired = false;
            for b in self.s.entities[ix].buffs.iter_mut() {
                if b.remaining > 0 {
                    b.remaining -= 1;
                    if b.remaining == 0 {
                        any_expired = true;
                    }
                }
                let def = &c.buffs[b.def as usize];
                let tps = self.rules.phases().ticks_per_second().max(1) as i64;
                for (pi, t) in b.timers.iter_mut().enumerate() {
                    *t -= 1;
                    if *t <= 0 {
                        let ticks = (def.periodic[pi].every.mul(Fp::from_int(tps)).round_int() as i32).max(1);
                        *t = ticks;
                        fires.push((b.def, pi));
                    }
                }
            }
            for (d, pi) in fires {
                let ctx = Ctx {
                    target: id,
                    trigger: 0,
                };
                self.run_effects(&c.buffs[d as usize].periodic[pi].effects, id, ctx);
            }
            if any_expired {
                let ix = self.idx_of(id).expect("exists");
                let mut gone = Vec::new();
                self.s.entities[ix].buffs.retain(|b| {
                    if b.remaining == 0 {
                        gone.push(b.def);
                        false
                    } else {
                        true
                    }
                });
                for d in gone {
                    self.emit(Event::BuffRemoved {
                        target: id,
                        buff: d,
                    });
                    // The buff is already gone, so run its expire triggers directly.
                    for on in &c.buffs[d as usize].on {
                        if on.event == TriggerEvent::Expire
                            && (on.chance >= Fp::ONE || self.s.rng.chance(on.chance))
                        {
                            self.run_effects(&on.effects, id, Ctx::default());
                        }
                    }
                }
            }
        }
    }

    fn sys_skills(&mut self) {
        let c = self.content.clone();
        let n = self.s.entities.len();
        for ix in 0..n {
            if !self.s.entities[ix].alive || self.s.entities[ix].skills.is_empty() {
                continue;
            }
            let id = self.s.entities[ix].id;
            let rate_mul = self.stat(ix, Stat::SpRate, Fp::ONE).max(Fp::ZERO);
            for slot in 0..self.s.entities[ix].skills.len() {
                let (skill, active_left) = {
                    let st = &self.s.entities[ix].skills[slot];
                    (st.skill, st.active_left)
                };
                let sk = &c.skills[skill as usize];
                if active_left > 0 {
                    let st = &mut self.s.entities[ix].skills[slot];
                    st.active_left -= 1;
                    if st.active_left == 0 {
                        self.emit(Event::SkillEnded { id, skill });
                        self.run_effects(&sk.end_effects, id, Ctx::default());
                    }
                    continue;
                }
                if sk.sp.gain == SpGain::Time {
                    let dt = self.dt();
                    let per_tick = self
                        .rules
                        .sp()
                        .sp_delta(SpTrigger::PerSecond, sk.sp.rate, rate_mul, dt);
                    let st = &mut self.s.entities[ix].skills[slot];
                    st.sp = (st.sp + per_tick).min(sk.sp.cost);
                }
                if sk.trigger == Trigger::Auto
                    && self.s.entities[ix].skills[slot].sp >= sk.sp.cost
                    && self.auto_conditions_hold(ix, sk)
                {
                    self.start_skill(ix, slot);
                }
            }
        }
    }

    fn auto_conditions_hold(&self, ix: usize, sk: &SkillDef) -> bool {
        if self.has_flag(ix, Flag::Silence) || self.has_flag(ix, Flag::Stun) {
            return false;
        }
        if let Some(below) = sk.when.hp_below {
            if self.s.entities[ix].hp.div(self.max_hp(ix)) >= below {
                return false;
            }
        }
        !(sk.needs_target && self.attack_candidates(ix).is_empty())
    }

    /// Starts the skill in `slot` of entity `ix`, spending its SP.
    pub(crate) fn start_skill(&mut self, ix: usize, slot: usize) {
        let c = self.content.clone();
        let id = self.s.entities[ix].id;
        let skill = self.s.entities[ix].skills[slot].skill;
        let sk = &c.skills[skill as usize];
        let target = self.attack_candidates(ix).first().copied().unwrap_or(0);
        let active_left = if sk.duration > Fp::ZERO {
            self.secs_to_ticks(sk.duration).max(1) as i32
        } else {
            0
        };
        {
            let st = &mut self.s.entities[ix].skills[slot];
            st.sp = Fp::ZERO;
            st.active_left = active_left;
        }
        self.emit(Event::SkillStarted { id, skill });
        self.run_effects(&sk.effects, id, Ctx { target, trigger: 0 });
    }

    fn sys_movement(&mut self) {
        let c = self.content.clone();
        let n = self.s.entities.len();
        for ix in 0..n {
            let e = &self.s.entities[ix];
            if !e.alive || e.team != Team::Hostile {
                continue;
            }
            let def = &c.enemies[e.def as usize];
            let id = e.id;
            // Validate the blocker.
            if e.blocked_by != 0 {
                let still = self
                    .idx_of(e.blocked_by)
                    .is_some_and(|u| self.s.entities[u].alive);
                if !still {
                    self.s.entities[ix].blocked_by = 0;
                }
            }
            let ground = def.move_kind == MoveKind::Ground;
            if ground && self.s.entities[ix].blocked_by == 0 {
                self.try_block(ix);
            }
            if self.has_flag(ix, Flag::Stun) || self.has_flag(ix, Flag::Root) {
                continue;
            }
            let e = &mut self.s.entities[ix];
            if e.wait_left > 0 {
                e.wait_left -= 1;
                continue;
            }
            if e.blocked_by != 0 {
                continue;
            }
            if def.attack.stop_to_attack && !self.attack_candidates(ix).is_empty() {
                continue;
            }
            let speed = self.stat(ix, Stat::MoveSpeed, def.speed).max(Fp::ZERO);
            let dt = self.dt();
            let step = speed.mul(dt);
            let route_ix = self.s.entities[ix].route as usize;
            let (new_progress, new_pos, next_wp, reached_end) = {
                let path = &self.routes[route_ix];
                let e = &mut self.s.entities[ix];
                let mut np = e.progress + step;
                if let Some(&(wd, ticks)) = path.waits.get(e.wait_idx as usize) {
                    if np >= wd {
                        np = wd;
                        e.wait_idx += 1;
                        e.wait_left = ticks;
                    }
                }
                let clamped = np.min(path.total);
                let pos = path.position(clamped);
                let wp = path.next_waypoint(clamped);
                e.progress = clamped;
                e.pos = pos;
                (clamped, pos, wp, clamped >= path.total)
            };
            let _ = new_progress;
            let dx = (next_wp.0 - new_pos.0).to_f64() as f32;
            let dy = (next_wp.1 - new_pos.1).to_f64() as f32;
            self.update_facing_toward(ix, dx, dy);
            if reached_end {
                let cost = def.leak_cost.max(0) as u32;
                let e = &mut self.s.entities[ix];
                e.alive = false;
                e.leaked = true;
                self.s.lives = self.s.lives.saturating_sub(cost);
                self.s.leaked_total += cost;
                self.emit(Event::Leaked { id, cost });
            }
        }
    }

    pub(crate) fn update_facing_toward(&mut self, ix: usize, dx_screen: f32, dy_screen: f32) {
        // Screen coordinates grow downward (+y = Down); FacingPolicy uses standard +y = Up.
        let dx = dx_screen;
        let dy = -dy_screen;
        if self.rules.facing().should_turn(dx, dy) {
            if let Some(d) = self.rules.facing().quantize_direction(dx, dy) {
                self.s.entities[ix].dir = dir_from_core(d);
            }
        }
    }

    /// Lets a free ground unit within `BlockPolicy::intercept_radius_sq` stop the enemy.
    fn try_block(&mut self, ix: usize) {
        let period = self.rules.block().search_period_ticks().max(1) as u32;
        if self.s.tick % period != 0 {
            return;
        }
        let eid = self.s.entities[ix].id;
        let e_pos = self.s.entities[ix].pos;
        let flying = self.is_flying(&self.s.entities[ix]);
        let mut found: Option<(u32, (Fp, Fp))> = None;
        for u in 0..self.s.entities.len() {
            let ue = &self.s.entities[u];
            if !ue.alive || ue.team != Team::Player {
                continue;
            }
            let cap = (self
                .stat(
                    u,
                    Stat::Block,
                    Fp::from_int(self.content.units[ue.def as usize].block as i64),
                )
                .floor_int() as i32)
                .max(0);
            let used = self
                .s
                .entities
                .iter()
                .filter(|o| o.alive && o.blocked_by == ue.id)
                .count() as i32;
            if used < cap {
                let dx = e_pos.0 - ue.pos.0;
                let dy = e_pos.1 - ue.pos.1;
                let dist_sq = dx.mul(dx) + dy.mul(dy);
                let cand = BlockCandidate {
                    enemy: eid,
                    block_cost: 1,
                    flying,
                    unblockable: false,
                    dist_sq,
                };
                if self.rules.block().can_block(&cand, i64::from(cap - used)) {
                    found = Some((ue.id, ue.pos));
                    break;
                }
            }
        }
        if let Some((unit_id, blocker_pos)) = found {
            let stable: Vec<V2> = self
                .s
                .entities
                .iter()
                .filter(|o| o.alive && o.blocked_by == unit_id)
                .map(|o| V2::new(o.pos.0.to_f64() as f32, o.pos.1.to_f64() as f32))
                .collect();
            let offset = self.rules.block().blocked_offset(
                V2::new(blocker_pos.0.to_f64() as f32, blocker_pos.1.to_f64() as f32),
                V2::new(e_pos.0.to_f64() as f32, e_pos.1.to_f64() as f32),
                0.30,
                &stable,
            );
            self.s.entities[ix].blocked_by = unit_id;
            if offset.x.is_finite() && offset.y.is_finite() {
                self.s.entities[ix].pos = (
                    Fp::from_f64(offset.x as f64),
                    Fp::from_f64(offset.y as f64),
                );
            }
            self.emit(Event::Blocked {
                enemy: eid,
                unit: unit_id,
            });
        }
    }

    /// Entities the entity at `ix` could attack right now, best target first.
    pub(crate) fn attack_candidates(&self, ix: usize) -> Vec<u32> {
        let e = &self.s.entities[ix];
        let c = &self.content;
        match e.team {
            Team::Player => {
                let def = &c.units[e.def as usize];
                if def.attack.kind == AttackKind::Heal {
                    let mut v: Vec<TargetCandidate> = self
                        .s
                        .entities
                        .iter()
                        .enumerate()
                        .filter(|(oi, o)| {
                            o.alive
                                && o.team == e.team
                                && o.id != e.id
                                && o.hp < self.max_hp(*oi)
                                && self.in_range_of(e, o)
                        })
                        .map(|(oi, o)| TargetCandidate {
                            uid: o.id,
                            blocked_by_attacker: false,
                            flying: false,
                            dist_to_goal: Fp::ZERO,
                            hp_ratio: o.hp.div(self.max_hp(oi)),
                            taunt: 0,
                        })
                        .collect();
                    v.sort_by(|a, b| self.rules.targeting().compare_heal(a, b));
                    v.into_iter()
                        .take(def.attack.count as usize)
                        .map(|x| x.uid)
                        .collect()
                } else {
                    let mut v: Vec<TargetCandidate> = self
                        .s
                        .entities
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| {
                            o.alive
                                && o.team == Team::Hostile
                                && if self.is_flying(o) {
                                    def.attack.hits_air
                                } else {
                                    def.attack.hits_ground
                                }
                                && self.in_range_of(e, o)
                        })
                        .map(|(oi, o)| {
                            let total = self
                                .routes
                                .get(o.route as usize)
                                .map_or(Fp::ZERO, |r| r.total);
                            TargetCandidate {
                                uid: o.id,
                                blocked_by_attacker: o.blocked_by == e.id,
                                flying: self.is_flying(o),
                                dist_to_goal: total - o.progress,
                                hp_ratio: o.hp.div(self.max_hp(oi)),
                                taunt: 0,
                            }
                        })
                        .collect();
                    v.sort_by(|a, b| self.rules.targeting().compare_attack(a, b, false));
                    v.into_iter()
                        .take(def.attack.count as usize)
                        .map(|x| x.uid)
                        .collect()
                }
            }
            Team::Hostile => {
                let def = &c.enemies[e.def as usize];
                if def.attack.radius <= Fp::ZERO {
                    if e.blocked_by != 0 {
                        vec![e.blocked_by]
                    } else {
                        Vec::new()
                    }
                } else {
                    let r2 = def.attack.radius.mul(def.attack.radius);
                    let mut v: Vec<TargetCandidate> = self
                        .s
                        .entities
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| o.alive && o.team == Team::Player)
                        .filter_map(|(oi, o)| {
                            let dx = o.pos.0 - e.pos.0;
                            let dy = o.pos.1 - e.pos.1;
                            let d2 = dx.mul(dx) + dy.mul(dy);
                            (d2 <= r2).then(|| TargetCandidate {
                                uid: o.id,
                                blocked_by_attacker: e.blocked_by == o.id,
                                flying: false,
                                dist_to_goal: d2,
                                hp_ratio: o.hp.div(self.max_hp(oi)),
                                taunt: 0,
                            })
                        })
                        .collect();
                    v.sort_by(|a, b| self.rules.targeting().compare_attack(a, b, false));
                    v.into_iter()
                        .take(def.attack.count as usize)
                        .map(|x| x.uid)
                        .collect()
                }
            }
        }
    }

    fn sys_attacks(&mut self) {
        let c = self.content.clone();
        let n = self.s.entities.len();
        for ix in 0..n {
            if !self.s.entities[ix].alive {
                continue;
            }
            let e = &mut self.s.entities[ix];
            if e.atk_cd > 0 {
                e.atk_cd -= 1;
            }
            if e.atk_cd > 0 {
                continue;
            }
            if self.has_flag(ix, Flag::Stun) || self.has_flag(ix, Flag::Disarm) {
                continue;
            }
            let team = self.s.entities[ix].team;
            let def_ix = self.s.entities[ix].def as usize;
            let (attack, interval) = match team {
                Team::Player => (&c.units[def_ix].attack, c.units[def_ix].attack_interval),
                Team::Hostile => (&c.enemies[def_ix].attack, c.enemies[def_ix].attack_interval),
            };
            let targets = self.attack_candidates(ix);
            if targets.is_empty() {
                continue;
            }
            let src = self.s.entities[ix].id;
            let dt = self.dt();
            let interval = self.stat(ix, Stat::AttackInterval, interval);
            let timing = self
                .rules
                .attack()
                .compute_timing(interval, Fp::from_int(100), dt);
            self.s.entities[ix].atk_cd = self
                .secs_to_ticks(timing.interval + timing.windup)
                .max(1) as i32;
            if team == Team::Hostile {
                if let Some(ti) = self.idx_of(targets[0]) {
                    let dx = (self.s.entities[ti].pos.0 - self.s.entities[ix].pos.0).to_f64() as f32;
                    let dy = (self.s.entities[ti].pos.1 - self.s.entities[ix].pos.1).to_f64() as f32;
                    self.update_facing_toward(ix, dx, dy);
                }
            }
            let raw = self.atk(ix);
            self.emit(Event::Attack {
                src,
                target: targets[0],
            });
            for &t in &targets {
                if attack.projectile_speed > Fp::ZERO {
                    let id = self.alloc_id();
                    let pos = self.s.entities[ix].pos;
                    self.s.projectiles.push(Projectile {
                        id,
                        src,
                        src_team: team,
                        src_def: def_ix as u32,
                        target: t,
                        pos,
                        speed: attack.projectile_speed.mul(dt),
                        amount: raw,
                        kind: attack.kind,
                        splash: attack.splash,
                    });
                    self.emit(Event::ProjectileLaunched { id, src, target: t });
                } else {
                    self.impact(src, team, def_ix, t, raw, attack.kind, attack.splash);
                }
            }
            self.gain_sp_on(ix, SpGain::Attack);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn impact(
        &mut self,
        src: u32,
        team: Team,
        def: usize,
        target: u32,
        raw: Fp,
        kind: AttackKind,
        splash: Fp,
    ) {
        let c = self.content.clone();
        let attack = match team {
            Team::Player => &c.units[def].attack,
            Team::Hostile => &c.enemies[def].attack,
        };
        let Some(ti) = self.idx_of(target) else {
            return;
        };
        let center = self.s.entities[ti].pos;
        let mut victims = vec![target];
        if splash > Fp::ZERO {
            let r2 = splash.mul(splash);
            for e in &self.s.entities {
                if !e.alive || e.id == target {
                    continue;
                }
                let right_team = if kind == AttackKind::Heal {
                    e.team == team
                } else {
                    e.team != team
                };
                if !right_team {
                    continue;
                }
                let dx = e.pos.0 - center.0;
                let dy = e.pos.1 - center.1;
                if dx.mul(dx) + dy.mul(dy) <= r2 {
                    victims.push(e.id);
                }
            }
        }
        for v in victims {
            match kind.damage_kind() {
                Some(dk) => {
                    self.damage(src, v, raw, dk);
                }
                None => {
                    self.heal(src, v, raw);
                }
            }
        }
        if !attack.on_hit.is_empty() {
            self.run_effects(&attack.on_hit, src, Ctx { target, trigger: 0 });
        }
    }

    fn sys_projectiles(&mut self) {
        let mut list = std::mem::take(&mut self.s.projectiles);
        let mut keep = Vec::with_capacity(list.len());
        for mut p in list.drain(..) {
            let Some(ti) = self.idx_of(p.target) else {
                continue;
            };
            if !self.s.entities[ti].alive {
                continue;
            }
            let tp = self.s.entities[ti].pos;
            let dx = tp.0 - p.pos.0;
            let dy = tp.1 - p.pos.1;
            let dist = (dx.mul(dx) + dy.mul(dy)).sqrt();
            if dist <= p.speed {
                self.impact(
                    p.src,
                    p.src_team,
                    p.src_def as usize,
                    p.target,
                    p.amount,
                    p.kind,
                    p.splash,
                );
            } else {
                p.pos = (p.pos.0 + dx.div(dist).mul(p.speed), p.pos.1 + dy.div(dist).mul(p.speed));
                keep.push(p);
            }
        }
        // Projectiles never spawn projectiles, but keep any that were added.
        keep.append(&mut self.s.projectiles);
        self.s.projectiles = keep;
    }

    fn sys_behaviors(&mut self) {
        let c = self.content.clone();
        let mut calls: Vec<(u32, BehaviorHandler)> = Vec::new();
        for e in &self.s.entities {
            if !e.alive {
                continue;
            }
            let name = match e.team {
                Team::Player => &c.units[e.def as usize].behavior,
                Team::Hostile => &c.enemies[e.def as usize].behavior,
            };
            if let Some(n) = name {
                if let Some(h) = self.registry.behaviors.get(n) {
                    calls.push((e.id, h.clone()));
                }
            }
        }
        for (id, h) in calls {
            if self.idx_of(id).is_some_and(|i| self.s.entities[i].alive) {
                h(self, id);
            }
        }
    }

    fn sys_cleanup(&mut self) {
        // Summon lifetimes.
        for e in self.s.entities.iter_mut() {
            if e.alive && e.life_left > 0 {
                e.life_left -= 1;
                if e.life_left == 0 {
                    e.alive = false;
                }
            }
        }
        while let Some(ix) = self.s.entities.iter().position(|e| !e.alive) {
            let (id, def, team, leaked, killer) = {
                let e = &self.s.entities[ix];
                (e.id, e.def, e.team, e.leaked, e.killer)
            };
            if !leaked {
                self.emit(Event::Died { id, def, team });
                self.fire_buff_event(id, TriggerEvent::Death, killer, None);
            }
            self.release_blocked(id);
            let ix = self.idx_of(id).expect("still present");
            self.s.entities.remove(ix);
            if team == Team::Player {
                let redeploy = self.content.units[def as usize].redeploy;
                self.free_squad_slot(id, redeploy);
            }
        }
    }

    fn sys_end_check(&mut self) {
        let time_limit = self.level().def.time_limit;
        let time_up = time_limit.is_some_and(|t| self.s.tick >= self.secs_to_ticks(t));
        let level = self.level();
        let all_spawned = self.s.next_sched >= level.schedule.len();
        let none_left = !self
            .s
            .entities
            .iter()
            .any(|e| e.alive && e.team == Team::Hostile);
        let outcome = if self.s.lives == 0 {
            Outcome::Lost
        } else if all_spawned && none_left {
            Outcome::Won
        } else if time_up {
            Outcome::Lost
        } else {
            Outcome::Running
        };
        if outcome != Outcome::Running {
            self.s.outcome = outcome;
            self.emit(Event::Ended { outcome });
        }
    }
}
