//! [STUB ProjectileToTileAbility/MultiProjectileToTileAbility/AttachListenerToTileAbility]
//! Real tile delivery, terrain lifetime, and listener ownership on the ordinary
//! damage/BuffStore paths. A tile is never represented by a sentinel entity.
use crate::{
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::{Cell, DamageType},
    enemy_casting_tile::{
        self as model, Balloon, BurnCell, Cast, Delivery, Listening, Lock, Plan, TileShot,
        TileTarget,
    },
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

fn selected_flight(from: (Fp, Fp), plan: &Plan, targets: &[TileTarget]) -> Fp {
    targets
        .iter()
        .flat_map(|t| {
            plan.deliveries.iter().filter_map(move |d| match d {
                Delivery::Impact { speed, life, .. } if *speed > Fp::ZERO => Some(
                    crate::route::distance(from, crate::route::centre(t.cell))
                        .div(*speed)
                        .min(*life),
                ),
                Delivery::Authored(p) if p.speed>Fp::ZERO => Some(crate::route::distance(from,crate::route::centre(t.cell)).div(p.speed)+p.first),
                _ => None,
            })
        })
        .max()
        .unwrap_or(Fp::ZERO)
}

impl<S: Sink> Battle<S> {
    fn casting_tile_set_bb(&mut self, cell: Cell, key: &str, value: f64) {
        let i = (cell.row * self.level.width + cell.col) as usize;
        if let Some(tile) = self.level.tiles.get_mut(i) {
            if let Some(entry) = tile.blackboard.iter_mut().find(|entry| entry.0 == key) {
                entry.1 = value;
            } else {
                tile.blackboard.push((key.into(), value, None));
            }
        }
    }
    fn casting_tile_sync_burn_markers(&mut self) -> Result<(), String> {
        let present = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&uid| {
                self.casting_tile_alive(uid)
                    && self.world.unit_meta[uid as usize].actual_character
                    && self
                        .enemy_casting_tiles
                        .burns
                        .iter()
                        .any(|b| b.cell == World::cell_of(self.world.pos[uid as usize]))
            })
            .collect::<BTreeSet<_>>();
        let spec = if let Some(spec) = self.enemy_casting_tiles.burn_marker_spec {
            spec
        } else {
            let mut spec =
                BuffSpec::simple("enemy_fthlgj[burn]", SourceKind::EnemyTalent, None, vec![]);
            spec.trigger_actions_known_empty = true;
            spec.native_ability_events_empty = true;
            let spec = self.buffs.register(spec);
            self.enemy_casting_tiles.burn_marker_spec = Some(spec);
            spec
        };
        let epoch = self.node_refusal_epoch;
        for (uid, id) in std::mem::take(&mut self.enemy_casting_tiles.burn_markers) {
            if present.contains(&uid)
                && self
                    .buffs
                    .insts
                    .get(id as usize)
                    .is_some_and(|b| !b.finished)
            {
                self.enemy_casting_tiles.burn_markers.insert(uid, id);
            } else if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|b| !b.finished)
            {
                self.remove_buff(id, "tile_burn_leave");
            }
        }
        for uid in present {
            if !self.enemy_casting_tiles.burn_markers.contains_key(&uid) {
                if let Some(id) = self.add_buff(spec, uid, None) {
                    self.enemy_casting_tiles.burn_markers.insert(uid, id);
                }
            }
        }
        if epoch != self.node_refusal_epoch {
            Err("tile burn marker refused".into())
        } else {
            Ok(())
        }
    }
    /// Act31SideAddAreaPollute's real per-cell counter. Its empty initial map
    /// is a zero-initialized counter, not a substituted blackboard default.
    pub(crate) fn enemy_casting_tile_add_pollution(
        &mut self,
        cell: Cell,
        radius: Fp,
        amount: i32,
        need_check_tile: bool,
    ) -> Result<bool, String> {
        if !self.casting_tile_valid_cell(cell) || radius < Fp::ZERO {
            return Ok(false);
        }
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let c = Cell { row, col };
                if (!need_check_tile || self.level.tile(c).is_some_and(|t| t.height_type == 0))
                    && crate::route::distance(crate::route::centre(c), crate::route::centre(cell))
                        <= radius
                {
                    let value = self
                        .enemy_casting_tiles
                        .pollution
                        .entry((row, col))
                        .or_default();
                    *value = (*value + amount).clamp(0, 100);
                }
            }
        }
        Ok(true)
    }
    pub(crate) fn enemy_casting_tile_pollution(&self, cell: Cell) -> i32 {
        self.enemy_casting_tiles
            .pollution
            .get(&(cell.row, cell.col))
            .copied()
            .unwrap_or(0)
    }
    fn casting_tile_alive(&self, u: Uid) -> bool {
        self.world.alive.get(u as usize).copied().unwrap_or(false)
    }
    fn casting_tile_valid_cell(&self, c: Cell) -> bool {
        self.level.tile(c).is_some()
    }
    fn casting_tile_units(&self, owner: Uid, cell: Cell, motion: i64) -> Vec<Uid> {
        let filter = crate::component::TargetFilter {
            same_side: false,
            side_any: false,
            motion,
            category: 1,
            tf: false,
            atf: false,
         selective: None, };
        self.world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                self.casting_tile_alive(u)
                    && self.passes(owner, u, filter)
                    && World::cell_of(self.world.pos[u as usize]) == cell
            })
            .collect()
    }
    /// Parent may pass a real selected unit or an explicitly selected empty
    /// cell. The latter remains a valid endpoint for terrain payloads.
    pub(crate) fn enemy_casting_tile_targets(
        &mut self,
        owner: Uid,
        plan: &Plan,
        input: &[Uid],
    ) -> Result<Vec<TileTarget>, String> {
        let s = &plan.selector;
        if s.reference.ends_with("#SmdeerTileSelector") {return self.attack_payload_column_targets(owner,plan);}
        if !self.enemy_casting_tile_eligible(owner, plan) {
            return Ok(vec![]);
        }

        if s.self_tile {return Ok(vec![TileTarget{cell:World::cell_of(self.world.pos[owner as usize]),unit:Some(owner)}]);}
        if !s.root && matches!(s.filter_type,0|1|2|8|14|15|21|23|38|39|41) {
            // compile/compile_predefined already proved this component graph.
            // Reuse it for every owner kind, including predefined Characters.
            let p=plan.selector_prefab.as_ref();
            let (path,class)=s.reference.rsplit_once('#').ok_or("tile selector reference malformed")?;
            let raw=p.at(path).find(|c|c.class==class).ok_or("tile selector missing")?;
            let cells=self.tile_deployment_cells(owner,raw,p,true)?;
            return Ok(cells.into_iter().take(s.max).map(|cell|{
                let unit=if matches!(s.filter_type,2|8) {self.world.registered_units.iter().copied().find(|&u|self.casting_tile_alive(u)&&self.world.op[u as usize].is_some()&&World::cell_of(self.world.pos[u as usize])==cell&&(s.filter_type==2||raw.opts["_tileOrTokenIdListPreferred"].as_array().is_some_and(|ks|ks.iter().any(|k|k.as_str()==Some(&self.world.unit_meta[u as usize].id)))))}else{None};
                TileTarget{cell,unit}
            }).collect());
        }

        let mut candidates: Vec<_> = if input.is_empty() {
            self.world.registered_units.clone()
        } else {
            input.to_vec()
        };
        candidates.retain(|&u| {
            if !self.casting_tile_alive(u)
                || !self.passes(owner, u, s.filter)
                || !self.passes_masks(u, (s.profession, 0))
            {
                return false;
            }
            if s.camouflage && self.world.abnormal[u as usize] & crate::buff::ABN_CAMOUFLAGE != 0 {
                return false;
            }
            let cell = World::cell_of(self.world.pos[u as usize]);
            if self
                .level
                .tile(cell)
                .is_none_or(|t| s.height.is_some_and(|h| t.height_type != h))
            {
                return false;
            }
            if !s.buff_key.is_empty() {
                let has = self.buffs.contains_enabled(u, &s.buff_key, None);
                if has == s.exclude_buff {
                    return false;
                }
            }
            true
        });
        // Ground-first is authored postFilter71. Keep ordinary hatred order
        // inside each priority rather than sorting by position or entity ID.
        candidates.sort_by(|&a, &b| {
            let ground = |u| {
                if s.ground_first {
                    self.changeable_motion_mode(u) != 0
                } else {
                    false
                }
            };
            let blocker =
                |u| !s.prefer_blocker || self.world.blocker[u as usize].is_none_or(|b| b.used == 0);
            blocker(a)
                .cmp(&blocker(b))
                .then_with(|| ground(a).cmp(&ground(b)))
                .then_with(|| self.native_hatred(b).cmp(&self.native_hatred(a)))
        });
        if !s.root && !matches!(s.filter_type, 0 | 1 | 24 | 26) {
            return Err(format!(
                "TileSelector filterType {} unsupported",
                s.filter_type
            ));
        }
        // filter24 chooses an occupied character tile; filter26 the ground
        // character tile. Both retain the actual occupant as optional input.
        if !s.root && s.filter_type == 26 {
            candidates.retain(|&u| self.changeable_motion_mode(u) == 0);
        }
        if !s.root && s.camouflage && candidates.len() > 1 {
            let i = (self.rng.next_f64() * candidates.len() as f64) as usize;
            let len = candidates.len();
            candidates.swap(0, i.min(len - 1));
        }
        let mut out = vec![];
        for u in candidates {
            let cell = World::cell_of(self.world.pos[u as usize]);
            if !s.duplicates && out.iter().any(|x: &TileTarget| x.cell == cell) {
                continue;
            }
            out.push(TileTarget {
                cell,
                unit: Some(u),
            });
            if out.len() >= s.max {
                break;
            }
        }
        if s.max == 0 {
            out.clear();
        }
        Ok(out)
    }

    pub(crate) fn enemy_casting_tile_eligible(&self, owner: Uid, plan: &Plan) -> bool {
        plan.selector
            .owner_buffs
            .iter()
            .all(|key| self.buffs.contains_enabled(owner, key, None))
    }

    pub(crate) fn casting_tile_register(
        &mut self,
        owner: Uid,
        path: &str,
        buffs: &[crate::component::CBuff],
    ) -> Vec<u32> {
        let key = (owner, path.to_string());
        if let Some(ids) = self.enemy_casting_tiles.active_specs.get(&key) {
            return ids.clone();
        }
        let ids = buffs
            .iter()
            .map(|b| {
                let spec =
                    super::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                let id = self.buffs.register(spec);
                if !b.peek.is_empty() {
                    self.spec_peek.insert(id, b.peek.clone());
                }
                id
            })
            .collect::<Vec<_>>();
        self.has_programs = !self.programs.is_empty();
        self.enemy_casting_tiles
            .active_specs
            .insert(key, ids.clone());
        ids
    }
    fn casting_tile_marker(&mut self, owner: Uid, plan: &Plan) -> Result<u32, String> {
        let key = (owner, plan.path.clone());
        if let Some(id) = self.enemy_casting_tiles.marker_specs.get(&key) {
            return Ok(*id);
        }
        let listener = plan
            .listener
            .as_ref()
            .ok_or("tile marker without listener")?;
        let mut spec = super::components::spec_of(
            &listener.marker,
            SourceKind::EnemyTalent,
            &mut self.programs,
        );
        spec.override_key.clear();
        let id = self.buffs.register(spec);
        self.enemy_casting_tiles.marker_specs.insert(key, id);
        Ok(id)
    }

    /// Start is called at cast start, before any generic pre-delay. The Host
    /// owns its 7.2s lock delay / 4s first sweep and subsequent 4.2s waits.
    pub(crate) fn enemy_casting_tile_start(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
        targets: &[TileTarget],
    ) -> Result<Fp, String> {
        if !self.casting_tile_alive(owner) {
            return Err("tile cast source is not alive".into());
        }
        let key = (owner, plan.path.clone());
        if self.enemy_casting_tiles.listeners.contains_key(&key) {
            return Ok(plan.listener.as_ref().unwrap().duration);
        }
        self.enemy_casting_tile_end(owner, Some(&plan.path), true)?;
        let selected = if targets.is_empty() {
            self.enemy_casting_tile_targets(owner, &plan, &[])?
        } else {
            targets.to_vec()
        };
        for target in &selected {
            let tile = self
                .level
                .tile(target.cell)
                .ok_or("tile target outside map")?;
            if plan.selector.height.is_some_and(|h| h != tile.height_type) {
                return Err("tile target fails authored height condition".into());
            }
            if let Some(u) = target.unit {
                if !self.casting_tile_alive(u)
                    || World::cell_of(self.world.pos[u as usize]) != target.cell
                {
                    return Err("tile target unit/cell snapshot mismatch".into());
                }
            }
        }
        if let Some(l) = &plan.listener {
            let mut locks = vec![];
            for target in selected.into_iter().take(plan.selector.max) {
                if !plan.selector.duplicates && locks.iter().any(|x: &Lock| x.cell == target.cell) {
                    continue;
                }
                locks.push(Lock {
                    cell: target.cell,
                    original: target.unit,
                    attached: BTreeMap::new(),
                    visited: BTreeSet::new(),
                    extra: false,
                });
            }
            if !l.sub {
                self.enemy_casting_tiles.family_counts.insert(owner, 0);
            }
            *self
                .enemy_casting_tiles
                .family_counts
                .entry(owner)
                .or_default() += locks.len();
            let duration = l.duration;
            let mut cast = Listening {
                owner,
                plan: plan.clone(),
                start: self.play_time,
                end: self.play_time + duration,
                next: self.play_time + Fp::from_data(0.1),
                locks,
                sub_started: false,
            };
            self.casting_tile_listener_sync(&mut cast)?;
            self.enemy_casting_tiles.listeners.insert(key, cast);
            self.enemy_casting_tile_balloon_tick()?;
            return Ok(duration);
        }
        let launches=if plan.one_by_one{plan.launches.min(selected.len())}else{plan.launches};
        let duration = plan.launch_delay
            + plan
                .repeat_delta
                .mul(Fp::from_int(launches.saturating_sub(1) as i64));
        self.enemy_casting_tiles.casts.insert(
            key,
            Cast {
                owner,
                plan: plan.clone(),
                targets: selected,
                next_launch: self.play_time + plan.launch_delay,
                remaining: launches,
                index: 0,
            },
        );
        let flight = if plan.wait_projectile {
            selected_flight(
                self.world.pos[owner as usize],
                &plan,
                &self.enemy_casting_tiles.casts[&(owner, plan.path.clone())].targets,
            )
        } else {
            Fp::ZERO
        };
        Ok(duration + flight)
    }

    fn casting_tile_launch(
        &mut self,
        source: Uid,
        cell: Cell,
        selected_unit: Option<Uid>,
        plan: Arc<Plan>,
        delivery: &Delivery,
        now: Fp,
    ) -> Result<(), String> {
        if !self.casting_tile_valid_cell(cell) {
            return Err("tile projectile endpoint outside map".into());
        }
        self.enemy_casting_tiles.next_batch += 1;
        let batch = self.enemy_casting_tiles.next_batch;
        match delivery {
            Delivery::Column {speed,life,child} => {
                self.attack_payload_column_launch(source,cell,plan,batch,now,*speed,*life,child)?;
            }
            Delivery::ActionsOnly => {
                let epoch=self.node_refusal_epoch;
                self.run_list(&Ctx{source:Some(source),target:selected_unit,tile:Some(cell),..Default::default()},&plan.tile_actions);
                if self.node_refusal_epoch!=epoch{return Err("tile deployment payload refused".into())}
            }
            Delivery::Authored(p) => {
                let flight=if p.speed>Fp::ZERO{crate::route::distance(self.world.pos[source as usize],crate::route::centre(cell)).div(p.speed)}else{Fp::ZERO};
                self.enemy_casting_tiles.shots.push(TileShot{extra:p.extra.clone().map(crate::projectile_stop_buffs::State::new),trace:selected_unit,atk:self.world.stats[source as usize].atk,batch,source,cell,launched:now,arrives:now+flight+p.first,expires:p.life.map_or(Fp::from_raw(i64::MAX),|life|now+life),stop_source:p.stop_source,plan,delivery:delivery.clone()});
            }
            Delivery::Marker {life,stop_source} => {
                self.enemy_casting_tiles.shots.push(TileShot {extra:None,trace:selected_unit,atk:self.world.stats[source as usize].atk,batch,source,cell,launched:now,
                    arrives:now+*life,expires:now+*life,stop_source:*stop_source,plan,delivery:delivery.clone()});
            }
            Delivery::Impact {
                speed,
                life,
                stop_source,
                force_reach,
                ..
            } => {
                let mut flight = if *speed > Fp::ZERO {
                    crate::route::distance(
                        self.world.pos[source as usize],
                        crate::route::centre(cell),
                    )
                    .div(*speed)
                } else {
                    Fp::ZERO
                };
                if *force_reach {
                    flight = flight.min(*life);
                }
                self.enemy_casting_tiles.shots.push(TileShot {
                    extra:None,trace:selected_unit,
                    atk:self.world.stats[source as usize].atk,
                    batch,
                    source,
                    cell,
                    launched: now,
                    arrives: now + flight,
                    expires: now + *life,
                    stop_source: *stop_source,
                    plan,
                    delivery: delivery.clone(),
                });
            }
            Delivery::Sweep {
                speed,
                life,
                left_to_right,
                child,
            } => {
                if *speed <= Fp::ZERO {
                    return Err("tile sweep nonpositive speed".into());
                }
                // [STUB TargetTileLRFarthestMovement] The text's nearest
                // three rows are the target row and its two neighbours.
                // Child x-4 covers the three rows; do not expand the parent
                // to three rows again. One sweep hits each unit once.
                for row in cell.row..=cell.row {
                    if row < 0 || row >= self.level.height {
                        continue;
                    }
                    for step in 0..self.level.width {
                        let col = if *left_to_right {
                            step
                        } else {
                            self.level.width - 1 - step
                        };
                        let at = now + Fp::from_int(step as i64).div(*speed);
                        if at > now + *life {
                            continue;
                        }
                        let Delivery::Impact {
                            life: child_life,
                            stop_source,
                            ..
                        } = child.as_ref()
                        else {
                            return Err("nested tile sweep unsupported".into());
                        };
                        self.enemy_casting_tiles.shots.push(TileShot {
                            extra:None,trace:selected_unit,
                            atk:self.world.stats[source as usize].atk,
                            batch,
                            source,
                            cell: Cell { row, col },
                            launched: now,
                            arrives: at,
                            expires: at + *child_life,
                            stop_source: *stop_source,
                            plan: plan.clone(),
                            delivery: child.as_ref().clone(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn casting_tile_env_values(&self, key: &str) -> Result<(Fp, Fp, Fp), String> {
        let rune = self
            .level
            .global_env_runes
            .iter()
            .find(|r| crate::env_systems::rune_env_key(r).as_deref() == Ok(key))
            .ok_or_else(|| format!("tile mark environment rune {key} missing"))?;
        let get = |k: &str| {
            rune["blackboard"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["key"].as_str() == Some(k))
                .and_then(|e| e["value"].as_f64())
                .filter(|v| v.is_finite())
                .map(Fp::from_data)
                .ok_or_else(|| format!("tile mark {key} missing {k}"))
        };
        let interval = get("interval")?;
        if interval <= Fp::ZERO {
            return Err("tile environment interval must be positive".into());
        }
        Ok((interval, get("mag_damage_fixed")?, get("ep_damage_fixed")?))
    }
    fn casting_tile_impact(&mut self, shot: &TileShot) -> Result<(), String> {
        if matches!(shot.delivery, Delivery::Marker {..}) {return Ok(());}
        let Delivery::Impact {
            cross,
            burn,
            pollution,
            ..
        } = &shot.delivery
        else {
            return Err("unexpanded tile sweep".into());
        };
        let offsets = if let Some(b) = burn {
            b.range.clone()
        } else {
            model::offsets(*cross)
        };
        let cells: Vec<_> = offsets
            .iter()
            .map(|&(r, c)| Cell {
                row: shot.cell.row + r,
                col: shot.cell.col + c,
            })
            .filter(|&c| self.casting_tile_valid_cell(c))
            .collect();
        let env = burn
            .as_ref()
            .map(|b| self.casting_tile_env_values(&b.env))
            .transpose()?;
        let specs = self.casting_tile_register(shot.source, &shot.plan.path, &shot.plan.active);
        let epoch = self.node_refusal_epoch;
        // Original tile Context is valid with no character target. It runs
        // before enumerating current occupants at the actual arrival time.
        self.run_list(
            &Ctx {
                source: Some(shot.source),
                tile: Some(shot.cell),
                ..Default::default()
            },
            &shot.plan.tile_actions,
        );
        for cell in cells {
            for target in self.casting_tile_units(
                shot.source,
                cell,
                if burn.is_some() || pollution.is_some() {
                    1
                } else {
                    3
                },
            ) {
                if !self
                    .enemy_casting_tiles
                    .hit_batches
                    .entry(shot.batch)
                    .or_default()
                    .insert(target)
                {
                    continue;
                }
                let amount = shot.atk.mul(shot.plan.atk_scale);
                self.deal_damage(
                    shot.source,
                    target,
                    amount,
                    shot.plan.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                if shot.plan.ep_ratio > Fp::ZERO && self.casting_tile_alive(target) {
                    self.element_damage(shot.source, target, 3, shot.plan.ep_ratio);
                }
                for &spec in &specs {
                    if self.casting_tile_alive(target) {
                        self.add_buff(spec, target, Some(shot.source));
                    }
                }
            }
            if let (Some(b), Some((interval, damage, element))) = (burn, &env) {
                // Marks from overlapping splash cells refresh the same
                // environmental cell; they do not stack damage timers.
                if let Some(old) = self
                    .enemy_casting_tiles
                    .burns
                    .iter_mut()
                    .find(|x| x.cell == cell && x.env == b.env)
                {
                    old.end = old.end.max(shot.arrives + b.duration);
                } else {
                    self.enemy_casting_tiles.burns.push(BurnCell {
                        source: shot.source,
                        cell,
                        env: b.env.clone(),
                        end: shot.arrives + b.duration,
                        next: shot.arrives + *interval,
                        interval: *interval,
                        damage: *damage,
                        element: *element,
                    });
                }
                self.casting_tile_set_bb(cell, "enemy_fthlgj_burn", 1.);
            }
        }
        if let Some((radius, amount)) = pollution {
            for row in 0..self.level.height {
                for col in 0..self.level.width {
                    let cell = Cell { row, col };
                    if self.level.tile(cell).is_some_and(|t| t.height_type == 0)
                        && crate::route::distance(
                            crate::route::centre(cell),
                            crate::route::centre(shot.cell),
                        ) <= *radius
                    {
                        let value = self
                            .enemy_casting_tiles
                            .pollution
                            .entry((row, col))
                            .or_default();
                        *value = (*value + *amount).clamp(0, 100);
                    }
                }
            }
        }
        if self.node_refusal_epoch != epoch {
            return Err("tile impact payload refused".into());
        }
        Ok(())
    }

    fn casting_tile_listener_sync(&mut self, cast: &mut Listening) -> Result<(), String> {
        let spec = self.casting_tile_marker(cast.owner, &cast.plan)?;
        let epoch = self.node_refusal_epoch;
        for lock in &mut cast.locks {
            let present = self.casting_tile_units(cast.owner, lock.cell, 3);
            for (uid, id) in std::mem::take(&mut lock.attached) {
                if present.contains(&uid)
                    && self
                        .buffs
                        .insts
                        .get(id as usize)
                        .is_some_and(|x| !x.finished)
                {
                    lock.attached.insert(uid, id);
                } else if self
                    .buffs
                    .insts
                    .get(id as usize)
                    .is_some_and(|x| !x.finished)
                {
                    self.remove_buff(id, "tile_listener_leave");
                }
            }
            for uid in present {
                if lock.visited.insert(uid) {
                    if let Some(id) = self.add_buff(spec, uid, Some(cast.owner)) {
                        lock.attached.insert(uid, id);
                    }
                }
            }
            if let Some(original) = lock.original {
                // Move-like respawn finishes are not withdrawal/death. Native
                // Act47SideCheckCharacterDeathByMove excludes these reasons.
                let reason = self.world.finish_reason[original as usize];
                if !self.casting_tile_alive(original)
                    && reason != 0
                    && !matches!(reason, 9 | 10 | 11 | 12)
                {
                    lock.extra = true;
                }
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("tile listener marker payload refused".into())
        } else {
            Ok(())
        }
    }

    /// [STUB ProjectileToTileAbility] A due launch belongs to OnSpellStart,
    /// before owner spell-end callbacks can switch modes and detach the cast.
    pub(crate) fn enemy_casting_tile_spell(&mut self,owner:Uid,path:&str)->Result<(),String>{
        let key=(owner,path.to_string());
        let Some(cast)=self.enemy_casting_tiles.casts.remove(&key)else{return Ok(());};
        self.casting_tile_launch_due(key,cast)
    }
    fn casting_tile_launch_due(&mut self,key:(Uid,String),mut cast:Cast)->Result<(),String>{
        let now=self.play_time;
        if !self.casting_tile_alive(cast.owner) {
            return Ok(());
        }
        if cast.index==0 && cast.next_launch<=now && cast.plan.selector.reference.ends_with("#SmdeerTileSelector") {
            cast.targets=self.enemy_casting_tile_targets(cast.owner,&cast.plan,&[])?;
        }
        while cast.remaining > 0 && cast.next_launch <= now {
            let targets = if cast.plan.one_by_one {
                cast.targets
                    .get(cast.index % cast.targets.len().max(1))
                    .into_iter()
                    .copied()
                    .collect::<Vec<_>>()
            } else {
                cast.targets.clone()
            };
            for target in targets {
                for delivery in cast
                    .plan
                    .deliveries
                    .get(cast.index % cast.plan.deliveries.len())
                    .into_iter()
                {
                    self.casting_tile_launch(
                        cast.owner,
                        target.cell,
                        target.unit,
                        cast.plan.clone(),
                        delivery,
                        cast.next_launch,
                    )?;
                }
            }
            cast.remaining -= 1;
            cast.index += 1;
            cast.next_launch += cast.plan.repeat_delta;
        }
        if cast.remaining > 0 {
            self.enemy_casting_tiles.casts.insert(key, cast);
        }
        Ok(())
    }

    /// Global ticking is necessary: fired projectiles and environmental marks
    /// may outlive both the originating cast and its source.
    pub(crate) fn enemy_casting_tile_tick_all(&mut self) -> Result<(), String> {
        let now = self.play_time;
        for (key,cast) in std::mem::take(&mut self.enemy_casting_tiles.casts) {self.casting_tile_launch_due(key,cast)?;}
        for mut shot in std::mem::take(&mut self.enemy_casting_tiles.shots) {
            if let Delivery::Authored(p)=shot.delivery.clone(){
                if now>=shot.arrives-p.first {if let Some(state)=&mut shot.extra {self.projectile_controller_event(state,Some(shot.source),shot.trace,crate::projectile_stop_buffs::Event::Reached);}}
                if (shot.stop_source&&!self.casting_tile_alive(shot.source))||shot.expires<now {self.tile_literal_cleanup(&mut shot,&p);continue}
                let due=shot.arrives<=now;
                if p.detach_leave&&!due&&shot.arrives==Fp::from_raw(i64::MAX){self.tile_literal_hit(&mut shot,&p)?;}
                while shot.arrives<=now&&shot.arrives<=shot.expires {
                    self.tile_literal_hit(&mut shot,&p)?;
                    if let Some(delta)=p.interval {shot.arrives+=delta;}else{shot.arrives=Fp::from_raw(i64::MAX);break}
                }
                if p.stop_after_max&&self.enemy_casting_tiles.hit_batches.get(&shot.batch).is_some_and(|hits|hits.len()>=p.max) {self.tile_literal_cleanup(&mut shot,&p);continue}
                if !due||p.interval.is_some()||p.lock_cost||p.detach_end {self.enemy_casting_tiles.shots.push(shot);}else{self.tile_literal_cleanup(&mut shot,&p);}
                continue
            }
            if shot.stop_source && !self.casting_tile_alive(shot.source) {
                continue;
            }
            if shot.arrives <= now && shot.arrives <= shot.expires {
                self.casting_tile_impact(&shot)?;
            } else if shot.expires > now {
                self.enemy_casting_tiles.shots.push(shot);
            }
        }
        for mut burn in std::mem::take(&mut self.enemy_casting_tiles.burns) {
            while burn.next <= now && burn.next < burn.end {
                for uid in self.casting_tile_units(burn.source, burn.cell, 3) {
                    self.node_damage_with_shared(
                        super::damage::NodePacket {
                            src: None,
                            at: uid,
                            dst: uid,
                            atk: burn.damage,
                            dtype: DamageType::Magical,
                            attack_type: Some(crate::damage_context::SourceAttackType::BUFF),
                            calc: false,
                            skip: false,
                            unhurtable: false,
                            ignore_for_sp: false,
                        },
                        1 << 5,
                    );
                    if self.casting_tile_alive(uid) {
                        self.element_add(burn.source, uid, 3, burn.element, Fp::ZERO);
                    }
                }
                burn.next += burn.interval;
            }
            if now < burn.end {
                self.enemy_casting_tiles.burns.push(burn);
            } else if !self
                .enemy_casting_tiles
                .burns
                .iter()
                .any(|x| x.cell == burn.cell)
            {
                self.casting_tile_set_bb(burn.cell, "enemy_fthlgj_burn", 0.);
            }
        }
        self.casting_tile_sync_burn_markers()?;
        let live_batches = self
            .enemy_casting_tiles
            .shots
            .iter()
            .map(|x| x.batch)
            .collect::<BTreeSet<_>>();
        self.enemy_casting_tiles
            .hit_batches
            .retain(|batch, _| live_batches.contains(batch));
        let keys = self
            .enemy_casting_tiles
            .listeners
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            let Some(mut cast) = self.enemy_casting_tiles.listeners.remove(&key) else {
                continue;
            };
            if !self.casting_tile_alive(cast.owner) || now >= cast.end {
                self.casting_tile_listener_clear(&mut cast)?;
                if !cast.plan.listener.as_ref().unwrap().sub && self.casting_tile_alive(cast.owner)
                {
                    self.casting_tile_listener_weak(cast.owner, &cast.plan)?;
                }
                continue;
            }
            self.casting_tile_listener_sync(&mut cast)?;
            let l = cast.plan.listener.as_ref().unwrap().clone();
            while cast.next <= now && cast.next < cast.end {
                let seconds = (cast.next - cast.start).floor_int().max(0);
                let scale = (l.start_scale + l.per_second.mul(Fp::from_int(seconds)))
                    .min(l.max_scale)
                    .mul(Fp::from_data(0.2));
                for lock in &cast.locks {
                    for uid in self.casting_tile_units(cast.owner, lock.cell, 3) {
                        if self.world.op[uid as usize].is_some()
                            || self.world.unit_meta[uid as usize].actual_character
                        {
                            self.deal_periodic_damage(
                                cast.owner,
                                uid,
                                self.world.stats[cast.owner as usize].atk.mul(scale),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                }
                cast.next += Fp::from_data(0.2);
            }
            if !cast.sub_started && l.sub_after.is_some_and(|delay| now >= cast.start + delay) {
                cast.sub_started = true;
                let sub = l.sub_plan.unwrap();
                let targets = self.enemy_casting_tile_targets(cast.owner, &sub, &[])?;
                self.enemy_casting_tile_start(cast.owner, sub.clone(), &targets)?;
                if let Some(sub_cast) = self
                    .enemy_casting_tiles
                    .listeners
                    .get_mut(&(cast.owner, sub.path.clone()))
                {
                    sub_cast.end = cast.end;
                }
            }
            self.enemy_casting_tiles.listeners.insert(key, cast);
        }
        self.enemy_casting_tile_balloon_tick()?;
        Ok(())
    }
    pub(crate) fn enemy_casting_tile_tick(
        &mut self,
        owner: Uid,
        path: &str,
    ) -> Result<bool, String> {
        self.enemy_casting_tile_tick_all()?;
        Ok(self
            .enemy_casting_tiles
            .casts
            .contains_key(&(owner, path.into()))
            || self
                .enemy_casting_tiles
                .listeners
                .contains_key(&(owner, path.into()))
            || self.enemy_casting_tiles.shots.iter().any(|shot| {
                shot.source == owner && shot.plan.path == path && shot.plan.wait_projectile
            }))
    }
    fn casting_tile_listener_clear(&mut self, cast: &mut Listening) -> Result<(), String> {
        let epoch = self.node_refusal_epoch;
        for lock in &mut cast.locks {
            for (_, id) in std::mem::take(&mut lock.attached) {
                if self
                    .buffs
                    .insts
                    .get(id as usize)
                    .is_some_and(|b| !b.finished)
                {
                    self.remove_buff(id, "tile_listener_detach");
                }
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("tile listener finish payload refused".into())
        } else {
            Ok(())
        }
    }
    fn casting_tile_listener_weak(&mut self, owner: Uid, plan: &Plan) -> Result<(), String> {
        let count = self
            .enemy_casting_tiles
            .family_counts
            .remove(&owner)
            .unwrap_or(0);
        let l = plan.listener.as_ref().ok_or("weakness requires listener")?;
        let buff = &l.weak[count.saturating_sub(1).min(2)];
        let spec = super::components::spec_of(buff, SourceKind::EnemyTalent, &mut self.programs);
        let id = self.buffs.register(spec);
        self.has_programs = !self.programs.is_empty();
        let epoch = self.node_refusal_epoch;
        self.add_buff(id, owner, Some(owner));
        if self.node_refusal_epoch != epoch {
            Err(format!(
                "tile listener weakness refused: {}",
                self.refused
                    .iter()
                    .filter(|(_, why)| why.contains(&buff.key))
                    .map(|(_, why)| why.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
        } else {
            Ok(())
        }
    }
    /// interrupt=true cancels waiting launches/listeners. Already flying
    /// shots obey their own native source-invalid flag; marks keep lifetime.
    pub(crate) fn enemy_casting_tile_end(
        &mut self,
        owner: Uid,
        path: Option<&str>,
        interrupt: bool,
    ) -> Result<(), String> {
        let accept = |u: Uid, p: &str| {
            u == owner
                && path.is_none_or(|wanted| p == wanted || p.starts_with(&format!("{wanted}/")))
        };
        if interrupt {
            self.enemy_casting_tiles
                .casts
                .retain(|(u, p), _| !accept(*u, p));
            for mut shot in std::mem::take(&mut self.enemy_casting_tiles.shots){
                if accept(shot.source,&shot.plan.path) {
                    if let Delivery::Authored(p)=shot.delivery.clone() {
                        if p.life.is_none()||p.lock_cost {self.tile_literal_cleanup(&mut shot,&p);continue}
                    }
                }
                self.enemy_casting_tiles.shots.push(shot);
            }
        }
        let keys = self
            .enemy_casting_tiles
            .listeners
            .keys()
            .filter(|(u, p)| accept(*u, p))
            .cloned()
            .collect::<Vec<_>>();
        let mut weak = None;
        for key in keys {
            if let Some(mut cast) = self.enemy_casting_tiles.listeners.remove(&key) {
                self.casting_tile_listener_clear(&mut cast)?;
                if !cast.plan.listener.as_ref().unwrap().sub {
                    weak = Some(cast.plan.clone());
                }
            }
        }
        if let Some(plan) = weak {
            if self.casting_tile_alive(owner) {
                self.casting_tile_listener_weak(owner, &plan)?;
            }
        }
        self.enemy_casting_tile_balloon_tick()?;
        Ok(())
    }

    /// Act47SideAddForceToBalloon adapter. The node compiler resolves its
    /// _forceKey and target/tile blackboard coordinates into this real Cell.
    /// is_minus reverses the exact contribution; up/down are independent.
    pub(crate) fn enemy_casting_tile_add_balloon_force(
        &mut self,
        cell: Cell,
        force: Fp,
        is_up: bool,
        is_minus: bool,
    ) -> Result<bool, String> {
        let changed=self.enemy_casting_tile_change_balloon_force(cell,force,is_up,is_minus)?;
        if changed {self.enemy_casting_tile_balloon_tick()?;}
        Ok(changed)
    }
    pub(crate) fn enemy_casting_tile_change_balloon_force(
        &mut self,
        cell: Cell,
        force: Fp,
        is_up: bool,
        is_minus: bool,
    ) -> Result<bool, String> {
        let Some(tile) = self.level.tile(cell) else {
            return Ok(false);
        };
        if !matches!(tile.key.as_str(), "tile_balloon" | "tile_balloon_fbd") && !(is_minus && self.enemy_casting_tiles.balloons.contains_key(&(cell.row,cell.col))) {
            return Ok(false);
        }
        let entry = self
            .enemy_casting_tiles
            .balloons
            .entry((cell.row, cell.col))
            .or_insert(Balloon {
                up: Fp::ZERO,
                down: Fp::ZERO,
                floating: false,
                protected_until: Fp::ZERO,
                original_height: tile.height_type,
                original_buildable: tile.buildable,
            });
        let signed = if is_minus { -force } else { force };
        if is_up {
            entry.up += signed;
        } else {
            entry.down += signed;
        }
        Ok(true)
    }
    /// Connected authored balloon tiles share their buoyancy. Real living
    /// build-slot characters consume one layer, plus each remaining ray's
    /// source-owned force/extra force. Height/build masks change together.
    pub(crate) fn enemy_casting_tile_balloon_tick(&mut self) -> Result<(), String> {
        let mut available = BTreeSet::new();
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let cell = Cell { row, col };
                let tile = self.level.tile(cell).unwrap();
                if matches!(tile.key.as_str(), "tile_balloon" | "tile_balloon_fbd") {
                    available.insert((row, col));
                    self.enemy_casting_tiles
                        .balloons
                        .entry((row, col))
                        .or_insert(Balloon {
                            up: Fp::ZERO,
                            down: Fp::ZERO,
                            floating: false,
                            protected_until: Fp::ZERO,
                            original_height: tile.height_type,
                            original_buildable: tile.buildable,
                        });
                }
            }
        }
        while let Some(&first) = available.iter().next() {
            available.remove(&first);
            let mut group = vec![first];
            let mut index = 0;
            while index < group.len() {
                let (r, c) = group[index];
                index += 1;
                for p in [(r - 1, c), (r + 1, c), (r, c - 1), (r, c + 1)] {
                    if available.remove(&p) {
                        group.push(p);
                    }
                }
            }
            let contains = |cell: Cell| group.contains(&(cell.row, cell.col));
            let mut up = Fp::ZERO;
            let mut down = Fp::ZERO;
            let mut floating = false;
            let mut protection = Fp::ZERO;
            for p in &group {
                let b = &self.enemy_casting_tiles.balloons[p];
                up += b.up;
                down += b.down;
                floating |= b.floating;
                protection = protection.max(b.protected_until);
            }
            for &uid in &self.world.registered_units {
                if self.casting_tile_alive(uid)
                    && self.world.unit_meta[uid as usize].actual_character
                    && self.passes_masks(uid, (639, 0))
                    && contains(World::cell_of(self.world.pos[uid as usize]))
                {
                    down += Fp::ONE;
                }
            }
            for listener in self.enemy_casting_tiles.listeners.values() {
                let l = listener.plan.listener.as_ref().unwrap();
                for lock in &listener.locks {
                    if contains(lock.cell) {
                        down += l.force;
                        if lock.extra {
                            down += l.force_extra;
                        }
                    }
                }
            }
            let should_float = up > down;
            let drop = floating && !should_float && self.play_time >= protection;
            let next_floating = should_float || floating && !drop;
            for &(row, col) in &group {
                let b = self
                    .enemy_casting_tiles
                    .balloons
                    .get_mut(&(row, col))
                    .unwrap();
                if should_float && !b.floating {
                    b.protected_until = self.play_time + Fp::from_data(1.3);
                }
                b.floating = next_floating;
                let i = (row * self.level.width + col) as usize;
                let tile = &mut self.level.tiles[i];
                tile.height_type = if next_floating { 1 } else { b.original_height };
                tile.buildable = if next_floating {
                    b.original_buildable
                } else {
                    0
                };
                let val = if next_floating { 0.4 } else { 0. };
                if let Some(bb) = tile
                    .blackboard
                    .iter_mut()
                    .find(|b| b.0 == "TILE_FLOAT_TARGET_HEIGHT")
                {
                    bb.1 = val;
                } else {
                    tile.blackboard
                        .push(("TILE_FLOAT_TARGET_HEIGHT".into(), val, None));
                }
            }
            if drop {
                let victims = self
                    .world
                    .registered_units
                    .iter()
                    .copied()
                    .filter(|&u| {
                        self.casting_tile_alive(u)
                            && self.world.unit_meta[u as usize].actual_character
                            && contains(World::cell_of(self.world.pos[u as usize]))
                    })
                    .collect::<Vec<_>>();
                for u in victims {
                    self.finish_unit_code(u, None, "falldown", crate::world::finish::FALLDOWN);
                }
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
    };
    fn attrs() -> AttrSet {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        AttrSet::new(raw)
    }
    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let ground = b
            .level
            .tiles
            .iter()
            .find(|t| t.height_type == 0 && t.walkable())
            .unwrap()
            .clone();
        for tile in &mut b.level.tiles {
            *tile = ground.clone();
        }
        let owner = b.world.spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ONE), attrs());
        b.buffs.ensure_owner(owner);
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(3), Fp::ONE), attrs());
        b.buffs.ensure_owner(target);
        b.buffs.ensure_owner(owner);
        b.buffs.ensure_owner(target);
        b.world.unit_meta[target as usize].actual_character = true;
        (b, owner, target)
    }
    fn burn() -> Plan {
        model::compile(
            "enemy_1563_fthlgj",
            "enemy_1563_fthlgj/Modes/Default/Body/Skills/burn_tile",
            &|k| match k {
                "burn_time" => Some(20.),
                "atk_scale" => Some(1.2),
                "ep_damage_ratio" => Some(0.5),
                _ => None,
            },
        )
        .unwrap()
    }
    fn ray() -> Plan {
        model::compile(
            "enemy_1579_nstmom",
            "enemy_1579_nstmom/Modes/Default/Body/Skills/RayTile",
            &|k| match k {
                "ray_time" => Some(12.),
                "ray_time_sub" => Some(8.),
                "start_scale" => Some(0.2),
                "max_scale" => Some(0.5),
                "scale_per_second" => Some(0.025),
                "force" => Some(0.),
                "force_extra" => Some(2.),
                "max_target_main" | "max_target_sub" => Some(1.),
                "atk" => Some(-0.5),
                "def" => Some(-0.7),
                "magic_resistance" => Some(-0.5),
                "weak_duration" => Some(5.),
                "weak_duration_2" | "weak_duration_3" => Some(10.),
                _ => None,
            },
        )
        .unwrap()
    }
    fn rune() -> serde_json::Value {
        serde_json::json!({"key":"env_system_new","blackboard":[{"key":"key","valueStr":"env_028_act41side_boss"},{"key":"mag_damage_fixed","value":100.},{"key":"ep_damage_fixed","value":40.},{"key":"interval","value":1.}]})
    }

    #[test]
    // TEXT ProjectileToTileAbility "炽心" burn_time=20: an empty tile still receives its real projectile and persistent nine-cell mark.
    fn empty_cell_projectile_survives_source_death_and_marks_real_tiles() {
        let (mut b, owner, target) = field();
        b.level.global_env_runes = vec![rune()];
        b.world.pos[target as usize] = (Fp::from_int(4), Fp::ONE);
        let cell = Cell { row: 1, col: 3 };
        let count = b.world.len();
        let hp = b.world.hp[target as usize];
        b.enemy_casting_tile_start(owner, Arc::new(burn()), &[TileTarget { cell, unit: None }])
            .unwrap();
        b.enemy_casting_tile_tick_all().unwrap();
        assert_eq!(b.enemy_casting_tiles.shots.len(), 1);
        assert_eq!(b.enemy_casting_tiles.shots[0].source, owner);
        assert_eq!(b.enemy_casting_tiles.shots[0].cell, cell);
        b.world.alive[owner as usize] = false;
        b.play_time = Fp::from_data(0.4);
        b.enemy_casting_tile_tick_all().unwrap();
        assert_eq!(b.world.len(), count);
        assert!(b.world.hp[target as usize] < hp);
        assert_eq!(b.enemy_casting_tiles.burns.len(), 9);
        assert!(b.buffs.contains_enabled(target, "enemy_fthlgj[burn]", None));
        b.play_time = Fp::from_data(20.31);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(b.enemy_casting_tiles.burns.is_empty());
        assert!(!b.buffs.contains_enabled(target, "enemy_fthlgj[burn]", None));
        assert_eq!(
            b.level
                .tile(cell)
                .unwrap()
                .blackboard
                .iter()
                .find(|x| x.0 == "enemy_fthlgj_burn")
                .unwrap()
                .1,
            0.
        );
    }
    #[test]
    // TEXT ProjectileToTileAbility "较长延迟后…溅射…晕眩" locks the tile for 7.2s, then hits the occupants at arrival.
    fn delayed_can_hits_a_new_occupant_without_retargeting_the_old_unit() {
        let (mut b, owner, target) = field();
        let p = Arc::new(
            model::compile(
                "enemy_6020_orang",
                "enemy_6020_orang/Skills/BinAOE",
                &|k| match k {
                    "atk_scale" => Some(1.5),
                    "stun_s1" => Some(6.),
                    _ => None,
                },
            )
            .unwrap(),
        );
        let cell = World::cell_of(b.world.pos[target as usize]);
        let hp = b.world.hp[target as usize];
        b.enemy_casting_tile_start(
            owner,
            p,
            &[TileTarget {
                cell,
                unit: Some(target),
            }],
        )
        .unwrap();
        b.play_time = Fp::from_int(7);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(b.enemy_casting_tiles.shots.is_empty());
        b.world.pos[target as usize] = (Fp::from_int(6), Fp::ONE);
        let entered = b
            .world
            .spawn(Side::Ally, 1, crate::route::centre(cell), attrs());
        b.buffs.ensure_owner(entered);
        b.play_time = Fp::from_data(8.1);
        b.enemy_casting_tile_tick_all().unwrap();
        assert_eq!(b.world.hp[target as usize], hp);
        assert!(b.world.hp[entered as usize] < hp);
        assert_ne!(
            b.world.abnormal[entered as usize] & crate::buff::ABN_STUNNED,
            0
        );
        assert_eq!(
            b.world.abnormal[target as usize] & crate::buff::ABN_STUNNED,
            0
        );
    }
    #[test]
    // TEXT AttachListenerToTileAbility "逐渐提高的法术伤害".1s first/.2s period; leaving clears only this listener's BuffUID.
    fn listener_tracks_tile_occupants_and_auto_sub_lock_then_weakens_the_caster() {
        let (mut b, owner, target) = field();
        let p = Arc::new(ray());
        let cell = World::cell_of(b.world.pos[target as usize]);
        let hp = b.world.hp[target as usize];
        b.enemy_casting_tile_start(
            owner,
            p.clone(),
            &[TileTarget {
                cell,
                unit: Some(target),
            }],
        )
        .unwrap();
        assert!(b
            .buffs
            .contains_enabled(target, "enemy_nstmom[first_attach]", Some(owner)));
        b.play_time = Fp::from_data(0.11);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(((hp - b.world.hp[target as usize]).to_f64() - 4.).abs() < 0.01);
        b.world.pos[target as usize] = (Fp::from_int(6), Fp::ONE);
        b.play_time = Fp::from_data(0.12);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(!b
            .buffs
            .contains_enabled(target, "enemy_nstmom[first_attach]", Some(owner)));
        let entered = b
            .world
            .spawn(Side::Ally, 1, crate::route::centre(cell), attrs());
        b.buffs.ensure_owner(entered);
        b.world.unit_meta[entered as usize].actual_character = true;
        b.play_time = Fp::from_data(0.31);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(b
            .buffs
            .contains_enabled(entered, "enemy_nstmom[first_attach]", Some(owner)));
        assert!(b.world.hp[entered as usize] < hp);
        b.play_time = Fp::from_int(4);
        b.enemy_casting_tile_tick_all().unwrap();
        assert_eq!(b.enemy_casting_tiles.listeners.len(), 2);
        assert_eq!(b.enemy_casting_tiles.family_counts[&owner], 2);
        b.play_time = Fp::from_int(12);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(b.enemy_casting_tiles.listeners.is_empty());
        assert!(!b
            .buffs
            .contains_enabled(entered, "enemy_nstmom[first_attach]", Some(owner)));
        assert_eq!(b.world.stats[owner as usize].atk, Fp::from_int(50));
        let spec = b
            .buffs
            .specs
            .iter()
            .find(|s| s.key == "enemu_nstmom[weak_attr]")
            .unwrap();
        assert_eq!(spec.life, Some(Fp::from_int(10)));
    }
    fn withdrawal_case(up: i64, expected_buildable: i64) {
        let (mut b, owner, target) = field();
        let cell = World::cell_of(b.world.pos[target as usize]);
        let other = Cell {
            row: cell.row,
            col: cell.col + 1,
        };
        for c in [cell, other] {
            let i = (c.row * b.level.width + c.col) as usize;
            b.level.tiles[i].key = "tile_balloon".into();
            b.level.tiles[i].buildable = 3;
        }
        b.enemy_casting_tile_add_balloon_force(cell, Fp::from_int(up), true, false)
            .unwrap();
        assert_eq!(b.level.tile(other).unwrap().height_type, 1);
        let resident = b
            .world
            .spawn(Side::Ally, 1, crate::route::centre(other), attrs());
        b.buffs.ensure_owner(resident);
        b.world.unit_meta[resident as usize].actual_character = true;
        b.enemy_casting_tile_start(
            owner,
            Arc::new(ray()),
            &[TileTarget {
                cell,
                unit: Some(target),
            }],
        )
        .unwrap();
        b.world.alive[target as usize] = false;
        b.world.finish_reason[target as usize] = crate::world::finish::WITHDRAW;
        b.play_time = Fp::ONE;
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(b.world.alive[resident as usize]);
        b.play_time = Fp::from_data(1.31);
        b.enemy_casting_tile_tick_all().unwrap();
        assert!(!b.world.alive[resident as usize]);
        assert_eq!(
            b.world.finish_reason[resident as usize],
            crate::world::finish::FALLDOWN
        );
        assert_eq!(b.level.tile(other).unwrap().buildable, expected_buildable);
        assert_eq!(
            b.level.tile(other).unwrap().height_type,
            if expected_buildable == 0 { 0 } else { 1 }
        );
        b.enemy_casting_tile_end(owner, None, true).unwrap();
        assert!(b.enemy_casting_tiles.listeners.is_empty());
    }
    #[test]
    // TEXT AttachListenerToTileAbility "撤退或被击倒…额外抵消2层浮力" uses real connected tile buoyancy, living-body load and 1.3s protection.
    fn withdrawal_extra_force_lowers_the_connected_block_and_drops_its_resident() {
        // Two remaining up layers equal the withdrawal's two down layers,
        // so the block stays down even after the resident falls out.
        withdrawal_case(2, 0);
    }
    #[test]
    // TEXT AttachListenerToTileAbility force_extra "额外抵消2层浮力" still permits a third up layer to lift after the resident is removed.
    fn a_surviving_up_layer_reopens_the_block_after_its_resident_falls() {
        // Native BuildableType.ALL is 3. The body contributes one down
        // layer until falling; losing that weight leaves up3 > down2.
        withdrawal_case(3, 3);
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB TileTrigger] A read-only availability check. It neither creates
    /// projectile targets nor consumes random choices used by the real cast.
    pub(crate) fn enemy_casting_tile_ready(
        &mut self,
        owner: Uid,
        ready: &model::TileReady,
    ) -> Result<bool, String> {
        if !self.casting_tile_alive(owner) {
            return Ok(false);
        }
        if ready
            .owner_buffs
            .iter()
            .any(|k| !self.buffs.contains_enabled(owner, k, None))
            || ready
                .owner_not_buffs
                .iter()
                .any(|k| self.buffs.contains_enabled(owner, k, None))
        {
            return Ok(false);
        }
        if let Some(raw)=&ready.tile_selector {
            let enemy=self.world.enemy[owner as usize].ok_or("tile trigger owner missing")?;
            let key=&self.level.enemies[enemy.template as usize].prefab;
            let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).ok_or("tile trigger prefab missing")?,key)?;
            return Ok(self.tile_deployment_cells(owner,raw,&p,false)?.len().min(ready.max)>=ready.min);
        }
        if ready.min == 0 {
            return Ok(true);
        }
        if ready.max < ready.min {
            return Ok(false);
        }
        let owner_cell = World::cell_of(self.world.pos[owner as usize]);
        if !self.casting_tile_valid_cell(owner_cell) {
            return Ok(false);
        }
        let radius = ready
            .range
            .map(|(radius, scale)| {
                if scale {
                    self.world.enemy[owner as usize]
                        .map(|e| radius.mul(e.range_radius))
                        .ok_or("TileTrigger scalable range owner data missing")
                } else {
                    Ok(radius)
                }
            })
            .transpose()?;
        let options = &ready.options;
        let n = |key: &str| options[key].as_i64().unwrap_or(0);
        let cmp = |kind: i64, a: i64, b: i64| match kind {
            0 => a < b,
            1 => a <= b,
            2 => a > b,
            3 => a >= b,
            4 => a == b,
            _ => false,
        };
        let mut cells = Vec::new();
        if ready.occupied {
            for &unit in &self.world.registered_units {
                if !self.casting_tile_alive(unit)
                    || !self.passes(owner, unit, ready.filter)
                    || !self.passes_masks(unit, (ready.profession, 0))
                {
                    continue;
                }
                if ready.character_only
                    && !self.world.unit_meta[unit as usize].actual_character
                    && self.world.op[unit as usize].is_none()
                {
                    continue;
                }
                if ready.camouflage
                    && self.world.abnormal[unit as usize] & crate::buff::ABN_CAMOUFLAGE != 0
                {
                    continue;
                }
                let cell = World::cell_of(self.world.pos[unit as usize]);
                if !ready.duplicates && cells.contains(&cell) {
                    continue;
                }
                cells.push(cell);
            }
        } else {
            for row in 0..self.level.height {
                for col in 0..self.level.width {
                    cells.push(Cell { row, col });
                }
            }
        }
        let mut count = 0;
        for cell in cells {
            let Some(tile) = self.level.tile(cell) else {
                continue;
            };
            if ready.exclude_owner_tile && cell == owner_cell {
                continue;
            }
            let distance =
                crate::route::distance(self.world.pos[owner as usize], crate::route::centre(cell));
            if radius.is_some_and(|r| distance > r) {
                continue;
            }
            if ready
                .distance
                .is_some_and(|(cmp, threshold)| !cmp.test_source(distance, threshold, true))
            {
                continue;
            }
            if n("checkHeightType") != 0 && tile.height_type != n("heightType") {
                continue;
            }
            if n("buildableType") != 0
                && tile.buildable & n("buildableType") == 0
                && !(n("allowNoneBuildableType") != 0 && tile.buildable == 0)
            {
                continue;
            }
            if n("passableMask") != 0
                && tile.passable_mask & n("passableMask") == 0
                && !(n("allowNonePassableMask") != 0 && tile.passable_mask == 0)
            {
                continue;
            }
            if n("allowAllAdvancedBuildableMask") == 0 {
                let matched = tile.advanced_buildable_mask & n("advancedBuildableMask") != 0;
                if matched == (n("advancedBuildableMaskExcept") != 0) {
                    continue;
                }
            }
            if n("checkTileMoveCost") != 0
                && !cmp(
                    n("moveCostCompareType"),
                    i64::from(crate::tile_path_cost::move_cost(tile)?),
                    n("moveCostThreshold"),
                )
            {
                continue;
            }
            if n("checkTileTypes") != 0 {
                let index = (cell.row * self.level.width + cell.col) as usize;
                // Same literal terrain facts as movement: high ground,
                // holes and authored water tiles implement the mask-14 rule.
                let native = self
                    .controller
                    .tile_type_masks
                    .get(index)
                    .copied()
                    .flatten();
                let mask = native.unwrap_or_else(|| {
                    if tile.height_type > 0 {
                        2
                    } else if tile.kind == crate::data::TileKind::Hole {
                        4
                    } else if matches!(tile.key.as_str(), "tile_shallowwater" | "tile_deepwater") {
                        8
                    } else {
                        1
                    }
                });
                if (i64::from(mask) & n("tileTypesMask") != 0) == (n("exceptTileTypes") != 0) {
                    continue;
                }
            }
            if ready.distance.is_some() {
                let cover = self.world.enemy[owner as usize]
                    .map(|e| e.range_radius)
                    .ok_or("TileTrigger attack-cover owner range missing")?;
                if !self.world.registered_units.iter().copied().any(|unit| {
                    self.casting_tile_alive(unit)
                        && self.passes(owner, unit, ready.filter)
                        && crate::route::distance(
                            crate::route::centre(cell),
                            self.world.pos[unit as usize],
                        ) <= cover
                }) {
                    continue;
                }
            }
            count += 1;
            if count >= ready.min {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tile_ready_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{NullSink, Side},
    };
    fn drink() -> model::TileReady {
        let key = "enemy_1393_dhele";
        let p =
            crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(), key)
                .unwrap();
        let trigger = p
            .at("enemy_1393_dhele/Skills/Drink/Selector")
            .find(|c| c.class == "TileTrigger")
            .unwrap();
        model::compile_trigger(&p, trigger, &|_| None).unwrap()
    }
    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let a = AttrSet::new(raw);
        let owner = b.world.spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), a);
        b.buffs.ensure_owner(owner);
        let target = b.world.spawn(Side::Ally, 1, (Fp::from_int(2), Fp::ONE), a);
        b.buffs.ensure_owner(target);
        b.buffs.ensure_owner(target);
        b.world.unit_meta[target as usize].actual_character = true;
        let cell = World::cell_of(b.world.pos[target as usize]);
        let i = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[i].height_type = 0;
        (b, owner, target)
    }
    #[test]
    // TEXT enemy_1393_dhele Drink "攻击全图我方近战单位" TileTrigger requires a real eligible ground character tile.
    fn drink_readiness_checks_actual_character_tile_height_and_camouflage() {
        let (mut b, owner, target) = field();
        let ready = drink();
        assert!(b.enemy_casting_tile_ready(owner, &ready).unwrap());
        b.world.abnormal[target as usize] |= crate::buff::ABN_CAMOUFLAGE;
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
        b.world.abnormal[target as usize] = 0;
        let cell = World::cell_of(b.world.pos[target as usize]);
        let i = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[i].height_type = 1;
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
        b.level.tiles[i].height_type = 0;
        b.world.unit_meta[target as usize].actual_character = false;
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
    }
    #[test]
    // TEXT enemy_1393_dhele Drink "位于受病害污染的田地上时，攻击附带法术伤害" pollution enhances the cast; it cannot replace the real target gate.
    fn pollution_does_not_create_a_target_and_owner_buff_conditions_are_real() {
        let (mut b, owner, target) = field();
        let mut ready = drink();
        let cell = World::cell_of(b.world.pos[owner as usize]);
        b.enemy_casting_tile_add_pollution(cell, Fp::ZERO, 100, false)
            .unwrap();
        b.world.alive[target as usize] = false;
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
        b.world.alive[target as usize] = true;
        ready.owner_buffs.push("enemy_dhele_in_pollute".into());
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
        let mut spec = BuffSpec::simple(
            "enemy_dhele_in_pollute",
            SourceKind::EnemyTalent,
            None,
            vec![],
        );
        spec.trigger_actions_known_empty = true;
        spec.native_ability_events_empty = true;
        let spec = b.buffs.register(spec);
        let id = b.add_buff(spec, owner, None).unwrap();
        assert!(b.enemy_casting_tile_ready(owner, &ready).unwrap());
        b.remove_buff(id, "text_pollution_leave");
        assert!(!b.enemy_casting_tile_ready(owner, &ready).unwrap());
    }
}
