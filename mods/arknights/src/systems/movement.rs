//! Enemy movement, blocking, reaching the exit (backends `MoveSpeed`,
//! `Checkpoint*`, `BlockDetect`, `EnemyBlockCost`, `BlockRelease`,
//! `ReachExit`).

use crate::battle::Battle;
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::route::{self, Step};
use crate::world::{Uid, World};

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_update(&mut self, uid: Uid) {
        let u = uid as usize;
        self.element_update(uid);if !self.world.alive[u]{return;}
        if self.enemy_transport_is_passenger(uid) || self.enemy_transport_is_casting(uid) {
            // [STUB DurBusAbility] The held transport slot has no walking
            // FSM work, but its real Entity BuffContainer and recovery tick.
            if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
            return;
        }
        // [STUB TakeExtraEnemy] A linked candle has no movement/attack AI.
        if self.world.unit_meta[u].predefined && !self.world.unit_meta[u].actual_character && self.world.unit_meta[u].token_host.is_some(){
            if self.entity_tick_order_enabled(){self.entity_after_fsm(uid);}return;
        }
        if self.world.talent[u].is_some() {
            self.talent_update(uid);
            if !self.world.alive[u] {
                return;
            }
        }
        if self.world.comp[u].is_some() {
            self.comp_update(uid);
        }
        if self.entity_tick_order_enabled() && self.enemy_bounce_physics.bodies.contains_key(&uid) {
            // The body moves in Physics2D.Simulate, after every unit's
            // Entity.OnTick (BattleController.OnTick ): its Buffs
            // (a birth force's deferred ON_BUFF_START too) act first.
            if self.world.alive[u] { self.entity_after_fsm(uid); }
            self.enemy_bounce_physics.due.push(uid);
            return;
        }
        if self.bounce_update(uid) {
            return;
        }
        // C8 cooldown enemy skills (EnemySkill.Tick runs before the
        // stun gate; CheckAvailable itself checks the stun).
        // [STUB BuffDuringCastingFixed] A running literal cast owns this
        // frame's FSM action slot. Cross the existing Entity boundary before
        // its ability tick, exactly as the ordinary ATTACK/COMBAT states do.
        let held_cast = self.enemy_casting_held.casts.iter().any(|((owner,_),cast)|*owner==uid&&cast.plan.blocks_movement());
        if held_cast {
            if self.entity_tick_order_enabled() && !self.entity_after_fsm(uid) { return; }
            self.enemy_casting_tick(uid);
            self.enemy_casting_trace_tick(uid);
            return;
        }
        self.headshot_prepare_mode(uid);
        // Readiness may select a new automatic action. Its first cast frame
        // starts in the FSM slot, then only Buff/recovery runs this frame.
        self.enemy_casting_tick(uid);
        let tracing=self.enemy_casting_trace_tick(uid);
        if tracing || self.enemy_casting_held.casts.iter().any(|((owner,_),cast)|*owner==uid&&cast.plan.blocks_movement()) {
            if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
            return;
        }
        if self.enemy_component_attack(uid) {
            if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
            return;
        }
        self.enemy_skill_tick(uid);
        if !self.world.alive[u] {
            return;
        }
        if self.sandbox54_attract_move(uid){if self.entity_tick_order_enabled()&&!self.entity_after_fsm(uid){return;}self.enemy_attack(uid);return;}
        if self.terrain_attract_move(uid){self.enemy_attack(uid);return;}
        // C14: hidden by a DISAPPEAR checkpoint (outside the C13 state
        // machine slot, which runs it in its own frame order).
        if self.world.esm[u].state == crate::enemy_sm::DISAPPEAR && !(self.sm_enabled(uid)) {
            self.enemy_hidden_tick(uid);
            return;
        }
        if self.world.abnormal[u] & crate::buff::ABN_FEARED != 0
            && self.world.abnormal[u] & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN) == 0
        {
            self.feared_scatter(uid);
            // [STUB AddFearTargetTiles] Fear still crosses the ordinary Buff
            // lifetime boundary, so its authored finish/removal event can fire.
            if self.entity_tick_order_enabled() && !self.entity_after_fsm(uid) { return; }
            if self.world.alive[u] {
                self.enemy_attack(uid);
            }
            return;
        }
        // C12-E: the enemy state machine (systems/enemy_fsm.rs); the

        if self.sm_enabled(uid) {
            self.enemy_fsm_update(uid);
            return;
        }
        // Stunned enemies neither move nor attack (假设： `AbnormalStun`).
        if self.world.abnormal[u] & crate::buff::ABN_STUNNED != 0 {
            return;
        }
        // T07b A-7004: Entity.get_canMove is
        // !isStunned && !isUnmovable && !isFrozen &&..., so the legacy slot
        // does not advance a frozen unit either.
        if self.world.abnormal[u] & crate::buff::ABN_FROZEN != 0 {
            return;
        }
        if self.world.abnormal[u] & crate::buff::ABN_BLOCK_FREE != 0 && self.world.blocked_by[u].is_some() {
            self.release_block(uid);
        }
        if self.world.blocked_by[u].is_none() {
            // A blocker may have been deployed onto the enemy's tile.
            self.try_block(uid);
        }
        if self.world.blocked_by[u].is_none() && self.world.mover[u].is_some() && self.world.abnormal[u] & crate::buff::ABN_UNMOVABLE_ANY == 0 {
            if self.move_enemy(uid) {
                return;
            }
            self.try_block(uid);
        }
        self.enemy_attack(uid);
    }

    fn mark_enemy_cursor_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        if self.enemy_cursor_frame.len() <= u { self.enemy_cursor_frame.resize(u + 1, None); }
        self.enemy_cursor_frame[u] = Some(self.frame);
    }

    /// P3 D23: `Enemy.OnTick` runs `DirectionCursor.OnTick`
    ///  after `Unit.OnTick` (whose FSM MoveState moved the enemy this
    /// frame), with checkReached = !isFeared && !isAttracted: the current
    /// MoveCheckpoint's CheckReached(locator) -> `_MoveNext`, every
    /// frame, moving or not. The sim tested the reach only at the start of
    /// the next frame's move, one frame late: PC c6-adnach
    /// (20261117-190614) slimes uid18 / uid17 switch distToExit from the
    /// integer node distance to the precise one at 900 / 901 (sim 901 / 902).
    /// Only a MOVE checkpoint advances here; the following checkpoint keeps
    /// its begin in the next move loop, as before.
    pub(crate) fn enemy_cursor_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        if !self.world.alive[u] || self.world.enemy[u].is_none() { return; }
        if self.enemy_cursor_frame.get(u).copied().flatten() == Some(self.frame) { return; }
        if self.world.abnormal[u] & crate::buff::ABN_FEARED != 0
            || self.terrain_attracting(uid) || self.sandbox54_attracting(uid) { return; }
        let (Some(mut mv), Some(st)) = (self.world.mover[u], self.world.steer[u]) else { return };
        let Some(plan) = self.plans.get(mv.plan as usize).and_then(Option::as_ref) else { return };
        let Some(native) = plan.native.as_ref() else { return };
        if !matches!(plan.steps.get(mv.step as usize), Some(Step::MoveTo { .. })) { return; }
        let Some(cursor) = self.world.native_cursor[u].as_ref() else { return };
        if native.cursor_checkpoint_reached(mv.step as usize, st.pos, cursor) {
            mv.step += 1;
            self.world.mover[u] = Some(mv);
        }
        self.mark_enemy_cursor_tick(uid);
    }

    fn feared_scatter(&mut self, uid: Uid) {
        let u = uid as usize;
        if self.world.blocked_by[u].is_some() {
            self.release_block(uid);
        }
        if self.world.abnormal[u] & crate::buff::ABN_UNMOVABLE_ANY != 0 { return; }
        let step = self.world.attrs[u]
            .get(crate::attributes::Attr::MoveSpeed)
            .mul(self.level.options.move_multiplier)
            .mul(self.dt);
        if step <= Fp::ZERO {
            return;
        }
        if self.enemy_toggle_fear_step(uid,step) {
            self.update_enemy_current_tile(uid,false);
            return;
        }
        // Assumption for “四散逃跑”: seeded four-direction movement, keeping
        // the route cursor unchanged so normal movement resumes after fear.
        let first = (self.rng.next_f64() * 4.0) as usize;
        self.rng_rolls += 1;
        let directions = [
            (Fp::ONE, Fp::ZERO),
            (-Fp::ONE, Fp::ZERO),
            (Fp::ZERO, Fp::ONE),
            (Fp::ZERO, -Fp::ONE),
        ];
        let origin = self.world.pos[u];
        for offset in 0..4 {
            let (dx, dy) = directions[(first + offset) % 4];
            let next = (origin.0 + dx.mul(step), origin.1 + dy.mul(step));
            let cell = World::cell_of(next);
            if cell.row < 0
                || cell.col < 0
                || cell.row >= self.level.height
                || cell.col >= self.level.width
            {
                continue;
            }
            let flying = self.world.enemy[u].as_ref().is_some_and(|e| e.flying);
            let bit = (cell.row * self.level.width + cell.col) as usize;
            if !flying && !self.pass_ground.get(bit).copied().unwrap_or(false) {
                continue;
            }
            self.world.pos[u] = next;
            if dx != Fp::ZERO && !self.face_fixed(uid) {
                self.world.facing[u] = if dx > Fp::ZERO { 1 } else { -1 };
            }
            if let Some(steer) = self.world.steer[u].as_mut() {
                steer.pos = crate::steering::V2 {
                    x: next.0.to_f64() as f32,
                    y: next.1.to_f64() as f32,
                };
            }
            self.update_enemy_current_tile(uid, false);
            return;
        }
    }

    /// Returns true when the enemy reached the exit and left the field.
    pub(crate) fn move_enemy(&mut self, uid: Uid) -> bool {
        if self.casting_retreat_step(uid){return false;}
        let u = uid as usize;
        if self.world.steer[u].is_some() {
            return self.move_enemy_steered(uid);
        }
        let mut mv = self.world.mover[u].expect("mover");
        let plan_idx = mv.plan as usize;
        let mut budget = mv.speed_per_tick;
        let mut pos = self.world.pos[u];
        let mut on_fallback = false;
        let mut disappear = false;
        loop {
            let next = self.plans[plan_idx].as_ref().expect("plan").steps.get(mv.step as usize).copied();
            let Some(step) = next else {
                // Path finished: on the exit tile.
                self.world.pos[u] = pos;
                self.world.mover[u] = Some(mv);
                self.enemy_escape(uid);
                return true;
            };
            if self.enemy_casting_held.ignore_non_move.contains(&uid) && Self::cursor_skips(&step) {
                mv.step+=1;mv.wait_until=None;continue;
            }
            match step {
                Step::Disappear => {
                    disappear = true;
                    break;
                }
                Step::AppearAt { x, y } => {
                    // an APPEAR_AT_POS without a DISAPPEAR before it
                    pos = (x, y);
                    mv.step += 1;
                    continue;
                }
                Step::WaitSeconds(s) => {
                    let until = *mv.wait_until.get_or_insert(self.play_time + s);
                    if self.play_time >= until {
                        mv.wait_until = None;
                        mv.step += 1;
                        continue;
                    }
                    break;
                }
                Step::WaitFragment(s) => {
                    if self.play_time >= mv.fragment_start + s {
                        mv.step += 1;
                        continue;
                    }
                    break;
                }
                Step::WaitWave(s) => {
                    if self.play_time >= mv.wave_start + s { mv.step += 1; continue; }
                    break;
                }
                Step::MoveTo { x, y, fallback, .. } => {
                    if budget <= Fp::ZERO {
                        break;
                    }
                    on_fallback |= fallback;
                    let d = route::distance(pos, (x, y));
                    if d <= budget {
                        pos = (x, y);
                        budget -= d;
                        mv.step += 1;
                        // Stop at a tile boundary crossing into a blocker:
                        // evaluated by try_block after the move.
                        continue;
                    }
                    let ratio = budget.div(d);
                    pos = (pos.0 + (x - pos.0).mul(ratio), pos.1 + (y - pos.1).mul(ratio));
                    break;
                }
            }
        }
        let dx = pos.0 - self.world.pos[u].0;
        if dx != Fp::ZERO && !self.face_fixed(uid) {
            self.world.facing[u] = if dx > Fp::ZERO { 1 } else { -1 };
        }
        let from = World::cell_of(self.world.pos[u]);
        self.world.pos[u] = pos;
        self.world.mover[u] = Some(mv);
        if disappear {
            self.enemy_disappear(uid);
            return false;
        }
        {
            self.update_enemy_current_tile(uid, false);
            return !self.world.alive[u];
        }

    }

    /// C13 HoleTile: `Enemy._UpdateCurrentTile` runs the tile's
    /// OnEnemyEnter when the enemy's tile changes; `HoleTile.OnEnemyEnter`
    ///  calls `Enemy.FallDown(tile, 0)`, which (alive,
    /// motionMode == 0 WALK) runs BuffContainer.OnBeforeFallDown, switches to
    /// FALL_DOWN (10) and finishes the enemy (virtual hook, reason 3). The
    /// FallDown gate (read C13): `Entity.get_alive` (virtual hook, skipped
    /// when `_allowFalldownWhenReborn` +0x33c is set), `aliveOrReborn`,
    /// `motionMode == mode` and `tile == m_currentTile` (+0x358): L70-71
    /// tests Unity.op_Inequality097a24d8 == 0, after _UpdateCurrentTile has
    /// assigned the new tile. Nothing there keeps a live ground walker out, so every
    /// ground enemy entering a hole falls. Not on a `fallback` segment
    /// (the straight stand-in for a refused path, RouteNoGridPath /
    /// FlyingMotion: not the native route). Returns true when it fell.
    pub(crate) fn hole_fall(&mut self, uid: Uid, from: crate::data::Cell) -> bool {
        if !self.world.alive[uid as usize] {return false;}
        let u = uid as usize;
        let c = World::cell_of(self.world.pos[u]);
        // only on a tile change (`Tile.AddEnemy` in _UpdateCurrentTile;
        // _InitCurrentTile does not add the enemy to its spawn tile)
        if c == from || !self.level.tile(c).is_some_and(|t| t.kind == crate::data::TileKind::Hole) {
            return false;
        }
        if self.world.enemy[u].is_none() || self.changeable_motion_mode(uid)==1 {
            return false;
        }
        // A hole the route's only grid path crosses (refused SpecialTiles,
        // route::compile; the steering lets the walker onto it): no fall.
        // An empty run of those levels walks to the exit as before C13; the
        // FallDown gate does not keep the native walker out (see above), so
        // what does (route data, a path rule) is not read.
        // C14 (`4`): read -- nothing does. The SPFA leads the
        // walker in (the hole's passableMask has the WALK bit, its moveCost
        // only makes it the last resort); the MoveController's passable
        // map is `Tile.IsPassable` (`Map.UpdatePassableMap` /
        // `_InitRoutesAndPassableMaps` ). Reflection reads
        // `CheckPassable`, allowing entry. Avoidance has a
        // separate normal-neighbour predicate: a passable Hole
        // still repels there. The actual controller/route force can exceed
        // that avoidance; `HoleTile.OnEnemyEnter` calls FallDown for
        // every enemy. The level data route these walkers into holes on
        // purpose (rogue6 t-10 route 0 ends on the hole (6,9); rogue1 4-5
        // route 39 has a MOVE checkpoint on the hole (4,2) for durokt, whose
        // Fly mode buff `enemy_durokt[fly]` sets motion FLY): a WALK-mode
        // enemy falls, a FLY-mode one crosses. So the walker falls here.
        {}
        self.route_lifecycle_before_fall(uid);
        if !self.world.alive[u] {return true;}
        if self.sm_enabled(uid) {
            let from = self.world.esm[u].state;
            self.world.esm[u].state = crate::enemy_sm::FALL_DOWN;
            let r = self.world.uref(uid);
            self.emit(Kind::StateChange, Some(r), None, || Payload::State { from, to: crate::enemy_sm::FALL_DOWN });
        }
        self.fell += 1;
        self.finish_unit(uid, None, "fall_down");
        true
    }

    /// C6 `Enemy._MoveByCursor` with the MoveController (`steering.rs`).
    /// Direction: toward the route plan's next waypoint (backend
    /// `SteeringCursor` stub: `DirectionCursor.GetNextDirection` is not
    /// translated); a waypoint within one step (`moveSpeed * dt`) is taken
    /// directly, like `PredictReached`'s direct branch (假设： threshold).
    /// Wait checkpoints give a zero direction, so the unit decelerates
    /// through the steering force. Returns true on escape.
    fn move_enemy_steered(&mut self, uid: Uid) -> bool {
        use crate::steering::{self, PassMap, V2};
        let u = uid as usize;
        let mut mv = self.world.mover[u].expect("mover");
        if self.plans[mv.plan as usize].as_ref().is_some_and(|p| p.native.is_some()) {
            return self.move_enemy_native(uid);
        }
        let mut st = self.world.steer[u].expect("steer");
        let plan_idx = mv.plan as usize;
        let speed = self.world.attrs[u].get(crate::attributes::Attr::MoveSpeed).mul(self.level.options.move_multiplier).to_f64() as f32;
        let dt = self.dt.to_f64() as f32;
        let step_dist = speed * dt;
        let x0 = st.pos.x;
        let mut dir = V2::ZERO;
        let mut snapped = false;
        let mut fallback = false;
        let mut disappear = false;
        loop {
            let next = self.plans[plan_idx].as_ref().expect("plan").steps.get(mv.step as usize).copied();
            let Some(step) = next else {
                self.world.steer[u] = Some(st);
                self.world.mover[u] = Some(mv);
                self.world.pos[u] = (Fp::from_f32(st.pos.x), Fp::from_f32(st.pos.y));
                self.enemy_escape(uid);
                return true;
            };
            if self.enemy_casting_held.ignore_non_move.contains(&uid) && Self::cursor_skips(&step) {
                mv.step+=1;mv.wait_until=None;continue;
            }
            match step {
                Step::Disappear => {
                    disappear = true;
                    break;
                }
                Step::AppearAt { x, y } => {
                    st.pos = V2 { x: x.to_f64() as f32, y: y.to_f64() as f32 };
                    mv.step += 1;
                    continue;
                }
                Step::WaitSeconds(s) => {
                    let until = *mv.wait_until.get_or_insert(self.play_time + s);
                    if self.play_time >= until {
                        mv.wait_until = None;
                        mv.step += 1;
                        continue;
                    }
                    break;
                }
                Step::WaitFragment(s) => {
                    if self.play_time >= mv.fragment_start + s {
                        mv.step += 1;
                        continue;
                    }
                    break;
                }
                Step::WaitWave(s) => {
                    if self.play_time >= mv.wave_start + s { mv.step += 1; continue; }
                    break;
                }
                Step::MoveTo { x, y, fallback: fb, .. } => {
                    if snapped {
                        break;
                    }
                    fallback = fb;
                    let t = V2 { x: x.to_f64() as f32, y: y.to_f64() as f32 };
                    let d = V2 { x: t.x - st.pos.x, y: t.y - st.pos.y };
                    if (d.x * d.x + d.y * d.y).sqrt() <= step_dist {
                        st.pos = t;
                        mv.step += 1;
                        snapped = true;
                        continue;
                    }
                    dir = d;
                    break;
                }
            }
        }
        if !snapped && !disappear {
            let flying=match self.movement_passability(uid) {
                Ok(values)=>values,
                Err(e)=>{self.refuse(crate::backend::Mech::SteeringCursor,e);return false;}
            };
            let map = PassMap { width: self.level.width, height: self.level.height, passable: flying.as_deref().unwrap_or(&self.pass_ground) };
            let (delta,hanging)=match self.native_move_delta(uid,&mut st,&map,dir,dt,speed) {
                Ok(value)=>value,
                Err(e)=>{self.world.steer[u]=Some(st);self.world.mover[u]=Some(mv);self.refuse(crate::backend::Mech::SteeringCursor,e);return false;}
            };
            { self.world.motion[u].is_hanging = hanging; }
            let delta = if fallback { delta } else { steering::reflect_off_unpassable(&map, st.pos, delta) };
            st.pos = V2 { x: st.pos.x + delta.x, y: st.pos.y + delta.y }.deterministic();
        }
        let dx = st.pos.x - x0;
        if dx != 0.0 && !self.face_fixed(uid) {
            self.world.facing[u] = if dx > 0.0 { 1 } else { -1 };
        }
        let from = World::cell_of(self.world.pos[u]);
        self.world.pos[u] = (Fp::from_f32(st.pos.x), Fp::from_f32(st.pos.y));
        self.world.steer[u] = Some(st);
        self.world.mover[u] = Some(mv);
        if disappear {
            self.enemy_disappear(uid);
            return false;
        }
        if self.plans[plan_idx].as_ref().expect("plan").steps.get(mv.step as usize).is_none() {
            self.enemy_escape(uid);
            return true;
        }
        {
            self.update_enemy_current_tile(uid, false);
            return !self.world.alive[u];
        }

    }

    /// Production DirectionCursor + Enemy._MoveByCursor. PredictReached
    /// tests the checkpoint/visited-centre target, while GetNextDirection
    /// queries the smoothed Node at the unit's current rounded grid. The
    /// distinction permits native early corner cutting without fitted radii.
    fn move_enemy_native(&mut self, uid: Uid) -> bool {
        use crate::steering::{self, PassMap, V2};
        let u = uid as usize;
        let mut mv = self.world.mover[u].expect("mover");
        let mut st = self.world.steer[u].expect("steer");
        let plan_index = mv.plan as usize;
        let actual_grid = steering::grid_of(st.pos);
        if self.plans[plan_index].as_ref().and_then(|plan| plan.native.as_ref()).is_some_and(|native| native.native_no_grid)
            && (actual_grid.row < 0 || actual_grid.col < 0 || actual_grid.row >= self.level.height || actual_grid.col >= self.level.width) {
            // 假设： 's direct recovery is gated first by
            // !Entity.isActuallyGroundBound. Native flag45, levitate and the
            // height comparison are not represented by this Host.
            // Do not infer false from unsupported buff mappings. Refuse only
            // this branch, before taking or mutating the actual cursor.
            self.refuse(crate::backend::Mech::SteeringCursor,
                "假设： outside-map Enemy._MoveByCursor requires the native isActuallyGroundBound/levitate/height Host".into());
            return false;
        }
        let mut cursor = self.world.native_cursor[u].take().unwrap_or_else(|| crate::route::CursorState::new(self.level.width, self.level.height, st.pos));
        let speed = self.world.attrs[u].get(crate::attributes::Attr::MoveSpeed).mul(self.level.options.move_multiplier).to_f64() as f32;
        let dt = self.dt.to_f64() as f32;
        let step_distance = speed * dt;
        let before = st.pos;
        let mut direction = V2::ZERO;
        let mut face_distance_squared = 0.0_f32;
        let mut prediction_done = false;
        let mut snapped = false;
        let mut disappear = false;
        let mut finish = false;
        loop {
            let plan = self.plans[plan_index].as_ref().expect("plan");
            let native = plan.native.as_ref().expect("native plan");
            if native.cursor_reached(mv.step as usize, st.pos, &cursor) { finish = true; break; }
            let Some(step) = plan.steps.get(mv.step as usize).copied() else { break };
            if self.enemy_casting_held.ignore_non_move.contains(&uid) && Self::cursor_skips(&step) {
                mv.step+=1;mv.wait_until=None;continue;
            }
            match step {
                Step::Disappear => { disappear = true; break; }
                Step::AppearAt { x, y } => {
                    st.pos = V2 { x: x.to_f64() as f32, y: y.to_f64() as f32 };
                    mv.step += 1;
                }
                Step::WaitSeconds(seconds) => {
                    let until = *mv.wait_until.get_or_insert(self.play_time + seconds);
                    if self.play_time >= until { mv.wait_until = None; mv.step += 1; continue; }
                    break;
                }
                Step::WaitFragment(seconds) => {
                    if self.play_time >= mv.fragment_start + seconds { mv.step += 1; continue; }
                    break;
                }
                Step::WaitWave(seconds) => {
                    // BasicCursor.WaitCurrentWaveTimeCheckpoint:
                    // userFixedPlayTime >= snapshot.waveStartTime + FP(time).
                    // The snapshot belongs to this cursor even after the
                    // global scheduler has advanced to another wave.
                    if self.play_time >= mv.wave_start + seconds { mv.step += 1; continue; }
                    break;
                }
                Step::MoveTo { .. } => {
                    if snapped { break; }
                    // _MoveByCursor predicts once, before GetNextDirection
                    // may advance the current checkpoint. Keep that target's
                    // distance for the later face gate as the native stack does.
                    if !prediction_done {
                        let target = native.next_target(mv.step as usize, st.pos, &mut cursor);
                        let delta = V2 { x: target.x - st.pos.x, y: target.y - st.pos.y };
                        face_distance_squared = delta.x * delta.x + delta.y * delta.y;
                        prediction_done = true;
                        if face_distance_squared <= step_distance * step_distance {
                            direction = delta.normalized();
                            st.pos = target;
                            snapped = true;
                            // DirectionCursor.OnTick advances at most one
                            // reached checkpoint after a predictor snap.
                            if native.cursor_checkpoint_reached(mv.step as usize, st.pos, &cursor) { mv.step += 1; }
                            self.mark_enemy_cursor_tick(uid);
                            continue;
                        }
                    }
                    // The current checkpoint's reached test can advance
                    // before it is hit exactly (native max(0.05, radius)).
                    if native.cursor_checkpoint_reached(mv.step as usize, st.pos, &cursor) {
                        mv.step += 1;
                        continue;
                    }
                    direction = native.direction(mv.step as usize, st.pos, &mut cursor);
                    break;
                }
            }
        }
        if !snapped && !disappear && !finish {
            // Enemy.get_offsetMapPosition: the avoidance centre is the
            // cursor's locator, not the map position.
            st.centre_offset = self.plans[plan_index].as_ref().and_then(|p| p.native.as_ref()).map(|n| n.cursor_offset(&cursor)).unwrap_or(V2::ZERO);
            let flying=match self.movement_passability(uid) {
                Ok(values)=>values,
                Err(e)=>{self.world.native_cursor[u]=Some(cursor);self.refuse(crate::backend::Mech::SteeringCursor,e);return false;}
            };
            let map = PassMap { width: self.level.width, height: self.level.height, passable: flying.as_deref().unwrap_or(&self.pass_ground) };
            let (delta,hanging)=match self.native_move_delta(uid,&mut st,&map,direction,dt,speed) {
                Ok(value)=>value,
                Err(e)=>{self.world.steer[u]=Some(st);self.world.mover[u]=Some(mv);self.world.native_cursor[u]=Some(cursor);self.refuse(crate::backend::Mech::SteeringCursor,e);return false;}
            };
            self.world.motion[u].is_hanging = hanging;
            let delta = steering::reflect_off_unpassable(&map, st.pos, delta);
            // Enemy._MoveByCursor -> VisualObject.SetPosition (4-decimal rounding).
            st.pos = V2 { x: st.pos.x + delta.x, y: st.pos.y + delta.y }.deterministic();
        } else {
            self.world.motion[u].is_hanging = direction.is_zero() || st.pos == before;
        }
        let old_cell = World::cell_of(self.world.pos[u]);
        self.world.pos[u] = (Fp::from_f32(st.pos.x), Fp::from_f32(st.pos.y));
        self.world.steer[u] = Some(st);
        self.world.mover[u] = Some(mv);
        let native = self.plans[plan_index].as_ref().unwrap().native.as_ref().unwrap();
        let turn = if direction.is_zero() { V2::ZERO } else {
            native.cursor_next_turn(mv.step as usize, before, direction, &cursor)
        };
        let reached_exit = native.cursor_reached(mv.step as usize, st.pos, &cursor);
        self.world.native_cursor[u] = Some(cursor);
        // Enemy._MoveByCursor switches face only while the next
        // predictor target is farther than 0.25; lastMoveDirVec is written
        // even when that setter gate is closed.
        if face_distance_squared > 0.0625 && !direction.is_zero() {
            self.move_face_to(uid, (direction.x, direction.y), (turn.x, turn.y));
        } else {
            self.world.native_facing[u].last_move_dir = (direction.x, direction.y);
        }

        {}
        if disappear { self.enemy_disappear(uid); return false; }
        if finish || reached_exit { self.enemy_escape(uid); return true; }
        {
            self.update_enemy_current_tile(uid, false);
            return !self.world.alive[u];
        }

    }

    /// C19 (`4`): `Enemy._UpdateCurrentTile`
    /// (rule-spec spec) on a tile change: Tile.RemoveEnemy(old), the new
    /// current tile, Tile.AddEnemy(new) (a HoleTile's fall, `hole_fall`),
    /// then the virtual OnRootTileChanged(new, old) (Enemy ) ->
    /// ON_OWNER_ROOT_TILE_CHANGED on the enemy's buffs.
    fn root_tile_moved(&mut self, uid: Uid, from: crate::data::Cell) {
        self.tile_sync_unit(uid);
        if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::OwnerRootTileChanged) != 0 && World::cell_of(self.world.pos[uid as usize]) != from {
            self.root_tile_changed_event(uid);
        }
    }

    /// C14 DISAPPEAR checkpoint reached (`DisappearCheckpoint.OnBegin`
    /// , run by `BasicCursor._MoveNext` the frame the
    /// previous MOVE checkpoint is reached): `BObject.SetDisappeared(true)`
    ///  writes +0x26 and calls `Enemy.OnDisappearChanged`
    /// , which switches the state machine to DISAPPEAR (11) at
    /// once; `DisappearState.OnEnter` adds the state's attribute
    /// modifier -- abnormal flags `get_abnormalFlagMask` = 0x128:
    /// BLOCK_FREE (3), INVINCIBLE (5), UNBALANCE_IMMUNE (8) -- and starts the
    /// fade coroutine (visual only). The step index stays on the Disappear
    /// step: its CheckReached (always true) moves the cursor on the next
    /// frame. BLOCK_FREE releases a blocker at once (`Enemy.OnTick`
    ///  does it at the next frame head 假设：).
    pub(crate) fn enemy_disappear(&mut self, uid: Uid) {
        self.casting_before_disappear(uid);
        let u = uid as usize;
        self.world.disappeared[u] = true;
        self.world.state_abn[u] = crate::buff::ABN_BLOCK_FREE | crate::buff::ABN_INVINCIBLE | crate::buff::ABN_UNBALANCE_IMMUNE;
        let pre = self.world.attrs[u];
        self.recompute_attrs(uid, &pre);
        self.release_block(uid);
        self.state_set(uid, crate::enemy_sm::DISAPPEAR);
    }

    /// Set the enemy state id outside the state machine's own switch (the
    /// DISAPPEAR entry / exit), emitting `state_change`.
    pub(crate) fn state_set(&mut self, uid: Uid, to: u8) {
        let u = uid as usize;
        let from = self.world.esm[u].state;
        if from == to {
            return;
        }
        if self.sm_enabled(uid) {
            // AttackState / CombatState.OnExit interrupt their cast.
            self.world.esm[u].cast_left = Fp::ZERO;
            self.world.esm[u].casting = 0;
        }
        if from==9&&to!=9 {self.route_lifecycle_unbalance_finished(uid,true);}
        if to==9 {self.enemy_route_movement.unbalanced.insert(uid);}
        self.world.esm[u].state = to;
        let r = self.world.uref(uid);
        self.emit(Kind::StateChange, Some(r), None, || Payload::State { from, to });
    }

    /// C14 one frame of a hidden enemy (state DISAPPEAR).
    /// `DisappearState.OnTick` (state machine, first in
    /// `Unit.OnTick`): +0x26 cleared -> SwitchState(0) = MOVE, whose OnTick
    /// runs the next frame. Otherwise `Enemy.OnTick` ticks the cursor
    /// (`DirectionCursor.OnTick`: the checkpoint's OnTick, then
    /// CheckReached -> `_MoveNext`, at most one advance per frame; the next
    /// checkpoint's OnBegin runs inside `_MoveNext`): the Disappear step
    /// passes; a WAIT_FOR_SECONDS / fragment wait starts and counts as in
    /// MOVE; APPEAR_AT_POS (`AppearAtPosCheckpoint.OnBegin` ) sets
    /// the position to the target and `SetDisappeared(false)`
    /// (`DisappearState.OnExit` removes the modifier when the
    /// state leaves; M1 clears it at the appear). 假设： the
    /// MoveController restarts from rest at the appear position (the
    /// controller's velocity across the jump not read).
    pub(crate) fn enemy_hidden_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        if !self.world.disappeared[u] {
            self.state_set(uid, crate::enemy_sm::MOVE);
            return;
        }
        let Some(mut mv) = self.world.mover[u] else { return };
        let plan_idx = mv.plan as usize;
        let step = self.plans[plan_idx].as_ref().expect("plan").steps.get(mv.step as usize).copied();
        // CheckReached of the current checkpoint (Disappear / AppearAt:
        // always; waits: their timer), then OnBegin of the next one.
        // BasicCursor._MoveNext: with ignoreAllButMoveCp set the cursor
        // never rests on a wait-like checkpoint; one reached here (moved in
        // by another writer) passes like the loop-head skip of move_enemy.
        let ignoring = self.enemy_casting_held.ignore_non_move.contains(&uid);
        let reached = if ignoring && step.as_ref().is_some_and(Self::cursor_skips) {true}else{match step {
            Some(Step::Disappear) | Some(Step::AppearAt { .. }) => true,
            Some(Step::WaitSeconds(s)) => {
                let until = *mv.wait_until.get_or_insert(self.play_time + s);
                self.play_time >= until
            }
            Some(Step::WaitFragment(s)) => self.play_time >= mv.fragment_start + s,
            Some(Step::WaitWave(s)) => self.play_time >= mv.wave_start + s,
            _ => false,
        }};
        if !reached {
            self.world.mover[u] = Some(mv);
            return;
        }
        mv.wait_until = None;
        mv.step += 1;
        // _MoveNext L73 / L109-133: the flag skips wait-like checkpoints
        // before OnBegin of the checkpoint the cursor rests on.
        if ignoring {
            let steps = &self.plans[plan_idx].as_ref().expect("plan").steps;
            while steps.get(mv.step as usize).is_some_and(Self::cursor_skips) { mv.step += 1; }
        }
        match self.plans[plan_idx].as_ref().expect("plan").steps.get(mv.step as usize).copied() {
            Some(Step::WaitSeconds(s)) => mv.wait_until = Some(self.play_time + s),
            Some(Step::AppearAt { x, y }) => {
                self.world.pos[u] = (x, y);
                if let Some(st) = self.world.steer[u].as_mut() {
                    st.pos = crate::steering::V2 { x: x.to_f64() as f32, y: y.to_f64() as f32 };
                    st.velocity = crate::steering::V2::ZERO;
                }
                // its CheckReached (always true) passes the next frame,
                // with the MOVE switch: M1 moves the index now.
                mv.step += 1;
                if !self.casting_before_appear(uid) { return; }
                self.world.disappeared[u] = false;
                self.world.state_abn[u] = 0;
                let pre = self.world.attrs[u];
                self.recompute_attrs(uid, &pre);
            }
            _ => {}
        }
        self.world.mover[u] = Some(mv);
    }

    /// Facing decided by a talent rule (ShowTrigger) instead of movement.
    fn face_fixed(&self, uid: Uid) -> bool {
        { return false; }

    }

    /// Block if the enemy's rounded tile holds a ground melee operator with
    /// enough free capacity. 假设： tile-entry rule (`BlockDetect`);
    /// C13 (4 on): the blocker searches instead
    /// (`operator_block_tick`), the enemy never blocks itself.
    pub(crate) fn try_block(&mut self, uid: Uid) -> bool {
        {
            return false;
        }

    }

    /// `BlockManager.AddBlockee`: register `uid` with blocker `op`.
    pub(crate) fn add_blockee(&mut self, op: Uid, uid: Uid) {
        let (o, u) = (op as usize, uid as usize);
        let Some(mut b) = self.world.blocker[o] else { return };
        let cost = self.world.enemy[u].map(|e| e.block_cost).unwrap_or(1);
        let pre = b.used;
        b.used += cost;
        self.world.blocker[o] = Some(b);
        self.world.blocked_by[u] = Some(op);
        self.block_counter += 1;
        self.world.block_seq[u] = self.block_counter;
        {
            self.block_offset_to_min_dist(op, uid);
        }
        let (src, dst) = (self.world.uref(op), self.world.uref(uid));
        self.emit(Kind::BlockChange, Some(src), Some(dst), || Payload::Block { blocked: true, used_pre: pre, used_post: b.used, capacity: b.capacity });
        self.talent_on_block(uid, op, true);
        self.blockee_changed(op, uid);
        self.misc_talent_block(op,uid);
    }

    /// C13 blocker-side search, the tail of `Character.OnTick`:
    /// stunned or blockFree -> `ClearAllBlockees`; then `BlockManager.Tick`
    /// (PeriodicTicker 3) and `_SearchBlockee(false)` -> `BlockManager.
    /// SearchBlockee`: when the ticker is ready it is re-armed
    /// (Next) first, then -- not blockFree, not stunned, free volume
    /// blockCnt - totalVolume > 0 -- the enemies whose map position lies in
    /// the block circle (`Character.CheckInBlockRange`: dx^2 +
    /// dy^2 <= blockRadiusSquare, radius 0.7071 for a ground blocker, ELF
    /// table ) and that are blockable (`Enemy.
    /// CheckBlockableWithoutCheckRange`: alive, not blockFree,
    /// motion mode blockable -> not flying; M1 also: not unblockable, not
    /// already held by another blocker) are sorted by squared distance and
    /// added while the volume fits (`FilterUtil.FilterWithVolume`
    /// : an oversized one is skipped, the walk stops when full).
    /// Ties keep uid order (the physics query order is not read).
    /// C15: `Enemy.get_hasCombat` of the current mode (the
    /// `_modes` spec, `enemy_sm.rs` `combat_own`). A prefab without
    /// `_modes` data keeps blockable 假设：.
    pub(crate) fn enemy_has_combat(&self, uid: Uid) -> bool {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return true };
        // C23 (`2`): `&& !DISABLE_COMBAT` (flag 20, now executed:
        // redace[taunt]).
        if self.world.abnormal[u] & crate::buff::ABN_DISABLE_COMBAT != 0 {
            return false;
        }
        let Some(ms) = self.sm_modes.get(e.template as usize).filter(|m| !m.is_empty()) else { return true };
        let mode = self.world.comp[u].as_ref().map(|s| s.mode as usize).unwrap_or(0);
        ms.get(mode).map(|m| m.combat_own.is_some()).unwrap_or(true)
    }

    pub(crate) fn operator_block_tick(&mut self, op: Uid) {
        if self.target_element_is_cage(op) {return;}
        let o = op as usize;
        let Some(b) = self.world.blocker[o] else { return };
        let off = self.world.abnormal[o] & (crate::buff::ABN_STUNNED | crate::buff::ABN_BLOCK_FREE) != 0;
        if off && b.used > 0 {
            let mut mine: Vec<(u32, Uid)> = self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(op)).map(|e| (self.world.block_seq[e as usize], e)).collect();
            mine.sort();
            for (_, e) in mine {
                self.release_block(e);
            }
        }
        let t = &mut self.world.block_ticker[o];
        if *t > 0 {
            *t -= 1;
        }
        if *t != 0 {
            return;
        }
        *t = td_core::slots::BlockPolicy::search_period_ticks(
            td_core::slots::RulePolicies::block(&crate::slots::AK_RULES),
        );
        let Some(b) = self.world.blocker[o] else { return };
        let free = b.capacity - b.used;
        if off || free <= 0 {
            return;
        }
        let r2 = self.block_radius_square(op);
        let (px, py) = self.world.pos[o];
        let mut cands: Vec<(Fp, Uid)> = Vec::new();
        for &e in &self.live_enemies {
            let eu = e as usize;
            let Some(ec) = self.world.enemy[eu] else { continue };
            if (!self.target_side_matches(op, e, 2)) || !self.world.alive[eu] || (self.changeable_motion_mode(e)==1 && !self.ammo_takeoff_can_block(op) && !self.active_attack_airborne(op) && !self.small_b_fly_block(op) && !self.trait_summon_fly_block(op)) || ((self.active_attack_airborne(op)||self.trait_summon_fly_block(op)||self.small_b_fly_block(op)) && self.changeable_motion_mode(e)!=1) || ec.unblockable || self.world.blocked_by[eu].is_some() || self.world.abnormal[eu] & crate::buff::ABN_BLOCK_FREE != 0 {
                continue;
            }
            // C15 (`4`): CheckBlockableWithoutCheckRange
            //  calls virtual hook after get_alive (0x3c0); with the
            // runtime vtable at klass+0x140 that is slot 149 =
            // `Enemy.get_hasCombat` (Unit.get_hasCombat
            // -> m_currentMode +0x200 UnitMode.get_hasCombat:
            // `_combat` +0x38 != null; && !DISABLE_COMBAT 20, no executed M1
            // source). A mode without `_combat` cannot be blocked.
            // [STUB SkywalkerTrait] Flying enemies need no melee-combat
            // ability to be held by an airborne two-slot aerial blocker.
            if !self.enemy_has_combat(e) && !self.trait_summon_fly_block(op) {
                continue;
            }
            let (dx, dy) = (self.world.pos[eu].0 - px, self.world.pos[eu].1 - py);
            let d2 = dx.mul(dx) + dy.mul(dy);
            if d2 <= r2 {
                cands.push((d2, e));
            }
        }
        cands.sort();
        let mut acc = 0;
        for (_, e) in cands {
            if acc >= free {
                break;
            }
            let cost = self.world.enemy[e as usize].map(|x| x.block_cost).unwrap_or(1);
            if acc + cost <= free {
                self.add_blockee(op, e);
                acc += cost;
            }
        }
    }

    /// The blocker's `get_blockRadiusSquare` (virtual hook, slot 223, read by
    /// `Character.CheckInBlockRange` ). A character: the table's
    /// 0.5 for a ground blocker (`Character.get_blockRadiusSquare`
    /// ; BlockManager's radius hook not modelled). K3
    /// (`1`): a predefined trap overrides the slot with
    /// its serialized `_blockRadiusSquare` (`Trap.get_blockRadiusSquare`
    ///  = +0x57c; trap_097_hstone 0.2, data/trap_block_radius.json).
    fn block_radius_square(&self, op: Uid) -> Fp {
        {
            if let Some(oc) = &self.world.op[op as usize] {
                let t = &self.ops[oc.template as usize];
                if t.predefined {
                    if let Some(r) = trap_block_radius_square(&t.char_id) {
                        return Fp::from_f32(r);
                    }
                }
            }
        }
        // [STUB ActiveBuffAbility] Assumption: block_radius_scale adds a radius in tiles.
        let radius=Fp::from_data(0.5f64.sqrt())+self.active_clause_block_radius(op)+self.small_b_block_radius(op);
        radius.mul(radius)
    }

    /// BlockBalancer.CalculateBlockOffset. restores its
    /// complete ordinary separation calculation; the registered-list order
    /// is represented by block_seq, never UID or distance sorting here.
    /// The registered blockees are read at Enemy.get_stableBlockPosition.
    fn block_offset_to_min_dist(&mut self, op: Uid, enemy: Uid) {
        const MIN_BLOCK_DIST: f32 = 0.5;
        let (o, u) = (op as usize, enemy as usize);
        let (bx, by) = (self.world.pos[o].0.to_f64() as f32, self.world.pos[o].1.to_f64() as f32);
        let (ex, ey) = match self.world.steer[u] {
            Some(st) => (st.pos.x, st.pos.y),
            None => (self.world.pos[u].0.to_f64() as f32, self.world.pos[u].1.to_f64() as f32),
        };
        let (nx, ny) = {
            let mut registered: Vec<Uid> = self.live_enemies.iter().copied().filter(|&e| {
                e != enemy && self.world.blocked_by[e as usize] == Some(op)
            }).collect();
            registered.sort_by_key(|&e| self.world.block_seq[e as usize]);
            let stable: Vec<td_core::steering::V2> = registered.into_iter().map(|e| self.stable_block_position(e).into()).collect();
            let offset: crate::steering::V2 = td_core::slots::BlockPolicy::blocked_offset(
                td_core::slots::RulePolicies::block(&crate::slots::AK_RULES),
                td_core::steering::V2 { x: bx, y: by },
                td_core::steering::V2 { x: ex, y: ey }, MIN_BLOCK_DIST, &stable,
            ).into();
            (bx + offset.x, by + offset.y)
        };
        // Enemy.RegisterBlocker -> _MoveToBlockPosition
        // (deterministic branch): m_blockPosition = target, then a 0.2 s
        // BattleTweenMgr tween from the current map position. Its Play sets
        // the start position (t = 0); it advances from the next frame's
        // manager tick.
        let start = crate::steering::V2 { x: ex, y: ey };
        let end = crate::steering::V2 { x: nx, y: ny };
        self.block_position.insert(enemy, end);
        let id = self.block_tween_next;
        self.block_tween_next += 1;
        self.block_tweens.push(BlockTween { id, enemy, start, end, accum: Fp::ZERO, duration: Fp::from_f32(0.2), playing: true });
        self.block_tween_ref.insert(enemy, id);
        self.block_tween_apply(enemy, start, end, 0.0);
    }

    /// BattleTweenMgr.Tween._Init_b__24_0: t (FP) -> float, clamped
    /// to [0, 1], then start + (end - start) * t per component; the setter is
    /// VisualObject.SetPosition (Enemy._MoveToBlockPosition_b__483_0).
    fn block_tween_apply(&mut self, enemy: Uid, start: crate::steering::V2, end: crate::steering::V2, t: f32) {
        let u = enemy as usize;
        let t = t.clamp(0.0, 1.0);
        let (x, y) = ((end.x - start.x) * t + start.x, (end.y - start.y) * t + start.y);
        if let Some(mut st) = self.world.steer[u] {
            st.pos = crate::steering::V2 { x, y };
            self.world.steer[u] = Some(st);
        } else {
            // The fixed-point position is authoritative without a steering
            // component; an unchanged float result must not quantize it.
            let (px, py) = (self.world.pos[u].0.to_f64() as f32, self.world.pos[u].1.to_f64() as f32);
            if px == x && py == y { return; }
        }
        self.world.pos[u] = (Fp::from_f32(x), Fp::from_f32(y));
    }

    /// BattleTweenMgr.Tick: every playing tween present at entry
    /// ticks in list order (Tween.Tick: accum += dt * timeScale 1;
    /// accum >= duration -> _OnComplete sets the end value and
    /// stops; else Lerp(0, 1, accum / duration)); stopped tweens are then
    /// removed. A stop runs onKill (Enemy._MoveToBlockPosition_b__483_1:
    /// the owner's m_blockTween = null).
    pub(crate) fn tick_block_tweens(&mut self) {
        let n = self.block_tweens.len();
        for i in 0..n {
            let mut tw = self.block_tweens[i];
            if !tw.playing { continue; }
            tw.accum = tw.accum + self.dt.mul(Fp::ONE);
            if tw.accum >= tw.duration {
                tw.accum = tw.duration;
                tw.playing = false;
                self.block_tweens[i] = tw;
                self.block_tween_apply(tw.enemy, tw.start, tw.end, Fp::ONE.as_f32());
                self.block_tween_ref.remove(&tw.enemy);
            } else {
                self.block_tweens[i] = tw;
                let t = tw.accum.div(tw.duration);
                self.block_tween_apply(tw.enemy, tw.start, tw.end, t.as_f32());
            }
        }
        self.block_tweens.retain(|t| t.playing);
    }

    /// Enemy.ReleaseFromBlocker tail: m_blockTween.Kill(false) --
    /// no completion; the position stays where the tween left it.
    fn kill_block_tween(&mut self, enemy: Uid) {
        let Some(id) = self.block_tween_ref.get(&enemy).copied() else { return };
        if let Some(tw) = self.block_tweens.iter_mut().find(|t| t.id == id && t.playing) {
            tw.playing = false;
            self.block_tween_ref.remove(&enemy);
        }
    }

    /// Enemy.get_stableBlockPosition: m_blockPosition while the
    /// enemy has a blocker and its block tween is active, else the map
    /// position.
    fn stable_block_position(&self, enemy: Uid) -> crate::steering::V2 {
        let i = enemy as usize;
        let active = self.world.blocked_by[i].is_some()
            && self.block_tween_ref.get(&enemy).is_some_and(|id| self.block_tweens.iter().any(|t| t.id == *id && t.playing));
        if active {
            if let Some(p) = self.block_position.get(&enemy) { return *p; }
        }
        match self.world.steer[i] {
            Some(st) => st.pos,
            None => crate::steering::V2 { x: self.world.pos[i].0.to_f64() as f32, y: self.world.pos[i].1.to_f64() as f32 },
        }
    }

    /// Release one enemy from its blocker on the enemy side
    /// (Enemy.ReleaseFromBlocker: RemoveBlockee, then the block
    /// tween is killed).
    pub(crate) fn release_block(&mut self, enemy: Uid) {
        if self.world.blocked_by[enemy as usize].is_none() { return; }
        self.release_block_by_blocker(enemy);
        self.kill_block_tween(enemy);
    }

    /// The blocker side (BlockManager.RemoveBlockee / ClearAllBlockees from
    /// Character death, OnFinish, RevalidateBlockees...):
    /// Enemy.UnregisterBlocker leaves a running block tween alone.
    pub(crate) fn release_block_by_blocker(&mut self, enemy: Uid) {
        let u = enemy as usize;
        let Some(op) = self.world.blocked_by[u].take() else { return };
        let cost = self.world.enemy[u].map(|e| e.block_cost).unwrap_or(1);
        let o = op as usize;
        if let Some(mut b) = self.world.blocker[o] {
            let pre = b.used;
            b.used -= cost;
            self.world.blocker[o] = Some(b);
            let (src, dst) = (self.world.uref(op), self.world.uref(enemy));
            self.emit(Kind::BlockChange, Some(src), Some(dst), || Payload::Block { blocked: false, used_pre: pre, used_post: b.used, capacity: b.capacity });
        }
        self.talent_on_block(enemy, op, false);
        self.blockee_changed(op, enemy);
    }

    pub(crate) fn enemy_escape(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize]{return;}
        if self.route_lifecycle_reached(uid) {return;}
        let u = uid as usize;
        self.release_block(uid);
        self.world.alive[u] = false;
        self.bounce_clear(uid);
        self.enemy_during_clear(uid,None);
        // C19 Entity.FinishWithReachExit -> FinishMe(REACH_EXIT); with
        // `2` the owner's buffs get Buff.OnOwnerFinish (0x22 / 4).
        self.world.finish_reason[u] = crate::world::finish::REACH_EXIT;
        {
            self.owner_finish_events(uid, crate::world::finish::REACH_EXIT);
        }
        // Entity.OnFinish -> Unit.OnFinish also runs for leaked units.
        self.faction_buffs_finish(uid);
        self.tile_leave_unit(uid);self.forget_tile_root(uid);
        self.clear_buffs(uid,"owner_reach_exit");
        self.comp_on_death(uid);self.env_unit_finished(uid);
        self.live_enemies.retain(|&x| x != uid);
        self.wave_enemy_gone(uid);
        if !self.world.enemy_marked_killed[u] && !self.world.enemy[u].is_some_and(|e| e.unharmful) { self.escaped += 1; }
        let r = self.world.uref(uid);
        let hp = self.world.hp[u];
        self.emit(Kind::Escape, Some(r), None, || Payload::Escape { remaining_hp: hp });
        // Enemy.OnFinish: unharmful suppresses the reach-exit
        // controller callback; the EnemyData lifePointReduce stays intact.
        let lpr = if self.world.enemy_marked_killed[u] { 0 } else { self.world.enemy[u].map(|e| if e.unharmful { 0 } else { e.life_point_reduce }).unwrap_or(1) };
        // Roguelike duel / deify OnApplyingGlobalModifier cancels the
        // LIFE_POINT modifier; the duel's OnEnemyFinished loses the duel.
        let lpr = if self.game_mode_cancels_life_point() { 0 } else { lpr };
        self.game_mode_enemy_reached_exit();
        if lpr != 0 {
            // DefaultGameMode.OnEnemyReachExit L39-42: ModifyLifePoint(-lifePointReduce, enemy, side 0, isReachExit);
            // the write itself is _DoApplyGlobalModifier (see apply_life_delta).
            let (pre, post) = self.apply_life_delta(-lpr);
            self.emit(Kind::LifePointChange, Some(r), None, || Payload::Life { pre, post, delta: post - pre });
        }
        if let Err(why)=self.native_destroy_finished_entity(uid,crate::world::finish::REACH_EXIT){self.bobject_lifecycle_error(why);}
    }
}

/// K3: `Trap._blockRadiusSquare` of a trap / token prefab
/// (data/trap_block_radius.json, tools/extract_trap_block_radius.py).
pub fn trap_block_radius_square(key: &str) -> Option<f32> {
    use std::sync::OnceLock;
    static D: OnceLock<std::collections::HashMap<String, f32>> = OnceLock::new();
    let m = D.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(crate::rule_data_str!("trap_block_radius.json")).expect("data/trap_block_radius.json");
        v["rows"].as_object().map(|o| o.iter().map(|(k, r)| (k.clone(), r["block_radius_square"].as_f64().unwrap_or(0.5) as f32)).collect()).unwrap_or_default()
    });
    m.get(key).copied()
}

/// A6 g6c: what `DirectionCursor.GetCurCheckpointType`  reads off
/// the actual cursor (`Mover.step` over the compiled RoutePlan).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorCheckpoint {
    /// Enemy.get_cursor or BasicCursor.get_route null.
    NoCursor,
    /// `CheckpointType` value (11 = INVALID past the last checkpoint).
    Type(i32),
    /// A legacy plan's MoveTo cell step: MOVE (0) or the route-end path
    /// (INVALID), not distinguishable there.
    MoveOrEnd,
}

impl<S: Sink> Battle<S> {
    /// BasicCursor.IgnoreAllButMoveCp L66-104 and _MoveNext
    /// L109-133 stop at type 0 MOVE / 5 DISAPPEAR / 6 APPEAR_AT_POS / 8
    /// PATROL_MOVE / 10 MAP_OFFSET_MOVE and step over every other type. Of the
    /// steps a RoutePlan can hold, the wait checkpoints (1 / 3 / 4) are the
    /// skipped ones (2 / 7 / 9 are refused when the plan is compiled).
    pub(crate) fn cursor_skips(step: &Step) -> bool {
        matches!(step, Step::WaitSeconds(_) | Step::WaitFragment(_) | Step::WaitWave(_))
    }

    /// GetCurCheckpointType over the actual cursor. The native plan
    /// keeps one step per authored checkpoint plus the final route-end map
    /// (route.rs compile_native); m_checkpointsNextMap.Length is the authored
    /// checkpoint count (Route..ctor L59-61), so that final step and
    /// anything past it is 0xb INVALID.
    pub(crate) fn cursor_checkpoint_type(&self, uid: Uid) -> CursorCheckpoint {
        let Some(mv) = self.world.mover.get(uid as usize).copied().flatten() else { return CursorCheckpoint::NoCursor };
        let Some(plan) = self.plans.get(mv.plan as usize).and_then(Option::as_ref) else { return CursorCheckpoint::NoCursor };
        let i = mv.step as usize;
        let native = plan.native.is_some();
        let Some(step) = plan.steps.get(i) else { return CursorCheckpoint::Type(crate::g6_passive_hosts::CHECKPOINT_INVALID) };
        if native && i + 1 == plan.steps.len() {
            return CursorCheckpoint::Type(crate::g6_passive_hosts::CHECKPOINT_INVALID);
        }
        CursorCheckpoint::Type(match step {
            Step::MoveTo { .. } if native => 0,
            Step::MoveTo { .. } => return CursorCheckpoint::MoveOrEnd,
            Step::WaitSeconds(_) => 1,
            Step::WaitFragment(_) => 3,
            Step::WaitWave(_) => 4,
            Step::Disappear => 5,
            Step::AppearAt { .. } => 6,
        })
    }

    /// Nodes.IgnoreAllButMoveCp.Execute  after its
    /// Enemy / cursor checks -> BasicCursor.IgnoreAllButMoveCp (pc
    /// ): set_ignoreAllButMoveCp(value) (the persistent cursor flag,
    /// read again by every _MoveNext); when the flag is now true, m_cursor
    /// advances at once with Checkpoint.NextCursor (: cursor + 1) over
    /// every wait-like checkpoint until a MOVE-like one or the end of
    /// m_checkpointsNextMap. No OnEnd of the left checkpoint and no OnBegin of
    /// the one reached (unlike _MoveNext, whose LAB_1808cd975 L82-100 calls it).
    /// An Enemy without cursor: the node returns true, the flag is not set.
    pub(crate) fn ignore_all_but_move_cp(&mut self, uid: Uid, value: bool) -> Result<(), String> {
        let u = uid as usize;
        let Some(mut mv) = self.world.mover.get(u).copied().flatten() else { return Ok(()) };
        if !value {
            self.enemy_casting_held.ignore_non_move.remove(&uid);
            return Ok(());
        }
        let plan = self.plans.get(mv.plan as usize).and_then(Option::as_ref)
            .ok_or("IgnoreAllButMoveCp: cursor route plan missing")?;
        let from = mv.step;
        while plan.steps.get(mv.step as usize).is_some_and(Self::cursor_skips) {
            mv.step = mv.step.checked_add(1).ok_or("IgnoreAllButMoveCp: cursor overflow")?;
        }
        if mv.step == from {
            self.enemy_casting_held.ignore_non_move.insert(uid);
            return Ok(());
        }
        let i = mv.step as usize;
        match plan.steps.get(i) {
            // The skipped OnBegin is what makes these appear / vanish.
            Some(Step::Disappear) | Some(Step::AppearAt { .. }) => {
                return Err("IgnoreAllButMoveCp (BasicCursor 0x8cc980) reached a DISAPPEAR / APPEAR_AT_POS checkpoint without its OnBegin; not hosted".into());
            }
            // MoveCheckpoint.OnBegin writes m_offset = reachOffset;
            // get_targetPos = grid + m_offset and the.ctor
            // leaves it (0, 0). The plan bakes reachOffset into the segment,
            // so a non-zero one cannot be dropped here. The final route-end
            // map (i + 1 == len) is no MoveCheckpoint.
            Some(Step::MoveTo { .. }) if i + 1 < plan.steps.len() => {
                if let Some(seg) = plan.native.as_ref().and_then(|n| n.segment(i)) {
                    if seg.offset.x != 0.0 || seg.offset.y != 0.0 {
                        return Err("IgnoreAllButMoveCp (BasicCursor 0x8cc980) reached a MOVE checkpoint with a non-zero reachOffset without its OnBegin (m_offset stays 0); not hosted".into());
                    }
                }
            }
            _ => {}
        }
        // A refused landing above leaves flag and cursor untouched.
        self.enemy_casting_held.ignore_non_move.insert(uid);
        // The left wait checkpoint's timer belongs to it, not to the next one.
        mv.wait_until = None;
        self.world.mover[u] = Some(mv);
        Ok(())
    }
}

/// One BattleTweenMgr.Tween of a block move (playing = state 2).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlockTween {
    pub id: u64,
    pub enemy: Uid,
    pub start: crate::steering::V2,
    pub end: crate::steering::V2,
    pub accum: Fp,
    pub duration: Fp,
    pub playing: bool,
}
