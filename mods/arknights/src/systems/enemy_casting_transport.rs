//! [STUB DurbusAbility] Existing UIDs become hidden passengers, follow the
//! carrier, and reappear on its route. Buff application and mode changes use
//! the ordinary BuffStore and component paths, never a replacement unit.
use crate::{
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    component::CBuff,
    enemy_casting_transport::{
        FallCast, Passenger, Plan, Release, ReleaseOp, Transport, Validation,
    },
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_transport_is_passenger(&self, unit: Uid) -> bool {
        self.enemy_casting_transports.passengers.contains_key(&unit)
    }
    pub(crate) fn enemy_transport_has_pending(&self) -> bool {
        !self.enemy_casting_transports.releases.is_empty()
    }
    pub(crate) fn enemy_transport_is_casting(&self, owner: Uid) -> bool {
        self.enemy_casting_transports
            .transports
            .iter()
            .any(|((unit, _), state)| *unit == owner && state.fall.is_some())
    }

    fn transport_has_buff(&self, target: Uid, key: &str, source: Option<Uid>) -> bool {
        self.buffs
            .by_owner
            .get(target as usize)
            .into_iter()
            .flatten()
            .any(|&id| {
                let b = &self.buffs.insts[id as usize];
                !b.finished
                    && source.is_none_or(|source| b.source == Some(source))
                    && self.buffs.specs[b.spec as usize].key == key
            })
    }

    fn transport_validate(&self, owner: Uid, target: Uid, validator: &Validation) -> bool {
        match validator {
            Validation::Enemy {
                options,
                levels,
                motion,
                allow_none,
                way,
                blocked,
            } => {
                let mut options = *options;
                if self
                    .enemy_casting_transports
                    .passengers
                    .get(&target)
                    .is_some_and(|(host, _)| *host == owner)
                {
                    options.tf = false;
                    options.atf = false;
                }
                self.passes(owner, target, options)
                    && self.enemy_selector_options(target, *levels, *motion, *allow_none, *way)
                    && (!*blocked || self.world.blocked_by[target as usize] == Some(owner))
            }
            Validation::Buffs {
                options,
                keys,
                exclude,
                source_only,
                host_as_target,
            } => {
                let target = if *host_as_target {
                    let Some(host) = self.world.host[target as usize] else {
                        return false;
                    };
                    host
                } else {
                    target
                };
                let mut options = *options;
                if self
                    .enemy_casting_transports
                    .passengers
                    .get(&target)
                    .is_some_and(|(host, _)| *host == owner)
                {
                    options.tf = false;
                    options.atf = false;
                }
                self.passes(owner, target, options)
                    && (keys.iter().any(|key| {
                        self.transport_has_buff(target, key, source_only.then_some(owner))
                    }) != *exclude)
            }
            Validation::Group {
                options,
                and,
                children,
            } => {
                let mut options = *options;
                if self
                    .enemy_casting_transports
                    .passengers
                    .get(&target)
                    .is_some_and(|(host, _)| *host == owner)
                {
                    options.tf = false;
                    options.atf = false;
                }
                self.passes(owner, target, options)
                    && if *and {
                        children
                            .iter()
                            .all(|v| self.transport_validate(owner, target, v))
                    } else {
                        children
                            .iter()
                            .any(|v| self.transport_validate(owner, target, v))
                    }
            }
        }
    }

    fn transport_add(
        &mut self,
        owner: Uid,
        target: Uid,
        source: Uid,
        buffs: &[CBuff],
    ) -> Result<Vec<u32>, String> {
        let mut held = Vec::new();
        for buff in buffs {
            let spec = crate::systems::components::spec_of(
                buff,
                SourceKind::EnemyTalent,
                &mut self.programs,
            );
            let spec = self.buffs.register(spec);
            self.has_programs = !self.programs.is_empty();
            if !buff.peek.is_empty() {
                self.spec_peek.insert(spec, buff.peek.clone());
            }
            let epoch = self.node_refusal_epoch;
            if let Some(id) = self.add_buff(spec, target, Some(source)) {
                held.push(id);
            }
            if self.node_refusal_epoch != epoch {
                let error = format!("Durbus {owner}: buff {} callback refused", buff.key);
                return match self.transport_clear(held) {
                    Ok(()) => Err(error),
                    Err(cleanup) => Err(format!("{error}; {cleanup}")),
                };
            }
        }
        Ok(held)
    }

    fn transport_clear(&mut self, ids: Vec<u32>) -> Result<(), String> {
        let mut error = None;
        for id in ids {
            if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|b| !b.finished)
            {
                let epoch = self.node_refusal_epoch;
                self.remove_buff(id, "durbus_owned_clear");
                if self.node_refusal_epoch != epoch {
                    error.get_or_insert("Durbus held buff finish callback refused".to_string());
                }
            }
        }
        error.map_or(Ok(()), Err)
    }

    pub(crate) fn enemy_transport_init(&mut self, owner: Uid) -> Result<(), String> {
        if let Some(error) = self.enemy_casting_transports.errors.get(&owner) {
            return Err(error.clone());
        }
        if self.enemy_casting_transports.initialized.contains(&owner) {
            return Ok(());
        }
        let result: Result<(), String> = (|| {
            let Some(template) = self
                .world
                .enemy
                .get(owner as usize)
                .and_then(|e| *e)
                .map(|e| e.template as usize)
            else {
                return Ok(());
            };
            if self
                .custom_profiles
                .enemy(&self.level.enemies[template].prefab)
                .is_some()
            {
                return Ok(());
            }
            let plans = crate::enemy_casting_transport::compile(&self.level.enemies[template])?;
            for plan in plans {
                self.enemy_transport_install(owner, Arc::new(plan))?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.enemy_casting_transports.initialized.insert(owner);
                Ok(())
            }
            Err(error) => {
                self.enemy_casting_transports
                    .errors
                    .insert(owner, error.clone());
                Err(error)
            }
        }
    }

    pub(crate) fn enemy_transport_install(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
    ) -> Result<(), String> {
        if !plan.enabled {
            return Ok(());
        }
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .ok_or("Durbus owner UID missing")?
        {
            return Err("Durbus cannot attach to a finished owner".into());
        }
        let key = (owner, plan.component_index);
        if self.enemy_casting_transports.transports.contains_key(&key) {
            return Ok(());
        }
        self.enemy_casting_transports.transports.insert(
            key,
            Transport {
                plan: plan.clone(),
                cargo: vec![],
                carry: vec![],
                passive: vec![],
                fall: None,
                stopped: false,
                search_enabled: true,
                marked: Default::default(),
            },
        );
        let held = self.transport_add(owner, owner, owner, &plan.passive)?;
        if let Some(state) = self.enemy_casting_transports.transports.get_mut(&key) {
            state.passive = held;
        } else {
            self.transport_clear(held)?;
        }
        Ok(())
    }

    fn transport_pickup(&mut self, owner: Uid, index: usize, passenger: Uid) -> Result<(), String> {
        if self.enemy_transport_is_passenger(passenger) {
            return Ok(());
        }
        let plan = self
            .enemy_casting_transports
            .transports
            .get(&(owner, index))
            .ok_or("Durbus pickup owner state missing")?
            .plan
            .clone();
        let epoch = self.node_refusal_epoch;
        self.interrupt_cast(passenger);
        if self.node_refusal_epoch != epoch {
            return Err("Durbus passenger cast interruption refused".into());
        }
        self.release_block(passenger);
        let mut hidden = BuffSpec::simple(
            "literal_durbus_passenger",
            SourceKind::Abnormal,
            None,
            vec![],
        );
        hidden.override_key.clear();
        hidden.trigger_actions_known_empty = true;
        hidden.native_ability_events_empty = true;
        hidden.abnormal = crate::buff::ABN_TARGET_FREE
            | crate::buff::ABN_ALLY_TARGET_FREE
            | crate::buff::ABN_BLOCK_FREE
            | crate::buff::ABN_INVINCIBLE
            | crate::buff::ABN_UNBALANCE_IMMUNE;
        hidden.native_abnormal_flags = Ok((1 << 2) | (1 << 15) | (1 << 3) | (1 << 5) | (1 << 8));
        let hidden = self.buffs.register(hidden);
        let id = self
            .add_buff(hidden, passenger, Some(owner))
            .ok_or("Durbus passenger hidden Buff was rejected")?;
        let cargo = Passenger {
            uid: passenger,
            prior_host: self.world.host[passenger as usize],
            prior_disappeared: self.world.disappeared[passenger as usize],
            prior_mover: self.world.mover[passenger as usize],
            prior_pos: self.world.pos[passenger as usize],
            hidden: id,
        };
        self.enemy_casting_transports
            .passengers
            .insert(passenger, (owner, index));
        self.world.host[passenger as usize] = Some(owner);
        self.casting_before_disappear(passenger);
        self.world.disappeared[passenger as usize] = true;
        self.world.pos[passenger as usize] = self.world.pos[owner as usize];
        if let Some(steer) = self.world.steer[passenger as usize].as_mut() {
            steer.pos = crate::steering::V2 {
                x: self.world.pos[owner as usize].0.to_f64() as f32,
                y: self.world.pos[owner as usize].1.to_f64() as f32,
            };
            steer.velocity = crate::steering::V2::ZERO;
        }
        let count = if let Some(state) = self
            .enemy_casting_transports
            .transports
            .get_mut(&(owner, index))
        {
            state.cargo.push(cargo);
            state.cargo.len()
        } else {
            return Err("Durbus pickup state retired".into());
        };
        // [STUB DurbusAbility] Every passenger applies the authored carry
        // payload (e.g. one movement penalty stack per occupied seat).
        self.transport_count(owner, &plan, count);
        {
            let source = if plan.carry_source_passenger {
                passenger
            } else {
                owner
            };
            let previous = self
                .enemy_casting_held
                .last_ability
                .insert(owner, plan.alias.clone());
            let result = self.transport_add(owner, owner, source, &plan.carry);
            if let Some(previous) = previous {
                self.enemy_casting_held.last_ability.insert(owner, previous);
            } else {
                self.enemy_casting_held.last_ability.remove(&owner);
            }
            let held = result?;
            if let Some(state) = self
                .enemy_casting_transports
                .transports
                .get_mut(&(owner, index))
            {
                state.carry.extend(held);
            } else {
                self.transport_clear(held)?;
            }
        }
        // Bus searches passively. It does not invent a casting/STUN interval;
        // the co-located animated FallDawn owns those actual cast callbacks.
        Ok(())
    }

    fn transport_count(&mut self, owner: Uid, plan: &Plan, count: usize) {
        if plan.assign_count {
            self.enemy_casting_bridge
                .ability
                .insert((owner, plan.alias.clone(), "cnt".into()), count as f64);
        }
    }

    fn transport_fall_event(&mut self, owner: Uid, plan: &Plan, event: u8) -> Result<(), String> {
        let Some(fall) = &plan.fall else {
            return Err("Durbus animated drop action missing".into());
        };
        if event == 2 || event == 3 {
            let epoch = self.node_refusal_epoch;
            self.enemy_during_event(owner, &plan.path, event);
            if self.node_refusal_epoch != epoch {
                return Err("Durbus FallDawn During callback refused".into());
            }
        }
        for (on, buffs) in &fall.events {
            if *on == event {
                self.transport_add(owner, owner, owner, buffs)?;
            }
        }
        if event == 4 {
            self.transport_add(owner, owner, owner, &fall.active)?;
            let epoch = self.node_refusal_epoch;
            self.run_list(
                &Ctx {
                    source: Some(owner),
                    target: Some(owner),
                    ..Default::default()
                },
                &fall.actions,
            );
            if self.node_refusal_epoch != epoch {
                return Err("Durbus FallDawn action callback refused".into());
            }
        }
        Ok(())
    }

    pub(crate) fn enemy_transport_trigger(
        &mut self,
        owner: Uid,
        alias: &str,
    ) -> Option<Result<bool, String>> {
        let key = self
            .enemy_casting_transports
            .transports
            .iter()
            .find(|((unit, _), state)| {
                *unit == owner
                    && state
                        .plan
                        .fall
                        .as_ref()
                        .is_some_and(|fall| fall.alias == alias)
            })
            .map(|(key, _)| *key)?;
        let state = self.enemy_casting_transports.transports.get(&key)?;
        if state.stopped || state.fall.is_some() || !self.world.alive[owner as usize] {
            return Some(Ok(false));
        }
        let plan = state.plan.clone();
        let fall = plan.fall.as_ref().unwrap();
        // Use the asset's C_Stun duration/OnAttack event. Missing animation
        // and text duration remain an explicit failure, never a one-tick cast.
        let Some(duration) = fall.duration else {
            return Some(Err("Durbus FallDawn animation/text duration missing".into()));
        };
        let duration = duration.max(Fp::ZERO);
        let spell = fall.spell.unwrap_or(duration).max(Fp::ZERO).min(duration);
        self.enemy_casting_transports
            .transports
            .get_mut(&key)
            .unwrap()
            .fall = Some(FallCast {
            spell_at: self.play_time + spell,
            end_at: self.play_time + duration,
            spelled: false,
        });
        let epoch = self.node_refusal_epoch;
        self.interrupt_cast(owner);
        if self.node_refusal_epoch != epoch {
            return Some(Err(
                "Durbus FallDawn previous cast interruption refused".into()
            ));
        }
        Some(self.transport_fall_event(owner, &plan, 2).map(|_| true))
    }

    pub(crate) fn enemy_transport_release(
        &mut self,
        owner: Uid,
        alias: Option<&str>,
        last_only: bool,
    ) -> Result<bool, String> {
        self.transport_release_selected(owner, alias, last_only, false)
    }
    fn transport_release_selected(
        &mut self,
        owner: Uid,
        alias: Option<&str>,
        last_only: bool,
        marked_only: bool,
    ) -> Result<bool, String> {
        let keys = self
            .enemy_casting_transports
            .transports
            .iter()
            .filter(|((unit, _), state)| {
                *unit == owner && alias.is_none_or(|name| name == state.plan.alias)
            })
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        let found = !keys.is_empty();
        if !found && alias.is_some() {
            return Err(format!(
                "Durbus release ability {} missing on {owner}",
                alias.unwrap()
            ));
        }
        for key in keys {
            let route = self.world.mover[owner as usize];
            if self.enemy_casting_transports.transports[&key]
                .plan
                .use_host_route
                && !self.enemy_casting_transports.transports[&key]
                    .plan
                    .nearest_endpoint
                && self.enemy_casting_transports.transports[&key]
                    .plan
                    .branch_route
                    .is_none()
                && route.is_none()
                && !self.enemy_casting_transports.transports[&key]
                    .cargo
                    .is_empty()
            {
                return Err("Durbus release host route snapshot missing".into());
            }
            let (plan, cargo, carry, remaining_count) = {
                let state = self
                    .enemy_casting_transports
                    .transports
                    .get_mut(&key)
                    .unwrap();
                let mut cargo = Vec::new();
                for n in (0..state.cargo.len()).rev() {
                    if !marked_only || state.marked.contains(&state.cargo[n].uid) {
                        let p = state.cargo.remove(n);
                        state.marked.remove(&p.uid);
                        cargo.push(p);
                        if last_only {
                            break;
                        }
                    }
                }
                let carry = if state.cargo.is_empty() {
                    std::mem::take(&mut state.carry)
                } else {
                    vec![]
                };
                (state.plan.clone(), cargo, carry, state.cargo.len())
            };
            self.transport_clear(carry)?;
            if cargo.is_empty() {
                continue;
            }
            self.enemy_casting_transports.releases.push(Release {
                owner,
                index: key.1,
                at: self.play_time + plan.release_delay,
                pos: self.world.pos[owner as usize],
                route,
                plan: plan.clone(),
                passengers: cargo,
                remaining_count,
            });
            if self.world.alive[owner as usize]
                && plan.carry_mode.is_some_and(|m| {
                    self.world.comp[owner as usize]
                        .as_ref()
                        .is_some_and(|s| s.mode == m)
                })
            {
                if let Some(mode) = plan.search_modes.as_ref().and_then(|m| m.first()) {
                    let epoch = self.node_refusal_epoch;
                    self.comp_switch_mode(owner, *mode, "durbus_empty");
                    if self.node_refusal_epoch != epoch {
                        return Err("Durbus empty mode switch refused".into());
                    }
                }
            }
        }
        Ok(found)
    }

    pub(crate) fn run_transport_op(&mut self, cx: &Ctx, op: &ReleaseOp) -> bool {
        let Some(owner) = self.node_role(cx, op.owner) else {
            return false;
        };
        match self.transport_release_selected(
            owner,
            Some(&op.ability),
            op.last_only,
            op.marked_only,
        ) {
            Ok(value) => value,
            Err(error) => {
                self.refuse(crate::backend::Mech::Component, error);
                false
            }
        }
    }

    pub(crate) fn run_transport_check(
        &mut self,
        cx: &Ctx,
        op: &crate::enemy_casting_transport::CheckOp,
    ) -> bool {
        let Some(owner) = self.node_role(cx, op.owner) else {
            return false;
        };
        let Some((_, state)) = self
            .enemy_casting_transports
            .transports
            .iter_mut()
            .find(|((unit, _), s)| *unit == owner && s.plan.alias == op.ability)
        else {
            self.refuse(
                crate::backend::Mech::Component,
                format!("Durbus check ability {} missing", op.ability),
            );
            return false;
        };
        if op.mark {
            state.marked.extend(state.cargo.iter().map(|p| p.uid));
        }
        if let Some(enabled) = op.search {
            state.search_enabled = enabled;
        }
        !state.cargo.is_empty()
    }

    fn transport_appear(&mut self, release: Release) -> Result<(), String> {
        let total = release.passengers.len();
        for (released_index, passenger) in release.passengers.into_iter().enumerate() {
            if self.enemy_casting_transports.passengers.get(&passenger.uid)
                != Some(&(release.owner, release.index))
            {
                continue;
            }
            let unit = passenger.uid as usize;
            if !self.world.alive[unit] {
                self.world.host[unit] = passenger.prior_host;
                self.world.disappeared[unit] = passenger.prior_disappeared;
                self.transport_clear(vec![passenger.hidden])?;
                self.enemy_casting_transports
                    .passengers
                    .remove(&passenger.uid);
                continue;
            }
            let mut pos = if release.plan.appear_center {
                crate::route::centre(World::cell_of(release.pos))
            } else {
                release.pos
            };
            if !release.plan.appear_center && release.plan.random_offset > Fp::ZERO {
                let bound = release.plan.random_offset.to_f64() as f32;
                let offset = self
                    .map_random_offset((bound, bound))
                    .ok_or("Durbus release random offset unavailable")?;
                pos.0 += offset.0;
                pos.1 += offset.1;
            }
            let origin = if release.plan.set_host_pos {
                release.pos
            } else {
                passenger.prior_pos
            };
            let route = self.transport_release_route(&release.plan, passenger.uid, origin, pos)?;
            // Resolve required route inputs before removing passenger ownership.
            if !passenger.prior_disappeared {
                let epoch = self.node_refusal_epoch;
                self.casting_before_appear(passenger.uid);
                if self.node_refusal_epoch != epoch {
                    return Err("Durbus passenger before-appear callback refused".into());
                }
            }
            self.world.host[unit] = passenger.prior_host;
            self.world.disappeared[unit] = passenger.prior_disappeared;
            self.transport_clear(vec![passenger.hidden])?;
            self.enemy_casting_transports
                .passengers
                .remove(&passenger.uid);
            self.world.pos[unit] = pos;
            self.world.mover[unit] = if let Some(route) = route {
                Some(route)
            } else if release.plan.use_host_route {
                release.route
            } else {
                passenger.prior_mover
            };
            if let Some(mover) = self.world.mover[unit].as_mut() {
                mover.wait_until = None;
                mover.speed_per_tick = self.world.attrs[unit]
                    .get(crate::attributes::Attr::MoveSpeed)
                    .mul(self.level.options.move_multiplier)
                    .mul(self.dt);
            }
            if self.world.mover[unit].is_some() && (route.is_some() || release.plan.use_host_route)
            {
                // A reassigned cursor owns its own visited/cache state.
                self.world.native_cursor[unit] = Some(crate::route::CursorState::new(
                    self.level.width,
                    self.level.height,
                    crate::steering::V2 {
                        x: origin.0.as_f32(),
                        y: origin.1.as_f32(),
                    },
                ));
            }
            if let Some(steer) = self.world.steer[unit].as_mut() {
                steer.pos = crate::steering::V2 {
                    x: pos.0.to_f64() as f32,
                    y: pos.1.to_f64() as f32,
                };
                steer.velocity = crate::steering::V2::ZERO;
                steer.avoid = crate::steering::V2::ZERO;
            }
            self.state_set(passenger.uid, crate::enemy_sm::MOVE);
            self.tile_sync_unit(passenger.uid);
            let count = release.remaining_count + total - released_index - 1;
            self.transport_count(release.owner, &release.plan, count);
            let previous = self
                .enemy_casting_held
                .last_ability
                .insert(passenger.uid, release.plan.alias.clone());
            // Released payload executes on the passenger, with owner source.
            if release.plan.assign_count {
                self.enemy_casting_bridge.ability.insert(
                    (passenger.uid, release.plan.alias.clone(), "cnt".into()),
                    count as f64,
                );
            }
            let result = self.transport_add(
                release.owner,
                passenger.uid,
                release.owner,
                &release.plan.released,
            );
            if let Some(previous) = previous {
                self.enemy_casting_held
                    .last_ability
                    .insert(passenger.uid, previous);
            } else {
                self.enemy_casting_held.last_ability.remove(&passenger.uid);
            }
            result?;
        }
        Ok(())
    }

    /// [STUB DurbusAbility] Select a real endpoint or an authored branch
    /// route, then use the ordinary route compiler for the existing UID.
    fn transport_release_route(
        &mut self,
        plan: &Plan,
        passenger: Uid,
        origin: (Fp, Fp),
        release_pos: (Fp, Fp),
    ) -> Result<Option<crate::world::Mover>, String> {
        let mut route = if plan.nearest_endpoint {
            let end = self
                .level
                .routes
                .iter()
                .flatten()
                .map(|r| r.end)
                .min_by_key(|&c| crate::route::distance(release_pos, crate::route::centre(c)))
                .ok_or("Durbus nearest endpoint missing")?;
            crate::data::Route {
                motion_mode: i64::from(self.changeable_motion_mode(passenger)),
                start: World::cell_of(origin),
                end,
                checkpoints: vec![],
                allow_diagonal: true,
                visit_every_tile_center: false,
                visit_every_node_center: false,
                visit_every_check_point: true,
                spawn_offset: (Fp::ZERO, Fp::ZERO),
                spawn_random_range: (Fp::ZERO, Fp::ZERO),
            }
        } else if let Some((branch, phase)) = &plan.branch_route {
            let actions = self.level.branches[branch]["phases"]
                .get(*phase)
                .and_then(|p| p["actions"].as_array())
                .ok_or("Durbus branch phase missing")?;
            let index = actions
                .iter()
                .find(|a| a["actionType"].as_i64() == Some(0))
                .and_then(|a| a["routeIndex"].as_u64())
                .ok_or("Durbus branch enemy route missing")? as usize;
            let raw = self
                .level
                .extra_routes
                .get(index)
                .ok_or("Durbus branch extra route missing")?;
            crate::branch_runtime::decode_route(raw)?
        } else {
            return Ok(None);
        };
        route.start = World::cell_of(origin);
        let compiled = crate::route::compile_with(
            &self.level,
            &route,
            crate::route::CompileOpts {
                teleport: true,
                hole_route: true,
                native_route: true,
                native_flying: true,
                native_no_grid: true,
                native_checkpoint: true,
                native_appear_turns: true,
                native_final_distance: true,
                native_tile_cost: true,
                native_tile_obstacle: true,
            },
        )?;
        if !compiled.refusals.is_empty() {
            return Err(format!(
                "Durbus passenger route refused: {:?}",
                compiled.refusals
            ));
        }
        let index = self.plans.len();
        let index = u16::try_from(index).map_err(|_| "Durbus passenger route index overflow")?;
        self.level.routes.push(Some(route));
        self.plans.push(Some(compiled));
        self.plan_refusals_done.push(false);
        Ok(Some(crate::world::Mover {
            plan: index,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ZERO,
            fragment_start: self.play_time,
            wave_start: self.play_time,
        }))
    }

    /// Called on the ordinary owner finish path after its reason is known.
    /// The global tick retains the delayed release even after the host leaves.
    pub(crate) fn enemy_transport_finish(&mut self, owner: Uid) -> Result<(), String> {
        let keys = self
            .enemy_casting_transports
            .transports
            .keys()
            .filter(|(unit, _)| *unit == owner)
            .copied()
            .collect::<Vec<_>>();
        self.enemy_casting_transports.errors.remove(&owner);
        self.enemy_transport_release(owner, None, false)?;
        for key in keys {
            let (plan, fall, passive) =
                if let Some(state) = self.enemy_casting_transports.transports.get_mut(&key) {
                    state.stopped = true;
                    (
                        state.plan.clone(),
                        state.fall.take().is_some(),
                        std::mem::take(&mut state.passive),
                    )
                } else {
                    continue;
                };
            if fall {
                self.transport_fall_event(owner, &plan, 3)?;
            }
            self.transport_clear(passive)?;
        }
        Ok(())
    }

    /// Ordinary ability detach releases only this transport's passengers and
    /// held Buff UIDs. The separate animated action observes its own flag.
    pub(crate) fn enemy_transport_detach(
        &mut self,
        owner: Uid,
        alias: &str,
    ) -> Result<bool, String> {
        let keys = self
            .enemy_casting_transports
            .transports
            .iter()
            .filter(|((unit, _), state)| *unit == owner && state.plan.alias == alias)
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        if keys.is_empty() {
            return Ok(false);
        }
        self.enemy_transport_release(owner, Some(alias), false)?;
        for key in keys {
            let (plan, passive, interrupt) = {
                let state = self
                    .enemy_casting_transports
                    .transports
                    .get_mut(&key)
                    .unwrap();
                state.stopped = true;
                (
                    state.plan.clone(),
                    std::mem::take(&mut state.passive),
                    state.plan.interrupt_on_detach && state.fall.take().is_some(),
                )
            };
            if interrupt {
                self.transport_fall_event(owner, &plan, 3)?;
            }
            self.transport_clear(passive)?;
        }
        Ok(true)
    }

    pub(crate) fn enemy_transport_tick(&mut self) -> Result<(), String> {
        let mut pending = std::mem::take(&mut self.enemy_casting_transports.releases).into_iter();
        while let Some(release) = pending.next() {
            if self.play_time >= release.at {
                if let Err(error) = self.transport_appear(release.clone()) {
                    self.enemy_casting_transports.releases.push(release);
                    self.enemy_casting_transports.releases.extend(pending);
                    return Err(error);
                }
            } else {
                self.enemy_casting_transports.releases.push(release);
            }
        }
        let keys = self
            .enemy_casting_transports
            .transports
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for key in keys {
            let Some(state) = self.enemy_casting_transports.transports.get(&key) else {
                continue;
            };
            if state.stopped && state.fall.is_none() {
                continue;
            }
            let owner = key.0;
            let plan = state.plan.clone();
            if !self.world.alive[owner as usize] {
                self.enemy_transport_finish(owner)?;
                continue;
            }
            if let Some(cast) = state.fall.clone() {
                if !cast.spelled && self.play_time >= cast.spell_at {
                    self.enemy_casting_transports
                        .transports
                        .get_mut(&key)
                        .unwrap()
                        .fall
                        .as_mut()
                        .unwrap()
                        .spelled = true;
                    self.transport_fall_event(owner, &plan, 4)?;
                    self.transport_fall_event(owner, &plan, 5)?;
                }
                if self.play_time >= cast.end_at {
                    if let Some(state) = self.enemy_casting_transports.transports.get_mut(&key) {
                        state.fall = None;
                    }
                    self.transport_fall_event(owner, &plan, 3)?;
                }
                continue;
            }
            let cargo = self.enemy_casting_transports.transports[&key].cargo.clone();
            for passenger in &cargo {
                if !self.world.alive[passenger.uid as usize]
                    || !self.transport_validate(owner, passenger.uid, &plan.validator)
                {
                    if let Some(fall) = &plan.fall {
                        if let Some(result) = self.enemy_transport_trigger(owner, &fall.alias) {
                            result?;
                        }
                    } else {
                        self.enemy_transport_release(owner, Some(&plan.alias), false)?;
                    }
                    break;
                }
                self.world.pos[passenger.uid as usize] = self.world.pos[owner as usize];
                if let Some(steer) = self.world.steer[passenger.uid as usize].as_mut() {
                    steer.pos = crate::steering::V2 {
                        x: self.world.pos[owner as usize].0.to_f64() as f32,
                        y: self.world.pos[owner as usize].1.to_f64() as f32,
                    };
                    steer.velocity = crate::steering::V2::ZERO;
                }
                self.tile_sync_unit(passenger.uid);
            }
            let state = &self.enemy_casting_transports.transports[&key];
            if state.fall.is_some()
                || !state.search_enabled
                || state.cargo.len() >= plan.max_count
                || self
                    .enemy_casting_transports
                    .releases
                    .iter()
                    .any(|r| r.owner == owner && r.index == key.1)
            {
                continue;
            }
            if plan.search_modes.as_ref().is_some_and(|modes| {
                self.world.comp[owner as usize]
                    .as_ref()
                    .is_none_or(|state| !modes.contains(&state.mode))
            }) {
                continue;
            }
            let candidates = self.find_selector_targets_rng(owner, owner, &plan.selector, &[])?;
            for passenger in candidates {
                if self.enemy_casting_transports.transports[&key].cargo.len() >= plan.max_count {
                    break;
                }
                if passenger == owner
                    || self.enemy_transport_is_passenger(passenger)
                    || !self.world.alive[passenger as usize]
                    || self.world.disappeared[passenger as usize]
                    || (plan.ignore_host && self.world.host[owner as usize] == Some(passenger))
                    || self
                        .enemy_casting_transports
                        .transports
                        .iter()
                        .any(|((unit, _), state)| *unit == passenger && !state.cargo.is_empty())
                    || !self.transport_validate(owner, passenger, &plan.validator)
                {
                    continue;
                }
                self.transport_pickup(owner, key.1, passenger)?;
            }
        }
        let pending = self
            .enemy_casting_transports
            .releases
            .iter()
            .map(|release| (release.owner, release.index))
            .collect::<std::collections::BTreeSet<_>>();
        self.enemy_casting_transports
            .transports
            .retain(|key, state| {
                !state.stopped
                    || state.fall.is_some()
                    || !state.cargo.is_empty()
                    || pending.contains(key)
            });
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
        world::{EnemyComp, Mover},
    };

    fn attrs() -> AttrSet {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        raw[Attr::MoveSpeed.idx()] = Fp::ONE;
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        AttrSet::new(raw)
    }
    fn field() -> (Battle<NullSink>, Uid, Uid, Arc<Plan>) {
        field_template(crate::enemy_casting_transport::tests::template())
    }
    fn field_template(
        mut t: crate::data::EnemyTemplate,
    ) -> (Battle<NullSink>, Uid, Uid, Arc<Plan>) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        t.comp = crate::component::compile(&t, &|_| true);
        let plan = Arc::new(
            crate::enemy_casting_transport::compile(&t)
                .unwrap()
                .remove(0),
        );
        b.level.enemies[0] = t;
        // Replacing the template also replaces its component layout. Build
        // that template's ordinary spec table before comp_on_spawn attaches.
        b.register_comp_specs();
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::from_int(2), Fp::ONE), attrs());
        let passenger = b
            .world
            .spawn(Side::Enemy, 1, (Fp::from_data(2.25), Fp::ONE), attrs());
        b.buffs.ensure_owner(passenger);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.comp_on_spawn(owner);
        let route = Mover {
            plan: 0,
            step: 2,
            wait_until: None,
            speed_per_tick: b.dt,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        };
        b.world.mover[owner as usize] = Some(route);
        b.world.mover[passenger as usize] = Some(Mover { step: 0, ..route });
        b.enemy_transport_install(owner, plan.clone()).unwrap();
        (b, owner, passenger, plan)
    }
    fn mark(b: &mut Battle<NullSink>, unit: Uid, key: &str) -> u32 {
        let mut spec = BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]);
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        let id = b.buffs.register(spec);
        b.add_buff(id, unit, Some(unit)).unwrap()
    }

    #[test]
    // TEXT DurbusAbility enemy_tplamb_die + !cripple "与风情街‘操盘手’一起‘叠叠乐’，组合后可以进行远程攻击"
    fn native_selector_and_validators_load_one_real_uid_and_carry_buff_switches_mode() {
        let (mut b, owner, passenger, plan) = field();
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(passenger));
        mark(&mut b, passenger, "enemy_tplamb_die");
        let cripple = mark(&mut b, passenger, "cripple");
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(passenger));
        b.remove_buff(cripple, "text_clear_cripple");
        b.enemy_transport_tick().unwrap();
        assert!(b.enemy_transport_is_passenger(passenger));
        assert!(b.world.disappeared[passenger as usize]);
        assert_eq!(b.world.host[passenger as usize], Some(owner));
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 1);
        // The ordinary instant-buff callback may flush its live holder list.
        // BuffStore retains the actual finished instance and its true source.
        let receipt = b
            .buffs
            .insts
            .iter()
            .find(|receipt| {
                receipt.owner == owner
                    && receipt.source == Some(owner)
                    && b.buffs.specs[receipt.spec as usize].key == "enemy_fyshp_mark"
            })
            .expect("ordinary AddBuff must leave its original mode-switch receipt");
        assert_eq!(b.buffs.specs[receipt.spec as usize].key, "enemy_fyshp_mark");
        assert_eq!(
            receipt.source,
            Some(owner),
            "_passengerAsCarryBuffSource is authored false"
        );
        assert!(
            receipt.finished,
            "the mode-switch mark is authored IMMEDIATELY, not a permanent buff"
        );
        assert_eq!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
        let another = b
            .world
            .spawn(Side::Enemy, 1, b.world.pos[owner as usize], attrs());
        mark(&mut b, another, "enemy_tplamb_die");
        b.world.pos[owner as usize].0 += Fp::ONE;
        b.enemy_transport_tick().unwrap();
        assert_eq!(b.world.pos[passenger as usize], b.world.pos[owner as usize]);
        assert!(!b.enemy_transport_is_passenger(another));
        assert_eq!(
            b.enemy_casting_transports.transports[&(owner, plan.component_index)]
                .cargo
                .len(),
            1
        );
        assert!(
            !b.enemy_transport_is_casting(owner),
            "own hidden flags do not invalidate the passenger"
        );
    }

    #[test]
    // TEXT DurbusAbility _delayToReleasePassengers=1 _useHostRoute=1 "叠叠乐" death/exit restores the exact passenger.
    fn finish_defers_one_second_then_restores_same_uid_on_host_route_and_keeps_foreign_buff() {
        for reason in [
            crate::world::finish::HP_ZERO,
            crate::world::finish::REACH_EXIT,
        ] {
            let (mut b, owner, passenger, plan) = field();
            mark(&mut b, passenger, "enemy_tplamb_die");
            let foreign = mark(&mut b, passenger, "text_other_owner");
            b.enemy_transport_tick().unwrap();
            let count = b.world.alive.len();
            let hidden = b.enemy_casting_transports.transports[&(owner, plan.component_index)]
                .cargo[0]
                .hidden;
            let pos = b.world.pos[owner as usize];
            b.world.finish_reason[owner as usize] = reason;
            b.world.alive[owner as usize] = false;
            b.enemy_transport_finish(owner).unwrap();
            b.play_time = Fp::from_data(0.999);
            b.enemy_transport_tick().unwrap();
            assert!(b.enemy_transport_is_passenger(passenger));
            b.play_time = Fp::ONE;
            b.enemy_transport_tick().unwrap();
            assert!(!b.enemy_transport_is_passenger(passenger));
            assert!(!b.world.disappeared[passenger as usize]);
            assert_eq!(b.world.host[passenger as usize], None);
            assert_eq!(b.world.pos[passenger as usize], pos);
            assert_eq!(b.world.mover[passenger as usize].unwrap().step, 2);
            assert!(b.buffs.insts[hidden as usize].finished);
            assert!(!b.buffs.insts[foreign as usize].finished);
            assert_eq!(b.world.alive.len(), count);
            assert!(!b.enemy_transport_has_pending());
        }
    }

    #[test]
    // TEXT BuffDuringCastingFixed enemy_fyshp_stun STUNNED=0 holds throughout the authored C_Stun one-second FallDawn.
    fn fall_alias_holds_stun_until_animation_event_then_ordinary_buff_releases_passenger() {
        let (mut b, owner, passenger, plan) = field();
        mark(&mut b, passenger, "enemy_tplamb_die");
        b.enemy_transport_tick().unwrap();
        assert!(b
            .enemy_transport_trigger(owner, "FallDawn")
            .unwrap()
            .unwrap());
        assert_ne!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
        let held = b
            .enemy_casting_held
            .instances
            .values()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        assert!(!held.is_empty());
        b.play_time = Fp::from_data(0.999);
        b.enemy_transport_tick().unwrap();
        assert!(b.enemy_transport_is_casting(owner));
        assert!(b.enemy_transport_is_passenger(passenger));
        b.play_time = Fp::ONE;
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_casting(owner));
        assert_eq!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
        assert!(held
            .into_iter()
            .all(|id| b.buffs.insts[id as usize].finished));
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 2);
        assert!(
            b.enemy_casting_transports.transports[&(owner, plan.component_index)]
                .cargo
                .is_empty()
        );
        assert!(b.enemy_transport_has_pending());
        b.play_time = Fp::from_int(2);
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(passenger));
    }

    #[test]
    // TEXT enemy_10159_mntrjn bus.move_speed "每载有一名乘客，移动速度下降一定比例"
    fn every_passenger_adds_one_penalty_and_last_or_all_release_peels_only_its_stack() {
        let t = crate::enemy_casting_transport::tests::original("enemy_10159_mntrjn");
        let (mut b, owner, first, plan) = field_template(t);
        let second = b
            .world
            .spawn(Side::Enemy, 1, b.world.pos[owner as usize], attrs());
        let n = b.world.len();
        b.transport_pickup(owner, plan.component_index, first)
            .unwrap();
        assert!((b.world.attrs[owner as usize].get(Attr::MoveSpeed).to_f64() - 0.8).abs() < 0.0001);
        b.transport_pickup(owner, plan.component_index, second)
            .unwrap();
        assert!((b.world.attrs[owner as usize].get(Attr::MoveSpeed).to_f64() - 0.6).abs() < 0.0001);
        b.enemy_transport_release(owner, Some("bus"), true).unwrap();
        b.enemy_transport_tick().unwrap();
        assert!(b.enemy_transport_is_passenger(first));
        assert!(!b.enemy_transport_is_passenger(second));
        assert!((b.world.attrs[owner as usize].get(Attr::MoveSpeed).to_f64() - 0.8).abs() < 0.0001);
        b.enemy_transport_detach(owner, "bus").unwrap();
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(first));
        assert_eq!(b.world.attrs[owner as usize].get(Attr::MoveSpeed), Fp::ONE);
        assert_eq!(b.world.len(), n);
    }

    #[test]
    // TEXT enemy_1263_durbus Bus.max_cnt "领袖以外的非机械敌人（最多3个），自身被击败时释放出乘客"
    fn capacity_and_real_enemy_rank_motion_and_machine_filters() {
        let t = crate::enemy_casting_transport::tests::original("enemy_1263_durbus");
        let (mut b, owner, first, plan) = field_template(t);
        let enemy = b.world.enemy[owner as usize].unwrap();
        b.world.enemy[first as usize] = Some(enemy);
        let mut candidates = vec![first];
        for _ in 0..5 {
            let p = b
                .world
                .spawn(Side::Enemy, 1, b.world.pos[owner as usize], attrs());
            b.world.enemy[p as usize] = Some(enemy);
            candidates.push(p);
        }
        b.world.unit_meta[candidates[4] as usize]
            .filter_tags
            .push("machine".into());
        b.world.enemy[candidates[5] as usize]
            .as_mut()
            .unwrap()
            .template = 1;
        let mut boss = b.level.enemies[0].clone();
        boss.level_type = 2;
        b.level.enemies.push(boss);
        b.enemy_transport_tick().unwrap();
        assert_eq!(
            b.enemy_casting_transports.transports[&(owner, plan.component_index)]
                .cargo
                .len(),
            3
        );
        assert!(!b.enemy_transport_is_passenger(candidates[4]));
        assert!(!b.enemy_transport_is_passenger(candidates[5]));
        let p = candidates
            .iter()
            .find(|&&p| b.enemy_transport_is_passenger(p))
            .copied()
            .unwrap();
        assert_ne!(
            b.world.abnormal[p as usize] & crate::buff::ABN_BLOCK_FREE,
            0
        );
        assert_ne!(
            b.world.abnormal[p as usize] & crate::buff::ABN_TARGET_FREE,
            0
        );
        b.world.alive[owner as usize] = false;
        b.enemy_transport_finish(owner).unwrap();
        b.enemy_transport_tick().unwrap();
        assert!(candidates
            .iter()
            .all(|&p| !b.enemy_transport_is_passenger(p)));
    }

    #[test]
    // TEXT DurbusAbility release "释放装载的乘客"; retain the passenger route, tile centre, exact delay and marked UID subset.
    fn own_route_tile_centre_and_marked_release_keep_unmarked_passengers_hidden() {
        let (mut b, owner, first, plan) = field();
        let mut cursor = crate::route::CursorState::new(
            b.level.width,
            b.level.height,
            crate::steering::V2 { x: 2., y: 1. },
        );
        cursor.visited[0] = true;
        b.world.native_cursor[first as usize] = Some(cursor);
        let mut p = (*plan).clone();
        p.appear_center = true;
        p.use_host_route = false;
        p.random_offset = Fp::ONE;
        p.fall = None;
        p.carry.clear();
        p.released.clear();
        p.assign_count = true;
        b.enemy_casting_transports
            .transports
            .get_mut(&(owner, plan.component_index))
            .unwrap()
            .plan = Arc::new(p);
        let second = b
            .world
            .spawn(Side::Enemy, 1, b.world.pos[owner as usize], attrs());
        b.transport_pickup(owner, plan.component_index, first)
            .unwrap();
        let check = crate::enemy_casting_transport::CheckOp {
            owner: crate::nodes::Role::Target,
            ability: plan.alias.clone(),
            mark: true,
            search: Some(false),
        };
        assert!(b.run_transport_check(
            &Ctx {
                target: Some(owner),
                ..Default::default()
            },
            &check
        ));
        b.transport_pickup(owner, plan.component_index, second)
            .unwrap();
        b.world.pos[owner as usize] = (Fp::from_data(3.2), Fp::from_data(1.2));
        b.transport_release_selected(owner, Some(&plan.alias), false, true)
            .unwrap();
        b.play_time = Fp::from_data(0.999);
        b.enemy_transport_tick().unwrap();
        assert!(b.enemy_transport_is_passenger(first));
        b.play_time = Fp::ONE;
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(first));
        assert!(b.enemy_transport_is_passenger(second));
        assert_eq!(b.world.pos[first as usize], (Fp::from_int(3), Fp::ONE));
        assert_eq!(b.world.mover[first as usize].unwrap().step, 0);
        assert!(
            b.world.native_cursor[first as usize]
                .as_ref()
                .unwrap()
                .visited[0],
            "a passenger keeping its own route also keeps its cursor history"
        );
        assert_eq!(
            b.casting_ability_value(owner, &plan.alias, "cnt"),
            Some(Fp::ONE)
        );
        assert!(
            !b.enemy_casting_transports.transports[&(owner, plan.component_index)].search_enabled
        );
    }

    #[test]
    // TEXT DurbusAbility _passengerToNearestEndPoint "释放出乘客" chooses the nearest real endpoint; a requested absent branch refuses without dropping UID ownership.
    fn nearest_and_branch_routes_compile_for_the_original_uid_and_missing_branch_keeps_it() {
        let (mut b, owner, passenger, plan) = field();
        let mut p = (*plan).clone();
        p.nearest_endpoint = true;
        p.release_delay = Fp::ZERO;
        p.carry.clear();
        p.released.clear();
        p.fall = None;
        p.random_offset = Fp::ZERO;
        let current = (*b.level.routes[0].as_ref().unwrap()).clone();
        let mut near = current.clone();
        near.end = crate::data::Cell { row: 1, col: 3 };
        b.level.routes.push(Some(near.clone()));
        b.plans.push(None);
        b.plan_refusals_done.push(false);
        b.enemy_casting_transports
            .transports
            .get_mut(&(owner, plan.component_index))
            .unwrap()
            .plan = Arc::new(p.clone());
        b.transport_pickup(owner, plan.component_index, passenger)
            .unwrap();
        b.enemy_transport_release(owner, Some(&plan.alias), false)
            .unwrap();
        b.enemy_transport_tick().unwrap();
        let mv = b.world.mover[passenger as usize].unwrap();
        assert_eq!(
            b.level.routes[mv.plan as usize].as_ref().unwrap().end,
            near.end
        );
        p.nearest_endpoint = false;
        p.branch_route = Some(("missing".into(), 0));
        b.enemy_casting_transports
            .transports
            .get_mut(&(owner, plan.component_index))
            .unwrap()
            .plan = Arc::new(p.clone());
        b.transport_pickup(owner, plan.component_index, passenger)
            .unwrap();
        b.enemy_transport_release(owner, Some(&plan.alias), false)
            .unwrap();
        assert!(b
            .enemy_transport_tick()
            .unwrap_err()
            .contains("branch phase missing"));
        assert!(b.enemy_transport_is_passenger(passenger));
        assert!(b.world.disappeared[passenger as usize]);
        b.level.branches = serde_json::json!({"missing":{"phases":[{"actions":[{"actionType":0,"routeIndex":0}]}]}});
        b.level.extra_routes = serde_json::json!([{"motionMode":0,"startPosition":{"row":1,"col":2},"endPosition":{"row":1,"col":3},
            "checkpoints":[],"allowDiagonalMove":true,"spawnOffset":{"x":0.,"y":0.},"spawnRandomRange":{"x":0.,"y":0.}}]);
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(passenger));
        let mv = b.world.mover[passenger as usize].unwrap();
        assert_eq!(
            b.level.routes[mv.plan as usize].as_ref().unwrap().end,
            near.end
        );
    }

    #[test]
    // TEXT enemy_10107_mjcdog_2 GetEnmey.duration "搬运一段时间后放下，期间占用阻挡数提升"
    fn carry_timer_increases_block_volume_then_releases_and_restores_it() {
        let t = crate::enemy_casting_transport::tests::original("enemy_10107_mjcdog_2");
        let (mut b, owner, passenger, plan) = field_template(t);
        let mut raw = b.world.attrs[owner as usize].raw;
        raw[Attr::BlockCnt.idx()] = Fp::from_int(2);
        b.world.attrs[owner as usize] = AttrSet::new(raw);
        let original = b.world.enemy[owner as usize].unwrap().block_cost;
        b.transport_pickup(owner, plan.component_index, passenger)
            .unwrap();
        assert!(b.enemy_transport_is_passenger(passenger));
        assert_eq!(
            b.world.enemy[owner as usize].unwrap().block_cost,
            original + 2
        );
        let id = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "enemy_mjcdog_enemy[block]"
            })
            .unwrap();
        assert_eq!(b.buffs.spec_of(id).life, Some(Fp::from_data(3.2)));
        assert!(
            !b.enemy_casting_transports.transports[&(owner, plan.component_index)].search_enabled
        );
        b.dt = Fp::ONE;
        for _ in 0..3 {
            b.play_time += b.dt;
            b.tick_buffs(owner);
        }
        assert!(!b.buffs.insts[id as usize].finished);
        assert!(b.enemy_transport_is_passenger(passenger));
        b.dt = b.buffs.insts[id as usize].remaining.unwrap();
        assert!(b.dt > Fp::ZERO && b.dt < Fp::ONE);
        b.play_time += b.dt;
        b.tick_buffs(owner);
        assert!(b.buffs.insts[id as usize].finished);
        b.enemy_transport_tick().unwrap();
        assert!(!b.enemy_transport_is_passenger(passenger));
        assert_eq!(b.world.enemy[owner as usize].unwrap().block_cost, original);
        assert!(b.transport_has_buff(owner, "enemy_mjcdog_enemy[cooldown]", Some(owner)));
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT DurbusAbility _assignPassengerCountToBb "载有乘客时" binds the actual count and passenger source before ordinary carry/release Buff actions.
    fn passenger_count_reaches_buff_blackboard_before_start_and_release_callbacks() {
        let (mut b, owner, first, plan) = field();
        let mut p = (*plan).clone();
        p.assign_count = true;
        p.carry_source_passenger = true;
        p.fall = None;
        p.release_delay = Fp::ZERO;
        let mut buff = p.passive[0].clone();
        buff.key = "text_transport_count".into();
        buff.life = None;
        let mut graph=crate::nodes::compile("text_transport_count",&serde_json::json!({"eventToActions":{
            "ON_BUFF_START":[{"$type":"Torappu.Battle.Action.Nodes+AlwaysNext, Assembly-CSharp"}]}}),&|_|None,&|_|None).unwrap();
        graph.rt_keys = vec!["cnt".into()];
        graph.rt = vec![crate::nodes::RtInit {
            init: None,
            own: false,
        }];
        buff.graph = Some(Arc::new(graph));
        p.carry = vec![buff.clone()];
        p.released = vec![buff];
        b.enemy_casting_transports
            .transports
            .get_mut(&(owner, plan.component_index))
            .unwrap()
            .plan = Arc::new(p);
        b.transport_pickup(owner, plan.component_index, first)
            .unwrap();
        let id = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "text_transport_count"
            })
            .unwrap();
        assert_eq!(b.buffs.insts[id as usize].source, Some(first));
        assert_eq!(b.rt_bb[&id][0], Some(1.));
        b.enemy_transport_release(owner, Some(&plan.alias), false)
            .unwrap();
        b.enemy_transport_tick().unwrap();
        let id = b.buffs.by_owner[first as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "text_transport_count"
            })
            .unwrap();
        assert_eq!(b.buffs.insts[id as usize].source, Some(owner));
        assert_eq!(b.rt_bb[&id][0], Some(0.));
    }
}
