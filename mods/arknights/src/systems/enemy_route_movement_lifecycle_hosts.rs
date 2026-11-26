//! [STUB AssignNearestReachableTileToBB] "受到攻击时传送到攻击者身边".
use crate::{
    battle::Battle,
    data::{Cell, TileKind},
    enemy_route_movement_lifecycle_hosts::Plan,
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::World,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn route_lifecycle_forward_targets(
        &self,
        owner: u32,
        radius: Fp,
    ) -> Result<Vec<u32>, String> {
        let Some(mover) = self.world.mover[owner as usize] else {
            return Ok(vec![]);
        };
        let plan = self
            .plans
            .get(mover.plan as usize)
            .and_then(Option::as_ref)
            .ok_or("route trigger original plan missing")?;
        let Some(crate::route::Step::MoveTo { x, y, .. }) = plan.steps.get(mover.step as usize)
        else {
            return Ok(vec![]);
        };
        let start = World::cell_of(self.world.pos[owner as usize]);
        let mut path = vec![start];
        if let Some(segment) = plan
            .native
            .as_ref()
            .and_then(|n| n.segments.get(mover.step as usize))
            .and_then(Option::as_ref)
        {
            let mut at = crate::native_path_source::Cell {
                row: start.row,
                col: start.col,
            };
            for _ in 0..(self.level.width * self.level.height) {
                let next = segment.safe_next(at);
                if next == at {
                    break;
                }
                let cell = Cell {
                    row: next.row,
                    col: next.col,
                };
                if path.contains(&cell) {
                    break;
                }
                path.push(cell);
                at = next;
            }
        } else if let Some(points) =
            crate::route::find_path(&self.level, start, World::cell_of((*x, *y)), true)
        {
            path.extend(points);
        }
        // [STUB EntityOnRouteTrigger] "前方路径范围内": read the actual
        // current checkpoint's forward grid chain, capped by range_radius.
        // Description leaves priority open: earliest forward tile, then UID.
        let mut cells = Vec::new();
        let mut point = self.world.pos[owner as usize];
        let mut distance = Fp::ZERO;
        for cell in path {
            let next = crate::route::centre(cell);
            distance += crate::route::distance(point, next);
            if distance > radius {
                break;
            }
            cells.push(cell);
            point = next;
        }
        let filter = crate::component::TargetFilter {
            same_side: false,
            side_any: false,
            motion: 1,
            category: 1,
            tf: true,
            atf: true,
         selective: None, };
        let mut targets = (0..self.world.len() as u32)
            .filter_map(|unit| {
                if unit == owner
                    || !self.world.alive[unit as usize]
                    || self.world.disappeared[unit as usize]
                    || !self.passes(owner, unit, filter)
                {
                    return None;
                }
                let cell = World::cell_of(self.world.pos[unit as usize]);
                cells
                    .iter()
                    .position(|&c| c == cell)
                    .map(|index| (index, unit))
            })
            .collect::<Vec<_>>();
        targets.sort();
        Ok(targets.into_iter().map(|(_, u)| u).collect())
    }
    fn route_lifecycle_special_event(&mut self, owner: u32, fall: bool) {
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .unwrap_or(false)
        {
            return;
        }
        let buffs = self
            .buffs
            .by_owner
            .get(owner as usize)
            .cloned()
            .unwrap_or_default();
        for buff in buffs {
            let inst = self.buffs.insts[buff as usize];
            if inst.finished || !inst.enabled {
                continue;
            }
            let actions = self
                .buffs
                .spec_of(buff)
                .graph
                .as_ref()
                .map(|g| {
                    if fall {
                        g.before_fall.clone()
                    } else {
                        g.before_exit_unbalanced.clone()
                    }
                })
                .unwrap_or_default();
            if !actions.is_empty() {
                self.casting_bind_live_ability_values(buff);
                let context = self.buff_ctx(buff);
                self.run_list(&context, &actions);
            }
        }
        self.flush_finished_buffs_native(owner);
    }
    pub(crate) fn route_lifecycle_before_fall(&mut self, owner: u32) {
        self.route_lifecycle_special_event(owner, true);
    }
    pub(crate) fn route_lifecycle_unbalance_finished(&mut self, owner: u32, native: bool) {
        if self.enemy_route_movement.ending_unbalance.contains(&owner) {
            return;
        }
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .unwrap_or(false)
        {
            self.enemy_route_movement.unbalanced.remove(&owner);
            return;
        }
        if !native
            && (self.literal_is_unbalanced(owner)
                || self.group_pull_is_unbalanced(owner)
                || self.world.esm[owner as usize].state == 9)
        {
            return;
        }
        if !self.enemy_route_movement.unbalanced.remove(&owner)
            && self.world.esm[owner as usize].state != 9
        {
            return;
        }
        // [STUB ON_BEFORE_EXIT_UNBALANCED_STATE] Keep the condition true
        // during its callback, even after the last physical impulse ended.
        self.enemy_route_movement.ending_unbalance.insert(owner);
        self.route_lifecycle_special_event(owner, false);
        self.enemy_route_movement.ending_unbalance.remove(&owner);
    }
    fn route_lifecycle_nearest(
        &self,
        origin: (Fp, Fp),
        goal: (Fp, Fp),
        excluded: &str,
    ) -> Option<Cell> {
        let start = World::cell_of(origin);
        let walk = |c: Cell| {
            self.level
                .tile(c)
                .is_some_and(|t| t.walkable() && t.kind != TileKind::Hole)
        };
        if !walk(start) {
            return None;
        }
        let index = |c: Cell| (c.row * self.level.width + c.col) as usize;
        let mut seen = vec![false; (self.level.width * self.level.height) as usize];
        let mut queue = std::collections::VecDeque::from([start]);
        seen[index(start)] = true;
        let mut best = None;
        while let Some(cell) = queue.pop_front() {
            if self.level.tile(cell).is_some_and(|t| t.key != excluded) {
                let p = crate::route::centre(cell);
                let dx = p.0 - goal.0;
                let dy = p.1 - goal.1;
                let score = (dx.mul(dx) + dy.mul(dy), cell.row, cell.col);
                if best.is_none_or(|old| score < old) {
                    best = Some(score);
                }
            }
            for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let next = Cell {
                    row: cell.row + dr,
                    col: cell.col + dc,
                };
                if walk(next) && !seen[index(next)] {
                    seen[index(next)] = true;
                    queue.push_back(next);
                }
            }
        }
        best.map(|(_, row, col)| Cell { row, col })
    }
    fn route_lifecycle_restore(
        &mut self,
        owner: u32,
        trace: &mut crate::enemy_route_movement_lifecycle_hosts::Trace,
    ) {
        if trace
            .temporary
            .is_some_and(|plan| self.world.mover[owner as usize].is_some_and(|m| m.plan == plan))
            && self.world.alive[owner as usize]
        {
            if let Some(mut original) = trace.original {
                if let Some(current) = self.world.mover[owner as usize] {
                    original.speed_per_tick = current.speed_per_tick;
                }
                self.world.mover[owner as usize] = Some(original);
                self.world.native_cursor[owner as usize] = trace.original_cursor.clone();
                self.cleanup_place(owner, self.world.pos[owner as usize]);
            }
        }
        trace.temporary = None;
        trace.target = None;
        trace.target_position = None;
        trace.reached = false;
    }
    fn route_lifecycle_has_trace(&self, owner: u32) -> bool {
        self.world
            .enemy
            .get(owner as usize)
            .and_then(|e| *e)
            .is_some_and(|e| {
                self.level.enemies[e.template as usize]
                    .comp
                    .abilities
                    .iter()
                    .any(|a| {
                        matches!(
                            a.class.as_str(),
                            "TraceTargetAbility" | "SimpleTraceTargetAbility" | "EnemyTraceEnemyAbility"
                        )
                    })
            })
    }
    fn route_lifecycle_update(&mut self, owner: u32) -> Result<bool, String> {
        let Some(mut state) = self.enemy_route_movement.traces.remove(&owner) else {
            return Ok(false);
        };
        let result = (|| -> Result<bool, String> {
            if !state.enabled
                || !self.world.alive[owner as usize]
                || self.world.disappeared[owner as usize]
            {
                self.route_lifecycle_restore(owner, &mut state);
                return Ok(false);
            }
            let forced = self.enemy_route_movement.targets.get(&owner).copied();
            let target = if let Some(target) = forced.filter(|&u| {
                u != owner
                    && self.world.alive.get(u as usize) == Some(&true)
                    && !self.world.disappeared[u as usize]
            }) {
                Some(target)
            } else {
                self.enemy_route_movement.targets.remove(&owner);
                self.find_selector_targets_rng(owner, owner, &state.definition.selector, &[])?
                    .into_iter()
                    .next()
            };
            let Some(target) = target else {
                self.route_lifecycle_restore(owner, &mut state);
                return Ok(false);
            };
            let position = self.world.pos[target as usize];
            let changed = state.target != Some(target)
                || state.target_position.is_none_or(|p| {
                    let x = p.0 - position.0;
                    let y = p.1 - position.1;
                    x.mul(x) + y.mul(y) > state.definition.epsilon_squared
                });
            if !changed {
                return Ok(true);
            }
            let Some(end) =
                self.route_lifecycle_nearest(self.world.pos[owner as usize], position, "")
            else {
                self.route_lifecycle_restore(owner, &mut state);
                return Ok(false);
            };
            // [STUB TraceTargetAbility] Text does not specify visual scatter;
            // pursuit follows the nearest connected tile centre, with normal
            // movement, blocking, attack and status handling on its route.
            let start = World::cell_of(self.world.pos[owner as usize]);
            let route = crate::data::Route {
                motion_mode: i64::from(self.world.motion[owner as usize].path_mode),
                start,
                end,
                checkpoints: vec![],
                allow_diagonal: true,
                visit_every_tile_center: false,
                visit_every_node_center: false,
                visit_every_check_point: true,
                spawn_offset: (Fp::ZERO, Fp::ZERO),
                spawn_random_range: (Fp::ZERO, Fp::ZERO),
            };
            let plan = self.route_lifecycle_install(owner, route)?;
            state.temporary = Some(plan);
            state.target = Some(target);
            state.target_position = Some(position);
            state.reached = false;
            Ok(true)
        })();
        self.enemy_route_movement.traces.insert(owner, state);
        result
    }
    pub(crate) fn route_lifecycle_target_invalid(&mut self, target: u32) {
        let owners = self
            .enemy_route_movement
            .traces
            .iter()
            .filter(|(_, s)| s.target == Some(target))
            .map(|(&u, _)| u)
            .collect::<Vec<_>>();
        for owner in owners {
            if let Some(mut trace) = self.enemy_route_movement.traces.remove(&owner) {
                self.route_lifecycle_restore(owner, &mut trace);
                self.enemy_route_movement.targets.remove(&owner);
                self.enemy_route_movement.traces.insert(owner, trace);
            }
        }
    }
    pub(crate) fn route_lifecycle_owner_finish(&mut self, owner: u32) {
        self.enemy_route_movement.unbalanced.remove(&owner);
        self.enemy_route_movement.ending_unbalance.remove(&owner);
        self.enemy_route_movement.goals.remove(&owner);
        self.enemy_route_movement.traces.remove(&owner);
        self.enemy_route_movement.targets.remove(&owner);
        self.enemy_route_movement.enabled.remove(&owner);
        self.enemy_route_movement.reached.remove(&owner);
        self.route_lifecycle_target_invalid(owner);
    }
    pub(crate) fn route_lifecycle_reached(&mut self, owner: u32) -> bool {
        if self
            .enemy_route_movement
            .goals
            .get(&owner)
            .is_some_and(|g| self.world.mover[owner as usize].is_some_and(|m| m.plan == g.plan))
        {
            if let Some(steer) = self.world.steer[owner as usize].as_mut() {
                steer.velocity = crate::steering::V2::ZERO;
            }
            return true;
        }
        let Some(trace) = self.enemy_route_movement.traces.get_mut(&owner) else {
            return false;
        };
        if trace
            .temporary
            .is_none_or(|p| self.world.mover[owner as usize].is_none_or(|m| m.plan != p))
        {
            return false;
        }
        trace.reached = true;
        if let Some(steer) = self.world.steer[owner as usize].as_mut() {
            steer.velocity = crate::steering::V2::ZERO;
        }
        true
    }
    pub(crate) fn route_lifecycle_install(
        &mut self,
        owner: u32,
        route: crate::data::Route,
    ) -> Result<u16, String> {
        let mut mover = self.world.mover[owner as usize].ok_or("route owner mover missing")?;
        let options = crate::route::CompileOpts {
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
        };
        // [STUB InsertCheckPointInRuntimeRoute] NONE-motion debris still has
        // a real wait checkpoint. It needs no walking path or fake motion mode.
        let plan = if route.motion_mode == 2
            && route.start == route.end
            && route.checkpoints.iter().all(|c| c.ty == 1)
        {
            crate::route::RoutePlan {
                start: self.world.pos[owner as usize],
                steps: route
                    .checkpoints
                    .iter()
                    .map(|c| crate::route::Step::WaitSeconds(c.time))
                    .collect(),
                ..Default::default()
            }
        } else {
            crate::route::compile_with(&self.level, &route, options)?
        };
        if !plan.refusals.is_empty() {
            return Err(format!("runtime route: {:?}", plan.refusals));
        }
        let index = u16::try_from(self.plans.len()).map_err(|_| "runtime route index exhausted")?;
        self.plans.push(Some(plan));
        self.level.routes.push(Some(route));
        self.plan_refusals_done.push(false);
        mover.plan = index;
        mover.step = 0;
        mover.wait_until = None;
        self.world.mover[owner as usize] = Some(mover);
        let pos = self.world.pos[owner as usize];
        self.world.native_cursor[owner as usize] = Some(crate::route::CursorState::new(
            self.level.width,
            self.level.height,
            crate::steering::V2 {
                x: pos.0.as_f32(),
                y: pos.1.as_f32(),
            },
        ));
        Ok(index)
    }
    pub(crate) fn run_route_movement_op(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        if !matches!(plan, Plan::Nearest { .. } | Plan::Insert { .. }) {
            let result = (|| -> Result<bool, String> {
                let owner = cx.buff.map(|b| self.buffs.insts[b as usize].owner);
                match plan {
                    Plan::FloatEqual { value, expected } => {
                        let Some(buff) = cx.buff else {
                            return Ok(false);
                        };
                        // [STUB IsBlackboardEqualWithFloat] An absent variable
                        // does not equal the marker; assignment creates it.
                        Ok(self
                            .bb_get(buff, *value)
                            .is_some_and(|v| Fp::from_f32(v) == *expected))
                    }
                    Plan::TriggerAlias {
                        owner,
                        target,
                        name,
                    } => {
                        let (Some(owner), target) =
                            (self.node_role(cx, *owner), self.node_role(cx, *target))
                        else {
                            return Ok(false);
                        };
                        let template=self.world.enemy[owner as usize].ok_or("assigned combat owner is not an Enemy")?.template as usize;
                        if self.level.enemies[template].skills_raw.iter().any(|row|row["prefabKey"]==name.as_str()) {
                            let component=self.comp_enemy_skill(owner,name).ok_or_else(||format!("assigned EnemySkill {name} handle missing"))?;
                            let path=self.level.enemies[template].comp.abilities[component].path.clone();
                            let skill=self.level.enemies[template].skills.iter().position(|skill|matches!(skill,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}if plan.path==path)).ok_or("assigned EnemySkill cast missing")?;
                            Ok(self.casting_start(owner,skill,target))
                        }else{self.enemy_component_cast_named_target(owner,name,target).ok_or_else(||format!("assigned combat ability {name} missing"))}
                    }
                    Plan::EndGoal => {
                        if let (Some(owner), Some(buff)) = (owner, cx.buff) {
                            if self
                                .enemy_route_movement
                                .goals
                                .get(&owner)
                                .is_some_and(|goal| goal.buff == buff)
                            {
                                let goal = self.enemy_route_movement.goals.remove(&owner).unwrap();
                                if self.world.alive[owner as usize]
                                    && self.world.mover[owner as usize]
                                        .is_some_and(|m| m.plan == goal.plan)
                                {
                                    self.world.mover[owner as usize] = Some(goal.original);
                                    self.world.native_cursor[owner as usize] = goal.cursor;
                                    self.cleanup_place(owner, self.world.pos[owner as usize]);
                                }
                            }
                        }
                        Ok(true)
                    }
                    Plan::TraceAttach(definition) => {
                        let (Some(owner), Some(buff)) = (owner, cx.buff) else {
                            return Ok(false);
                        };
                        if self.enemy_route_movement.traces.contains_key(&owner) {
                            return Err("multiple attached trace controllers unsupported".into());
                        }
                        let original = self.world.mover[owner as usize]
                            .ok_or("trace original route missing")?;
                        let enabled = self
                            .enemy_route_movement
                            .enabled
                            .get(&owner)
                            .copied()
                            .unwrap_or(true);
                        self.enemy_route_movement.traces.insert(
                            owner,
                            crate::enemy_route_movement_lifecycle_hosts::Trace {
                                buff,
                                definition: definition.clone(),
                                original: Some(original),
                                original_cursor: self.world.native_cursor[owner as usize].clone(),
                                temporary: None,
                                target: None,
                                target_position: None,
                                enabled,
                                reached: false,
                            },
                        );
                        self.route_lifecycle_update(owner)
                    }
                    Plan::TraceTick => {
                        let Some(owner) = owner else {
                            return Ok(false);
                        };
                        self.route_lifecycle_update(owner)
                    }
                    Plan::TraceDetach => {
                        let Some(owner) = owner else {
                            return Ok(false);
                        };
                        if self
                            .enemy_route_movement
                            .traces
                            .get(&owner)
                            .is_some_and(|t| Some(t.buff) == cx.buff)
                        {
                            let mut trace =
                                self.enemy_route_movement.traces.remove(&owner).unwrap();
                            self.route_lifecycle_restore(owner, &mut trace);
                            self.enemy_route_movement.targets.remove(&owner);
                        }
                        Ok(true)
                    }
                    Plan::TraceEnable { at, enabled } => {
                        let Some(owner) = self.node_role(cx, *at) else {
                            return Ok(false);
                        };
                        if !self.route_lifecycle_has_trace(owner) {
                            return Err("trace controller ability missing".into());
                        }
                        self.enemy_route_movement.enabled.insert(owner, *enabled);
                        if let Some(mut trace) = self.enemy_route_movement.traces.remove(&owner) {
                            trace.enabled = *enabled;
                            if !enabled {
                                self.route_lifecycle_restore(owner, &mut trace);
                                self.enemy_route_movement.targets.remove(&owner);
                            }
                            self.enemy_route_movement.traces.insert(owner, trace);
                        }
                        Ok(true)
                    }
                    Plan::TraceTarget { source, target } => {
                        let (Some(owner), Some(target)) =
                            (self.node_role(cx, *source), self.node_role(cx, *target))
                        else {
                            return Ok(false);
                        };
                        if !self.route_lifecycle_has_trace(owner) {
                            return Err("trace controller ability missing".into());
                        }
                        if self.enemy_route_movement.enabled.get(&owner) == Some(&false)
                            || !self.world.alive[target as usize]
                            || owner == target
                        {
                            return Ok(false);
                        }
                        self.enemy_route_movement.targets.insert(owner, target);
                        self.route_lifecycle_update(owner)
                    }
                    Plan::TraceReached { at } => {
                        let Some(owner) = self.node_role(cx, *at) else {
                            return Ok(false);
                        };
                        if !self.route_lifecycle_has_trace(owner) {
                            return Err("trace controller ability missing".into());
                        }
                        self.enemy_route_movement.reached.insert(owner);
                        self.enemy_route_movement.targets.remove(&owner);
                        if let Some(mut trace) = self.enemy_route_movement.traces.remove(&owner) {
                            self.route_lifecycle_restore(owner, &mut trace);
                            trace.reached = true;
                            self.enemy_route_movement.traces.insert(owner, trace);
                        }
                        Ok(true)
                    }
                    Plan::Positions {
                        at,
                        cells,
                        key,
                        reachable,
                    } => {
                        let (Some(owner), Some(buff)) = (self.node_role(cx, *at), cx.buff) else {
                            return Ok(false);
                        };
                        let start = World::cell_of(self.world.pos[owner as usize]);
                        let chosen = cells
                            .iter()
                            .copied()
                            .filter(|&c| {
                                self.level
                                    .tile(c)
                                    .is_some_and(|t| !*reachable || t.walkable())
                                    && (!reachable
                                        || crate::route::find_path(&self.level, start, c, true)
                                            .is_some())
                            })
                            .min_by_key(|c| {
                                let p = crate::route::centre(*c);
                                let q = self.world.pos[owner as usize];
                                let x = p.0 - q.0;
                                let y = p.1 - q.1;
                                (x.mul(x) + y.mul(y), c.row, c.col)
                            });
                        let Some(cell) = chosen else {
                            return Ok(false);
                        };
                        self.rt_strings
                            .entry(buff)
                            .or_default()
                            .insert(key.clone(), format!("({},{})", cell.row, cell.col));
                        Ok(true)
                    }
                    Plan::RootString { at, key } => {
                        let (Some(owner), Some(buff)) = (self.node_role(cx, *at), cx.buff) else {
                            return Ok(false);
                        };
                        let c = World::cell_of(self.world.pos[owner as usize]);
                        self.rt_strings
                            .entry(buff)
                            .or_default()
                            .insert(key.clone(), format!("({},{})", c.row, c.col));
                        Ok(true)
                    }
                    Plan::StringEqual { left, right } => {
                        let board = cx
                            .buff
                            .and_then(|b| self.rt_strings.get(&b))
                            .ok_or("position string board missing")?;
                        Ok(board.get(left).ok_or("position string left missing")?
                            == board.get(right).ok_or("position string right missing")?)
                    }
                    Plan::Branch { at, key } => {
                        let Some(owner) = self.node_role(cx, *at) else {
                            return Ok(false);
                        };
                        let index = self.level.branches[key]["phases"][0]["actions"]
                            .as_array()
                            .and_then(|a| a.iter().find(|a| a["actionType"] == 0))
                            .and_then(|a| a["routeIndex"].as_u64())
                            .ok_or("branch runtime route index missing")?
                            as usize;
                        let raw = self
                            .level
                            .extra_routes
                            .get(index)
                            .ok_or("branch extra route missing")?;
                        let route = crate::branch_runtime::decode_route(raw)?;
                        self.route_lifecycle_install(owner, route)?;
                        self.enemy_route_movement.goals.remove(&owner);
                        Ok(true)
                    }
                    Plan::HpFloor { ratio } => {
                        let (Some(owner), Some(info)) = (owner, cx.modk) else {
                            return Ok(false);
                        };
                        // [STUB HpNoLessThanCertainPercentModifier] The boss
                        // can be stopped by blocking. Unblocked escape keeps
                        // the asset's min_hp_ratio until its route transition.
                        if !info.damage
                            || self.world.blocked_by[owner as usize].is_some()
                            || info.value <= Fp::ZERO
                        {
                            return Ok(false);
                        }
                        let allowed = (self.world.hp[owner as usize]
                            - self.world.stats[owner as usize].max_hp.mul(*ratio))
                        .max(Fp::ZERO);
                        let current = self
                            .packet_value
                            .unwrap_or_else(|| info.value.mul(self.packet_scale));
                        if current <= allowed {
                            return Ok(false);
                        }
                        if let Some(value) = self.packet_value.as_mut() {
                            *value = allowed;
                        } else {
                            self.packet_scale = allowed.div(info.value);
                        }
                        Ok(true)
                    }
                    _ => unreachable!(),
                }
            })();
            return match result {
                Ok(value) => value,
                Err(error) => {
                    self.refuse(crate::backend::Mech::Component, error);
                    false
                }
            };
        }
        match plan {
            Plan::Insert {
                source,
                target,
                wait,
                clear,
                map,
                reachable,
                offset,
            } => {
                let result = (|| -> Result<bool, String> {
                    let (Some(source), Some(target)) =
                        (self.node_role(cx, *source), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    if !*clear {
                        return Err("non-clearing checkpoint insertion not hosted".into());
                    }
                    let start = World::cell_of(self.world.pos[target as usize]);
                    let end = if *map {
                        let text = cx
                            .buff
                            .and_then(|b| self.rt_strings.get(&b))
                            .and_then(|v| v.get("location"))
                            .ok_or("route location missing")?;
                        crate::enemy_route_movement_lifecycle_hosts::parse_cell(text)?
                    } else {
                        World::cell_of(self.world.pos[source as usize])
                    };
                    if *reachable
                        && crate::route::find_path(&self.level, start, end, true).is_none()
                    {
                        return Ok(false);
                    }
                    let checkpoints = wait
                        .map(|time| crate::data::Checkpoint {
                            ty: 1,
                            cell: start,
                            time,
                            reach_offset: *offset,
                            reach_distance: Fp::ZERO,
                        })
                        .into_iter()
                        .collect();
                    // [STUB InsertCheckPointInRuntimeRoute] Clear means the
                    // original checkpoints are discarded, including its exit.
                    let route = crate::data::Route {
                        motion_mode: i64::from(self.world.motion[target as usize].path_mode),
                        start,
                        end,
                        checkpoints,
                        allow_diagonal: true,
                        visit_every_tile_center: false,
                        visit_every_node_center: false,
                        visit_every_check_point: true,
                        spawn_offset: (Fp::ZERO, Fp::ZERO),
                        spawn_random_range: (Fp::ZERO, Fp::ZERO),
                    };
                    let original =
                        self.world.mover[target as usize].ok_or("goal original route missing")?;
                    let cursor = self.world.native_cursor[target as usize].clone();
                    let plan = self.route_lifecycle_install(target, route)?;
                    if *map && wait.is_none() {
                        let buff = cx.buff.ok_or("goal Buff owner missing")?;
                        self.enemy_route_movement.goals.insert(
                            target,
                            crate::enemy_route_movement_lifecycle_hosts::Goal {
                                buff,
                                plan,
                                original,
                                cursor,
                            },
                        );
                    }
                    Ok(true)
                })();
                match result {
                    Ok(value) => value,
                    Err(error) => {
                        self.refuse(crate::backend::Mech::Component, error);
                        false
                    }
                }
            }
            Plan::Nearest {
                source,
                target,
                same,
                excluded,
                row,
                col,
            } => {
                let (Some(source), Some(target), Some(buff)) = (
                    self.node_role(cx, *source),
                    self.node_role(cx, *target),
                    cx.buff,
                ) else {
                    return false;
                };
                if !self.world.alive[source as usize] || !self.world.alive[target as usize] {
                    return false;
                }
                let start = World::cell_of(self.world.pos[source as usize]);
                let destination = World::cell_of(self.world.pos[target as usize]);
                if *same && start == destination {
                    return false;
                }
                let Some(cell) = self.route_lifecycle_nearest(
                    self.world.pos[source as usize],
                    self.world.pos[target as usize],
                    excluded,
                ) else {
                    return false;
                };
                let (r, c) = (cell.row, cell.col);
                self.bb_set(buff, *row, r as f32);
                self.bb_set(buff, *col, c as f32);
                true
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        fp::Fp,
        nodes::Role,
    };
    fn field() -> (Battle<NullSink>, Ctx) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        for t in &mut b.level.tiles {
            t.kind = TileKind::Plain;
            t.key = "tile_floor".into();
            t.passable_mask = 1;
        }
        let mut stats = [Fp::ZERO; N_ATTR];
        stats[Attr::MaxHp.idx()] = Fp::from_int(100);
        let source = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(stats));
        let target = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(3), Fp::ONE),
            AttrSet::new(stats),
        );
        b.buffs.ensure_owner(source);
        b.buffs.ensure_owner(target);
        let spec = b.buffs.register(BuffSpec::simple(
            "nearest_text",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let buff = b.add_buff(spec, target, Some(source)).unwrap();
        b.rt_bb.insert(buff, vec![None, None].into_boxed_slice());
        (
            b,
            Ctx {
                buff: Some(buff),
                source: Some(source),
                target: Some(target),
                ..Default::default()
            },
        )
    }
    fn plan() -> Plan {
        Plan::Nearest {
            source: Role::BuffSource,
            target: Role::BuffOwner,
            same: true,
            excluded: "tile_end".into(),
            row: 0,
            col: 1,
        }
    }
    #[test]
    // TEXT AssignNearestReachableTileToBB Blink "传送到攻击者身边": excluded exit, hole and disconnected cells cannot be selected; a missing/dead target and same tile do not trigger.
    fn nearest_respects_current_map_and_real_target_identity() {
        let (mut b, cx) = field();
        let p = plan();
        let buff = cx.buff.unwrap();
        assert!(b.run_route_movement_op(&cx, &p));
        assert_eq!(&*b.rt_bb[&buff], &[Some(1.), Some(3.)]);
        let target = Cell { row: 1, col: 3 };
        let i = (target.row * b.level.width + target.col) as usize;
        b.level.tiles[i].key = "tile_end".into();
        assert!(b.run_route_movement_op(&cx, &p));
        assert_ne!(&*b.rt_bb[&buff], &[Some(1.), Some(3.)]);
        for t in &mut b.level.tiles {
            t.passable_mask = 0;
        }
        assert!(!b.run_route_movement_op(&cx, &p));
        b.world.alive[cx.target.unwrap() as usize] = false;
        assert!(!b.run_route_movement_op(&cx, &p));
        b.world.alive[cx.target.unwrap() as usize] = true;
        b.world.pos[cx.target.unwrap() as usize] = b.world.pos[cx.source.unwrap() as usize];
        assert!(!b.run_route_movement_op(&cx, &p));
    }

    #[test]
    // TEXT enemy_2135_shkrbt BlinkCheck "受到攻击时传送到攻击者身边": ordinary damage events honor blocking, attacker identity and the 30-second cooldown Buff.
    fn ordinary_damage_checker_casts_blink_only_when_unblocked_and_ready() {
        let mut snapshot = crate::c13_tests::basic();
        snapshot.level_id = "Obt/Roguelike/RO6/level_rogue6_2-5".into();
        snapshot.deploy_script.clear();
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
        )
        .unwrap();
        for tile in &mut b.level.tiles {
            tile.kind = TileKind::Plain;
            tile.passable_mask = 1;
            tile.key = "tile_floor".into();
        }
        let template = b
            .level
            .enemies
            .iter()
            .position(|e| e.key == "enemy_2135_shkrbt")
            .unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        let owner = b.world.len() as u32;
        b.spawn_at(
            template,
            route,
            (Fp::ONE, Fp::ONE),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            None,
        );
        assert_eq!(b.world.len(), owner as usize + 1);
        let mut stats = [Fp::ZERO; N_ATTR];
        stats[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let attacker = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(3), Fp::ONE),
            AttrSet::new(stats),
        );
        b.world.unit_meta[attacker as usize].actual_character = true;
        b.world.unit_meta[attacker as usize].native_kind = "Character";
        b.buffs.ensure_owner(attacker);
        b.world.blocked_by[owner as usize] = Some(attacker);
        b.deal_normal_damage_ex(
            attacker,
            owner,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.pos[owner as usize], (Fp::ONE, Fp::ONE));
        assert!(!b
            .buffs
            .contains_enabled(owner, "enemy_shkrbt_cooldown", None));
        b.world.blocked_by[owner as usize] = None;
        b.deal_normal_damage_ex(
            attacker,
            owner,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert!(
            b.enemy_casting_held
                .casts
                .keys()
                .any(|(unit, _)| *unit == owner),
            "actual Blink cast missing: {:?}",
            b.refused
        );
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.pos[owner as usize], b.world.pos[attacker as usize],
            "{:?}",
            b.refused
        );
        assert!(b
            .buffs
            .contains_enabled(owner, "enemy_shkrbt_cooldown", Some(owner)));
        let cooldown = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&buff| {
                !b.buffs.insts[buff as usize].finished
                    && b.buffs.spec_of(buff).key == "enemy_shkrbt_cooldown"
            })
            .unwrap();
        assert_eq!(b.buffs.spec_of(cooldown).life, Some(Fp::from_int(30)));
        b.cleanup_place(owner, (Fp::ONE, Fp::ONE));
        b.world.pos[attacker as usize] = (Fp::from_int(4), Fp::ONE);
        b.deal_normal_damage_ex(
            attacker,
            owner,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.pos[owner as usize], (Fp::ONE, Fp::ONE));
        b.remove_buff(cooldown, "text_cooldown_finished");
        b.flush_finished_buffs_native(owner);
        b.deal_normal_damage_ex(
            attacker,
            owner,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.pos[owner as usize], b.world.pos[attacker as usize]);
    }
    #[test]
    // TEXT enemy_2071_skzdny death "被击倒后生成不移动的残骸": seven-second birth, then the authored 99999-second wait replaces the parent's route.
    fn death_child_wait_clears_route_and_keeps_authored_delay() {
        use crate::{
            prefab::PrefabBuff,
            world::{EnemyComp, Mover},
        };
        let (mut b, cx) = field();
        let host = cx.source.unwrap();
        let attacker = cx.target.unwrap();
        b.world.enemy[host as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.mover[host as usize] = Some(Mover {
            plan: 0,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        let key = b.level.enemies[0].key.clone();
        b.level.summon_index.push((key.clone(), 0));
        let pb = PrefabBuff {
            key: "skzdny_t[death]".into(),
            template: "skzdny_t[death]".into(),
            life_type: 2,
            max_stack: 1,
            max_valid_stack: -1,
            override_on_event_priority: Some(false),
            on_event_priority: Some(serde_json::json!(0)),
            bb: vec![("enemy_key".into(), 0., Some(key))],
            ..Default::default()
        };
        let cb = crate::enemy_passive_blackboard::bind_buff(&pb, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        b.add_buff(spec, host, Some(host));
        b.sched.wave_live += 1;
        b.live_enemies.push(host);
        let before = b.world.len();
        b.deal_normal_damage_ex(
            attacker,
            host,
            Fp::from_int(1000),
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert!(!b.world.alive[host as usize]);
        assert_eq!(b.world.len(), before);
        b.play_time = Fp::from_data(6.9);
        b.casting_cleanup_tick();
        assert_eq!(b.world.len(), before);
        b.play_time = Fp::from_int(7);
        b.casting_cleanup_tick();
        assert_eq!(b.world.len(), before + 1, "{:?}", b.refused);
        let child = before as u32;
        let mover = b.world.mover[child as usize].unwrap();
        assert_ne!(
            mover.plan,
            0,
            "refusals={:?}; child Buffs={:?}",
            b.refused,
            b.buffs.by_owner[child as usize]
                .iter()
                .map(|&id| (&b.buffs.spec_of(id).key, &b.buffs.spec_of(id).graph))
                .collect::<Vec<_>>()
        );
        assert_eq!(b.world.host[child as usize], Some(host));
        assert!(b.plans[mover.plan as usize]
            .as_ref()
            .unwrap()
            .steps
            .iter()
            .any(|s| matches!(s,crate::route::Step::WaitSeconds(t)if *t==Fp::from_int(99999))));
        let position = b.world.pos[child as usize];
        b.move_enemy(child);
        b.play_time += Fp::ONE;
        b.move_enemy(child);
        assert_eq!(b.world.pos[child as usize], position);
        assert!(b.world.alive[child as usize]);
        assert!(b.sched.unmanaged.contains(&child));
        assert!(!b.enemy_blocks_finish(child), "native unmanaged death summon is not in m_managedFinalEnemies");
    }

    #[test]
    // TEXT enemy_1348_rllamb Boom[tplamb] "被击倒后分裂": one real tplamb follows the source route with a 0.3-tile scatter bound, and a live owner does not spawn a child.
    fn reversed_scatter_spawns_one_authored_child_on_actual_death() {
        use crate::world::{EnemyComp, Mover};
        let mut snapshot = crate::c13_tests::basic();
        snapshot.level_id = "Obt/Roguelike/RO6/level_rogue6_c-1-b".into();
        snapshot.deploy_script.clear();
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
        )
        .unwrap();
        for tile in &mut b.level.tiles {
            tile.passable_mask = 1;
            tile.kind = TileKind::Plain;
        }
        let template = b
            .level
            .enemies
            .iter()
            .position(|t| t.key == "enemy_1348_rllamb")
            .unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        let cb = b.level.enemies[template]
            .comp
            .abilities
            .iter()
            .find_map(|a| match &a.kind {
                crate::component::CKind::Passive { buffs } if a.path.ends_with("/Boom[tplamb]") => {
                    buffs.first().cloned()
                }
                _ => None,
            })
            .unwrap();
        let mut stats = [Fp::ZERO; N_ATTR];
        stats[Attr::MaxHp.idx()] = Fp::from_int(100);
        let host = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(stats));
        let attacker = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(2), Fp::ONE),
            AttrSet::new(stats),
        );
        b.buffs.ensure_owner(host);
        b.buffs.ensure_owner(attacker);
        b.world.enemy[host as usize] = Some(EnemyComp {
            template: template as u16,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.mover[host as usize] = Some(Mover {
            plan: route as u16,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        b.live_enemies.push(host);
        b.sched.wave_live += 1;
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        b.add_buff(spec, host, Some(host));
        assert!(b.pending_summons.is_empty());
        b.deal_normal_damage_ex(
            attacker,
            host,
            Fp::from_int(1000),
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.pending_summons.len(), 1);
        assert_eq!(b.pending_summons[0].roll, Some(Fp::from_f32(0.3)));
        let before = b.world.len();
        b.sched.done = true;
        b.phase_scheduler();
        assert_eq!(b.world.len(), before + 1);
        let child = before as u32;
        assert_eq!(b.world.unit_meta[child as usize].id, "enemy_1345_tplamb");
        assert_eq!(b.world.host[child as usize], Some(host));
        assert_eq!(b.world.mover[child as usize].unwrap().plan, route as u16);
        let position = b.world.pos[child as usize];
        let bound = Fp::from_f32(0.3);
        assert!((position.0 - Fp::ONE).abs() <= bound && (position.1 - Fp::ONE).abs() <= bound);
    }
    fn controlled_enemy(level: &str, enemy: &str) -> (Battle<NullSink>, u32) {
        let mut snapshot = crate::c13_tests::basic();
        snapshot.level_id = level.into();
        snapshot.deploy_script.clear();
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
        )
        .unwrap();
        let template = b.level.enemies.iter().position(|t| t.key == enemy).unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        let start = b
            .level
            .tiles
            .iter()
            .enumerate()
            .find(|(_, t)| t.walkable() && t.kind != TileKind::Hole)
            .map(|(i, _)| {
                crate::route::centre(Cell {
                    row: i as i32 / b.level.width,
                    col: i as i32 % b.level.width,
                })
            })
            .unwrap();
        let owner = b.world.len() as u32;
        b.spawn_at(
            template,
            route,
            start,
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            None,
        );
        assert_eq!(b.world.len(), owner as usize + 1, "{:?}", b.refused);
        (b, owner)
    }
    fn plain_target(b: &mut Battle<NullSink>, position: (Fp, Fp), trap: bool) -> u32 {
        let mut stats = [Fp::ZERO; N_ATTR];
        stats[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let target = b.world.spawn(Side::Ally, 1, position, AttrSet::new(stats));
        b.buffs.ensure_owner(target);
        if trap {
            b.world.unit_meta[target as usize].native_kind = "Trap";
            b.world.unit_meta[target as usize].category = 2;
        }
        target
    }
    #[test]
    // TEXT SimpleTraceTargetAbility target "自动往火灶/废弃火灶移动": selector marks decide identity, the 0.3-second search changes targets, and loss/detach restores the original route.
    fn food_trace_uses_marked_stove_and_cleans_changed_or_lost_targets() {
        for (enemy, key) in [
            ("enemy_10059_cjgfod", "trap_cjgtow[mark]"),
            ("enemy_10060_cjbfod", "trap_cjbtow[mark]"),
        ] {
            let (mut b, owner) = controlled_enemy("Obt/Roguelike/RO5/level_rogue5_6-1", enemy);
            let original = b.enemy_route_movement.traces[&owner].original.unwrap().plan;
            let start = b.world.pos[owner as usize];
            let end = b
                .route_lifecycle_nearest(start, (Fp::from_int(100), Fp::from_int(100)), "")
                .unwrap();
            let marked = plain_target(&mut b, crate::route::centre(end), true);
            let decoy = plain_target(&mut b, start, true);
            let spec =
                b.buffs
                    .register(BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]));
            let mark = b.add_buff(spec, marked, None).unwrap();
            for _ in 0..11 {
                b.tick_buffs(owner);
            }
            assert_eq!(
                b.enemy_route_movement.traces[&owner].target,
                Some(marked),
                "{enemy}: {:?}",
                b.refused
            );
            assert_ne!(b.enemy_route_movement.traces[&owner].target, Some(decoy));
            assert_eq!(
                b.enemy_route_movement.traces[&owner].definition.interval,
                Fp::from_f32(0.3)
            );
            assert_ne!(b.world.mover[owner as usize].unwrap().plan, original);
            b.move_enemy(owner);
            assert_ne!(
                b.world.pos[owner as usize], start,
                "pursuit must actually move"
            );
            b.remove_buff(mark, "text_stove_mark_removed");
            b.flush_finished_buffs_native(marked);
            for _ in 0..11 {
                b.tick_buffs(owner);
            }
            assert_eq!(b.enemy_route_movement.traces[&owner].target, None);
            assert_eq!(b.world.mover[owner as usize].unwrap().plan, original);
            b.add_buff(spec, decoy, None);
            for _ in 0..11 {
                b.tick_buffs(owner);
            }
            assert_eq!(b.enemy_route_movement.traces[&owner].target, Some(decoy));
            b.world.alive[decoy as usize] = false;
            b.owner_finish_events(decoy, crate::world::finish::WITHDRAW);
            assert_eq!(b.enemy_route_movement.traces[&owner].target, None);
            assert_eq!(b.world.mover[owner as usize].unwrap().plan, original);
            b.add_buff(spec, marked, None);
            for _ in 0..11 {
                b.tick_buffs(owner);
            }
            assert_eq!(b.enemy_route_movement.traces[&owner].target, Some(marked));
            let buff = b.enemy_route_movement.traces[&owner].buff;
            b.remove_buff(buff, "text_detach");
            b.flush_finished_buffs_native(owner);
            assert!(!b.enemy_route_movement.traces.contains_key(&owner));
            assert_eq!(b.world.mover[owner as usize].unwrap().plan, original);
        }
    }
    #[test]
    // TEXT enemy_1571_mirbst RunController "寻找并攻击对自身造成伤害的单位；持续一定时间后退出狂怒状态并尝试逃跑": actual damage source changes pursuit, a finished controller clears it, and the map's branch owns the ten-second disappearance.
    fn boss_damage_trace_and_run_hole_use_real_callbacks_and_branch_route() {
        let (mut b, owner) =
            controlled_enemy("Obt/Roguelike/RO6/level_rogue6_c-4", "enemy_1571_mirbst");
        let start = b.world.pos[owner as usize];
        let destination = b
            .route_lifecycle_nearest(start, (Fp::from_int(100), Fp::from_int(100)), "")
            .unwrap();
        let first = plain_target(&mut b, crate::route::centre(destination), false);
        let second = plain_target(&mut b, start, false);
        for source in [first, second] {
            b.deal_normal_damage_ex(
                source,
                owner,
                Fp::ONE,
                crate::data::DamageType::True,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
            assert_eq!(
                b.enemy_route_movement.traces[&owner].target,
                Some(source),
                "{:?}",
                b.refused
            );
        }
        b.world.alive[second as usize] = false;
        b.owner_finish_events(second, crate::world::finish::WITHDRAW);
        assert_eq!(b.enemy_route_movement.traces[&owner].target, None);
        let controller = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| b.buffs.spec_of(id).key == "mirbst_t[run_controller]")
            .unwrap();
        assert_eq!(b.buffs.spec_of(controller).life, Some(Fp::from_int(120)));
        b.deal_normal_damage_ex(
            first,
            owner,
            Fp::ONE,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.enemy_route_movement.traces[&owner].target, Some(first));
        b.remove_buff(controller, "time_up");
        b.flush_finished_buffs_native(owner);
        assert!(!b.enemy_route_movement.traces[&owner].enabled);
        assert!(b.enemy_route_movement.targets.get(&owner).is_none());
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 1);
        let goal = b
            .enemy_route_movement
            .goals
            .get(&owner)
            .expect("run-to-hole must own its actual destination")
            .clone();
        let end = b.level.routes[goal.plan as usize].as_ref().unwrap().end;
        assert!(b.level.tile(end).unwrap().walkable());
        b.cleanup_place(owner, crate::route::centre(end));
        let lives = b.life;
        b.move_enemy(owner);
        assert!(b.world.alive[owner as usize]);
        assert_eq!(b.life, lives, "route target is not a map exit");
        for _ in 0..4 {
            b.tick_buffs(owner);
        }
        assert!(
            !b.enemy_route_movement.goals.contains_key(&owner),
            "{:?}",
            b.refused
        );
        let route = b.level.routes[b.world.mover[owner as usize].unwrap().plan as usize]
            .as_ref()
            .unwrap();
        assert_eq!(route.checkpoints[0].ty, 5);
        assert_eq!(route.checkpoints[1].time, Fp::from_int(10));
        assert_eq!(route.checkpoints[2].ty, 6);
        b.move_enemy(owner);
        assert!(b.world.disappeared[owner as usize]);
        b.enemy_hidden_tick(owner);
        let until = b.world.mover[owner as usize].unwrap().wait_until.unwrap();
        assert_eq!(until - b.play_time, Fp::from_int(10));
        b.play_time = until - Fp::ONE;
        b.enemy_hidden_tick(owner);
        assert!(b.world.disappeared[owner as usize]);
        b.play_time = until;
        b.enemy_hidden_tick(owner);
        assert!(!b.world.disappeared[owner as usize]);
        assert_eq!(
            b.world.comp[owner as usize].as_ref().unwrap().mode,
            2,
            "{:?}",
            b.refused
        );
    }
    #[test]
    // TEXT enemy_1571_mirbst min_hp_ratio "生命阈值与阻挡条件": blocked damage can cross 20%; an unblocked escape clamps to the authored threshold and removes its derived invincibility with the controller.
    fn hp_floor_is_conditional_and_derived_protection_cleans_up() {
        let (mut b, owner) =
            controlled_enemy("Obt/Roguelike/RO6/level_rogue6_c-4", "enemy_1571_mirbst");
        let position = b.world.pos[owner as usize];
        let source = plain_target(&mut b, position, false);
        let full = b.world.stats[owner as usize].max_hp;
        let before = full.mul(Fp::from_ratio(1, 4));
        let damage = full.mul(Fp::from_ratio(1, 10));
        b.world.hp[owner as usize] = before;
        b.world.blocked_by[owner as usize] = Some(source);
        b.deal_normal_damage_ex(
            source,
            owner,
            damage,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.hp[owner as usize], before - damage);
        assert!(!b
            .buffs
            .contains_enabled(owner, "mirbst_t[invincible]", None));
        b.world.hp[owner as usize] = before;
        b.world.blocked_by[owner as usize] = None;
        b.deal_normal_damage_ex(
            source,
            owner,
            damage,
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        let expected = full.mul(Fp::from_f32(0.2));
        assert!(
            (b.world.hp[owner as usize] - expected).abs() <= Fp::from_raw(16),
            "{:?} {:?}",
            b.world.hp[owner as usize],
            b.refused
        );
        assert!(b
            .buffs
            .contains_enabled(owner, "mirbst_t[invincible]", Some(owner)));
        let guard = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| b.buffs.spec_of(id).key == "mirbst_t[hp_ratio_ctrl]")
            .unwrap();
        b.remove_buff(guard, "text_mode_detach");
        b.flush_finished_buffs_native(owner);
        assert!(!b
            .buffs
            .contains_enabled(owner, "mirbst_t[invincible]", None));
    }
    #[test]
    // TEXT enemy_1571_mirbst ThrowStone "向全场对自身造成最多伤害的单位造成物理伤害并造成晕眩": contribution order uses settled damage, excludes traps, delivers 150% ATK and ten-second stun, and loses dead/removed recorder targets.
    fn throw_stone_uses_real_damage_contributions_and_actual_payload() {
        use crate::{attributes::FormulaItem, data::DamageType, enemy_skill::EnemySkillImpl};
        let (mut b, owner) =
            controlled_enemy("Obt/Roguelike/RO6/level_rogue6_c-4", "enemy_1571_mirbst");
        b.cost = 99;
        let mut characters = Vec::new();
        for ti in 0..2 {
            let mask = if b.ops[ti].melee { 1 } else { 2 };
            let cell = b
                .level
                .tiles
                .iter()
                .enumerate()
                .find(|(i, t)| t.buildable & mask != 0 && b.op_at_cell[*i].is_none())
                .map(|(i, _)| Cell {
                    row: i as i32 / b.level.width,
                    col: i as i32 % b.level.width,
                })
                .unwrap();
            let paid = b.ops[ti].cost;
            let unit = b.deploy_squad_unit(ti, cell, crate::snapshot::Direction::Right, paid);
            characters.push(unit);
            let defense = b.world.stats[unit as usize].def;
            let spec = b.buffs.register(BuffSpec::simple(
                "stone_text_defender",
                SourceKind::EnemyTalent,
                None,
                vec![
                    (Attr::MaxHp, FormulaItem::Addition, Fp::from_int(100000)),
                    (Attr::Def, FormulaItem::Addition, -defense),
                ],
            ));
            b.add_buff(spec, unit, None);
            b.world.hp[unit as usize] = b.world.stats[unit as usize].max_hp;
            assert_eq!(b.world.stats[unit as usize].def, Fp::ZERO);
        }
        let position = b.world.pos[owner as usize];
        let trap = plain_target(&mut b, position, true);
        for (source, damage) in [(characters[0], 250), (characters[1], 100), (trap, 1000)] {
            b.deal_normal_damage_ex(
                source,
                owner,
                Fp::from_int(damage),
                DamageType::True,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
        }
        let template = b.world.enemy[owner as usize].unwrap().template as usize;
        let (skill, plan) = b.level.enemies[template]
            .skills
            .iter()
            .enumerate()
            .find_map(|(i, s)| match s {
                EnemySkillImpl::CastingBuff { plan } if plan.prefab_key == "ThrowStone" => {
                    Some((i, plan.clone()))
                }
                _ => None,
            })
            .unwrap();
        let selector = plan.selector.as_ref().unwrap();
        assert_eq!(
            b.find_selector_targets_rng(owner, owner, selector, &[])
                .unwrap(),
            vec![characters[0]]
        );
        b.deal_normal_damage_ex(
            characters[1],
            owner,
            Fp::from_int(300),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(
            b.find_selector_targets_rng(owner, owner, selector, &[])
                .unwrap(),
            vec![characters[1]]
        );
        let controller = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "mirbst_t[run_controller]"
            })
            .unwrap();
        b.remove_buff(controller, "time_up");
        b.flush_finished_buffs_native(owner);
        b.comp_switch_mode(owner, 2, "text_second_form");
        assert_eq!(
            b.world.comp[owner as usize].as_ref().unwrap().mode,
            2,
            "{:?}",
            b.refused
        );
        assert_eq!(plan.damage, Some((DamageType::Physical, Fp::from_f32(1.5))));
        let before = [
            b.world.hp[characters[0] as usize],
            b.world.hp[characters[1] as usize],
        ];
        let expected = b.world.stats[owner as usize].atk.mul(Fp::from_f32(1.5));
        assert!(b.casting_start(owner, skill, None), "{:?}", b.refused);
        for _ in 0..600 {
            b.play_time += b.dt;
            b.enemy_casting_tick(owner);
            b.projectiles_tick();
            if b.world.hp[characters[1] as usize] < before[1] {
                break;
            }
        }
        assert_eq!(b.world.hp[characters[0] as usize], before[0]);
        assert_eq!(
            before[1] - b.world.hp[characters[1] as usize],
            expected,
            "{:?}",
            b.refused
        );
        let stun = b.buffs.by_owner[characters[1] as usize]
            .iter()
            .copied()
            .find(|&id| !b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key == "stun")
            .expect("actual target stun missing");
        assert_eq!(b.buffs.insts[stun as usize].source, Some(owner));
        assert_eq!(b.buffs.spec_of(stun).life, Some(Fp::from_int(10)));
        for _ in 0..301 {
            b.tick_buffs(characters[1]);
        }
        assert!(!b.buffs.contains_enabled(characters[1], "stun", None));
        assert!(b.withdraw_node(characters[1], false, true, false));
        assert_eq!(
            b.find_selector_targets_rng(owner, owner, selector, &[])
                .unwrap(),
            vec![characters[0]]
        );
        let recorder = b.buffs.by_owner[owner as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "mirbst_a[record_damage]"
            })
            .unwrap();
        b.remove_buff(recorder, "text_recorder_finish");
        b.flush_finished_buffs_native(owner);
        assert!(b
            .find_selector_targets_rng(owner, owner, selector, &[])
            .unwrap_err()
            .contains("recorder Buff"));
    }
    fn live_buff(b: &Battle<NullSink>, owner:u32, key:&str)->Option<u32>{
        b.buffs.by_owner[owner as usize].iter().copied().find(|&id|!b.buffs.insts[id as usize].finished && b.buffs.insts[id as usize].enabled && b.buffs.spec_of(id).key==key)
    }
    fn clocks(b:&mut Battle<NullSink>, owner:u32, count:usize){
        for _ in 0..count {b.play_time+=b.dt;b.tick_buffs(owner);b.flush_finished_buffs_native(owner);}
    }
    #[test]
    // TEXT enemy_10056_cjfish_2 Log "落穴": ordinary hole entry records exactly one actual enemy before removal; same tile and flight do not count.
    fn actual_hole_entry_records_before_enemy_cleanup(){
        let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO5/level_rogue5_6-1","enemy_10056_cjfish_2");
        assert!(live_buff(&b,owner,"enemy_cjfish_log").is_some(),"{:?}",b.level.enemies[b.world.enemy[owner as usize].unwrap().template as usize].comp.abilities.iter().filter(|a|a.path.contains("Ability0")).collect::<Vec<_>>());
        let from=World::cell_of(b.world.pos[owner as usize]);
        let hole=Cell{row:from.row,col:from.col+1};let index=(hole.row*b.level.width+hole.col)as usize;
        b.level.tiles[index].kind=TileKind::Hole;
        assert!(!b.hole_fall(owner,from));assert!(!b.extra_battle_info.contains_key(&("enemy_10056_cjfish_2".into(),"falldown".into())));
        b.change_motion_mode(owner,1,false);b.cleanup_place(owner,crate::route::centre(hole));
        assert!(b.world.alive[owner as usize]);assert!(!b.extra_battle_info.contains_key(&("enemy_10056_cjfish_2".into(),"falldown".into())));
        b.change_motion_mode(owner,0,false);b.update_enemy_current_tile(owner,true);
        assert!(!b.world.alive[owner as usize]);
        assert_eq!(b.extra_battle_info.get(&("enemy_10056_cjfish_2".into(),"falldown".into())),Some(&1),"{:?}; {:?}",b.extra_battle_info,b.refused);
        assert_eq!(b.fell,1);assert!(!b.hole_fall(owner,from));assert_eq!(b.fell,1);
    }
    #[test]
    // TEXT enemy_10045_parrot_2 StateController "失去近地悬浮后会晕眩8秒": real freeze dirty notification marks once, thaw emits the authored stun trigger and clears its mark.
    fn freeze_dirty_and_thaw_drive_actual_flight_controller(){
        let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO6/level_rogue6_5-5","enemy_10045_parrot_2");
        assert!(live_buff(&b,owner,"parrot_frozen[mark]").is_none());
        let frozen=b.literal_cc_status(owner,owner,"frozen",Fp::ONE).unwrap();
        let mark=live_buff(&b,owner,"parrot_frozen[mark]").expect("freeze must signal normal Buff listeners");
        assert_eq!(b.buffs.insts[mark as usize].owner,owner);
        clocks(&mut b,owner,4);
        assert!(live_buff(&b,owner,"parrot_stun[trigger]").is_none());
        assert_eq!(live_buff(&b,owner,"parrot_frozen[mark]"),Some(mark));
        b.remove_buff(frozen,"text_thaw");b.flush_finished_buffs_native(owner);
        clocks(&mut b,owner,2);
        assert!(live_buff(&b,owner,"parrot_frozen[mark]").is_none());
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,2,"{:?}",b.refused);
        let stun=live_buff(&b,owner,"parrot_stun").expect("lost-flight stun");
        assert_eq!(b.buffs.spec_of(stun).life,Some(Fp::from_int(8)));
        clocks(&mut b,owner,241);
        assert!(live_buff(&b,owner,"parrot_stun").is_none());
    }
    #[test]
    // TEXT enemy_10108_mjclun_2 Sword "每3秒攻击力和攻击范围提升，最多叠加30层；每攻击3次减少1层": actual completed attacks peel one stack, not attack start or hits, and remove the below-eight-stack effect.
    fn moon_growth_and_three_completed_attacks_peel_real_stack(){
        let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO6/level_rogue6_d-1","enemy_10108_mjclun_2");
        clocks(&mut b,owner,92);assert!(live_buff(&b,owner,"enemy_mjclun[stack]").is_none());
        let moon=b.buffs.register(BuffSpec::simple("act45side_enemy[attack_spped]",SourceKind::EnemyTalent,None,vec![]));
        let moon=b.add_buff(moon,owner,Some(owner)).unwrap();
        let controller=live_buff(&b,owner,"enemy_mjclun_in_moon").unwrap();assert_eq!(b.buffs.spec_of(controller).graph.as_ref().unwrap().trigger.unwrap().1,Fp::from_int(3));
        clocks(&mut b,owner,91);assert_eq!(b.buffs.insts[live_buff(&b,owner,"enemy_mjclun[stack]").unwrap() as usize].stack,1);
        clocks(&mut b,owner,91*30);
        let stack=live_buff(&b,owner,"enemy_mjclun[stack]").expect("moon stack");
        assert_eq!(b.buffs.insts[stack as usize].stack,30);
        let mods=&b.buffs.spec_of(stack).mods;
        assert!(mods.iter().any(|m|m.0==Attr::Atk && m.2==Fp::from_f32(0.05)));
        assert!(mods.iter().any(|m|m.0==Attr::AbilityRangeForwardExtend && m.2==Fp::from_f32(0.05)));
        assert!(live_buff(&b,owner,"enemy_mjclun[fx_talent]").is_some());
        b.remove_buff(moon,"text_dark");b.flush_finished_buffs_native(owner);
        let pos=b.world.pos[owner as usize];let target=plain_target(&mut b,pos,false);b.world.hp[target as usize]=Fp::from_int(1000000);
        b.enemy_strike_begin(owner,target,0);assert_eq!(b.buffs.insts[stack as usize].stack,30);
        for hit in 1..=3 {b.enemy_strike(owner,target,0,false,crate::data::DamageType::Physical,crate::systems::combat::EnemyProj::Key(None),false);assert_eq!(b.buffs.insts[stack as usize].stack,if hit<3{30}else{29});}
        for _ in 0..(22*3){b.enemy_strike(owner,target,0,false,crate::data::DamageType::Physical,crate::systems::combat::EnemyProj::Key(None),false);}
        assert_eq!(b.buffs.insts[stack as usize].stack,7);
        assert!(live_buff(&b,owner,"enemy_mjclun[fx_talent]").is_none());
    }
    #[test]
    // TEXT enemy_10114_ymgsld Shield "持有8000屏障，失衡后失去屏障且防御力降低50%": real impulse end marks once then the ordinary skill changes mode and removes the old shield.
    fn actual_unbalance_end_removes_shield_and_halves_defence(){
        let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO6/level_rogue6_d-1","enemy_10114_ymgsld");
        let shield=live_buff(&b,owner,"ymgsld_m0_t[shield]").unwrap();
        let graph=b.buffs.spec_of(shield).graph.as_ref().unwrap();
        let dynamic=graph.rt_keys.iter().position(|k|k=="dynamic").unwrap();
        assert_eq!(b.rt_bb[&shield][dynamic],Some(8000.));
        let pos=b.world.pos[owner as usize];let source=plain_target(&mut b,pos,false);
        b.literal_cc_shift(source,owner,Fp::from_int(10),false);
        assert!(live_buff(&b,owner,"ymgsld_m0_t[switch_mark]").is_none());
        b.play_time+=Fp::from_f32(0.49);b.tick_crowd_displacement();
        assert!(live_buff(&b,owner,"ymgsld_m0_t[switch_mark]").is_none());
        b.play_time+=Fp::from_f32(0.02);b.tick_crowd_displacement();
        assert!(live_buff(&b,owner,"ymgsld_m0_t[switch_mark]").is_some(),"{:?}",b.refused);
        for _ in 0..65 {b.play_time+=b.dt;b.tick_buffs(owner);b.enemy_casting_tick(owner);}
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,1,"{:?}",b.refused);
        assert!(live_buff(&b,owner,"ymgsld_m0_t[shield]").is_none());
        assert!(b.buffs.by_owner[owner as usize].iter().any(|&id|!b.buffs.insts[id as usize].finished&&b.buffs.spec_of(id).mods.iter().any(|m|m.0==Attr::Def&&m.2==Fp::from_f32(-0.5))));
    }
    #[test]
    // TEXT enemy_10116_ymgtop_2 EndRotate "失衡时停止旋转": one-second protection prevents early exit, later real impulse end restores default mode and casts the authored EndAnim on the same owner.
    fn rotation_exit_honors_protection_and_casts_real_end_animation(){
        let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO6/level_rogue6_d-1","enemy_10116_ymgtop_2");
        b.comp_switch_mode(owner,1,"text_rotate");
        let protect=live_buff(&b,owner,"ymgtop_t[protection]").unwrap();assert_eq!(b.buffs.spec_of(protect).life,Some(Fp::ONE));
        let pos=b.world.pos[owner as usize];let source=plain_target(&mut b,pos,false);
        b.literal_cc_shift(source,owner,Fp::from_int(10),false);b.play_time+=Fp::from_f32(0.51);b.tick_crowd_displacement();
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,1);
        clocks(&mut b,owner,32);assert!(live_buff(&b,owner,"ymgtop_t[protection]").is_none());
        b.literal_cc_shift(source,owner,Fp::from_int(10),false);b.play_time+=Fp::from_f32(0.51);b.tick_crowd_displacement();
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,0,"{:?}",b.refused);
        assert!(b.enemy_casting_held.casts.iter().any(|((uid,_),cast)|*uid==owner&&cast.plan.path.ends_with("/EndAnim")),"{:?}",b.refused);
        assert!(live_buff(&b,owner,"ymgtop_m1_t[end_rotate]").is_none());
    }
    #[test]
    // TEXT enemy_1539_reid Rush2 "前方路径有我方单位时冲刺，移速+200%，持续4.5秒": both forms use the real forward checkpoint chain, exclude off-route/dead enemies, and restore their own form on expiry.
    fn both_rush_forms_follow_forward_path_and_restore_after_duration(){
        for mode in [0,2] {
            let (mut b,owner)=controlled_enemy("Obt/Roguelike/RO4/level_rogue4_d-1","enemy_1539_reid");
            if mode!=0{b.comp_switch_mode(owner,mode,"text_reborn");}
            let (at,next)=b.level.tiles.iter().enumerate().find_map(|(i,t)|{let at=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};let next=Cell{row:at.row,col:at.col+1};(t.walkable()&&b.level.tile(next).is_some_and(|t|t.walkable()&&t.kind!=TileKind::Hole)).then_some((at,next))}).unwrap();
            let mut authored=b.level.routes[0].as_ref().unwrap().clone();authored.start=at;authored.end=next;authored.motion_mode=0;authored.checkpoints.clear();authored.spawn_offset=(Fp::ZERO,Fp::ZERO);authored.spawn_random_range=(Fp::ZERO,Fp::ZERO);
            let route=crate::route::compile_with(&b.level,&authored,crate::route::CompileOpts{native_route:true,native_tile_cost:true,native_tile_obstacle:true,..Default::default()}).unwrap();
            let segment=route.native.as_ref().unwrap().segments[0].as_ref().unwrap();assert_ne!(segment.safe_next(crate::native_path_source::Cell{row:at.row,col:at.col}),crate::native_path_source::Cell{row:at.row,col:at.col});
            let plan=b.plans.len();b.plans.push(Some(route));b.level.routes.push(Some(authored));b.plan_refusals_done.push(false);
            b.cleanup_place(owner,crate::route::centre(at));let mover=b.world.mover[owner as usize].as_mut().unwrap();mover.plan=plan as u16;mover.step=0;
            let off=plain_target(&mut b,(Fp::from_int(-100),Fp::from_int(-100)),false);
            assert!(b.route_lifecycle_forward_targets(owner,Fp::from_f32(1.5)).unwrap().is_empty());
            let target=plain_target(&mut b,crate::route::centre(next),false);
            assert_eq!(b.route_lifecycle_forward_targets(owner,Fp::from_f32(1.5)).unwrap(),vec![target]);
            b.world.alive[target as usize]=false;assert!(b.route_lifecycle_forward_targets(owner,Fp::from_f32(1.5)).unwrap().is_empty());b.world.alive[target as usize]=true;
            for _ in 0..35{b.play_time+=b.dt;b.enemy_casting_tick(owner);b.tick_buffs(owner);}
            assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,mode+1,"{:?}",b.refused);
            let rush=b.buffs.by_owner[owner as usize].iter().copied().find(|&id|!b.buffs.insts[id as usize].finished&&b.buffs.spec_of(id).mods.iter().any(|m|m.0==Attr::MoveSpeed&&m.2==Fp::from_int(2))).unwrap();
            assert_eq!(b.buffs.spec_of(rush).life,Some(Fp::from_f32(4.5)));
            b.world.alive[target as usize]=false;b.world.alive[off as usize]=false;
            clocks(&mut b,owner,136);
            assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,mode,"{:?}",b.refused);
            assert!(b.buffs.insts[rush as usize].finished);
        }
    }

}
