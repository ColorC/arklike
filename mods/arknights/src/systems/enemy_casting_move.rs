//! [STUB RushAttack/PycjmpJumpAbility] Constant-speed prepared movement,
//! swept native aura payloads and original jump-end action lists.
use crate::{
    battle::Battle,
    data::{Cell, TileKind},
    enemy_casting_move::{Kind, Move, Plan},
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::sync::Arc;

fn next_toward(value: Fp, toward: Fp) -> Fp {
    let value = value.as_f32() as f32;
    let toward = toward.as_f32() as f32;
    if value == toward {
        return Fp::from_f32(value);
    }
    let next = if value == 0.0 {
        f32::from_bits(if toward > 0.0 { 1 } else { 0x8000_0001 })
    } else if (toward > value) == (value > 0.0) {
        f32::from_bits(value.to_bits() + 1)
    } else {
        f32::from_bits(value.to_bits() - 1)
    };
    Fp::from_f32(next)
}

impl<S: Sink> Battle<S> {
    fn casting_move_tile_blocked(&self, plan: &Plan, cell: Cell) -> Result<bool, String> {
        let Some(tile) = self.level.tile(cell) else {
            return Ok(true);
        };
        let index = (cell.row * self.level.width + cell.col) as usize;
        if let Some(mask) = self
            .controller
            .tile_type_masks
            .get(index)
            .copied()
            .flatten()
        {
            if mask & plan.invalid_tile_types != 0 {
                return Ok(true);
            }
        }
        // Literal terrain rules when this older map projection has no native
        // TileTypesMask: high ground and holes are explicit TileData facts.
        // The two official water assets provide the water branch of mask 14.
        // This does not publish an invented native mask to other consumers.
        if plan.invalid_tile_types & 2 != 0 && tile.height_type > 0 {
            return Ok(true);
        }
        if plan.invalid_tile_types & 4 != 0 && tile.kind == TileKind::Hole {
            return Ok(true);
        }
        if plan.invalid_tile_types & 8 != 0
            && matches!(tile.key.as_str(), "tile_shallowwater" | "tile_deepwater")
        {
            return Ok(true);
        }
        Ok(!tile.walkable())
    }

    /// Traverse grid boundaries, rather than sample at an invented sub-frame
    /// interval. This catches a high tile even when speed*dt crosses it.
    fn casting_move_segment(
        &self,
        plan: &Plan,
        start: (Fp, Fp),
        dir: (Fp, Fp),
        distance: Fp,
    ) -> Result<((Fp, Fp), bool), String> {
        let destination = (start.0 + dir.0.mul(distance), start.1 + dir.1.mul(distance));
        if distance <= Fp::ZERO {
            return Ok((start, false));
        }
        let mut cell = World::cell_of(start);
        let end = World::cell_of(destination);
        let sx = if dir.0 > Fp::ZERO {
            1
        } else if dir.0 < Fp::ZERO {
            -1
        } else {
            0
        };
        let sy = if dir.1 > Fp::ZERO {
            1
        } else if dir.1 < Fp::ZERO {
            -1
        } else {
            0
        };
        let count = (end.col - cell.col).unsigned_abs() as usize
            + (end.row - cell.row).unsigned_abs() as usize
            + 2;
        let half = Fp::from_data(0.5);
        for _ in 0..count {
            let tx = if sx == 0 {
                None
            } else {
                Some(
                    (Fp::from_int(cell.col as i64) + if sx > 0 { half } else { -half } - start.0)
                        .div(dir.0)
                        .max(Fp::ZERO),
                )
            };
            let ty = if sy == 0 {
                None
            } else {
                Some(
                    (Fp::from_int(cell.row as i64) + if sy > 0 { half } else { -half } - start.1)
                        .div(dir.1)
                        .max(Fp::ZERO),
                )
            };
            let next = match (tx, ty) {
                (Some(x), Some(y)) => x.min(y),
                (Some(v), None) | (None, Some(v)) => v,
                (None, None) => return Ok((start, false)),
            };
            if next > distance {
                return Ok((destination, false));
            }
            let cross_x = tx == Some(next);
            let cross_y = ty == Some(next);
            let after = Cell {
                col: cell.col + if cross_x { sx } else { 0 },
                row: cell.row + if cross_y { sy } else { 0 },
            };
            if self.casting_move_tile_blocked(plan, after)? {
                let mut contact = (start.0 + dir.0.mul(next), start.1 + dir.1.mul(next));
                // Keep the foot on the last valid side in both FP and the
                // float32 steering state, using one representable float step.
                if cross_x {
                    contact.0 = next_toward(contact.0, start.0);
                }
                if cross_y {
                    contact.1 = next_toward(contact.1, start.1);
                }
                return Ok((contact, true));
            }
            cell = after;
            if next == distance {
                return Ok((destination, false));
            }
        }
        Err("movement grid traversal did not reach its derived final cell".into())
    }

    fn casting_move_set_position(&mut self, owner: Uid, pos: (Fp, Fp), dir: (Fp, Fp)) {
        let u = owner as usize;
        self.world.pos[u] = pos;
        if let Some(steer) = self.world.steer[u].as_mut() {
            steer.pos = crate::steering::V2 {
                x: pos.0.as_f32() as f32,
                y: pos.1.as_f32() as f32,
            };
            steer.velocity = crate::steering::V2::ZERO;
        }
        self.world.native_facing[u].last_move_dir = (
            dir.0.as_f32() as f32,
            dir.1.as_f32() as f32,
        );
        if self.world.enemy[u].is_some() {
            self.update_enemy_current_tile(owner, false);
        }
        self.tile_sync_unit(owner);
    }

    fn casting_move_sweep_specs(
        &mut self,
        owner: Uid,
        plan: &Plan,
        index: usize,
    ) -> Vec<crate::buff::SpecId> {
        let key = (owner, plan.path.clone(), index);
        if let Some(specs) = self.enemy_casting_moves.specs.get(&key) {
            return specs.clone();
        }
        let mut specs = Vec::new();
        for buff in &plan.sweeps[index].buffs {
            let spec = crate::systems::components::spec_of(
                buff,
                crate::buff::SourceKind::EnemyTalent,
                &mut self.programs,
            );
            let id = self.buffs.register(spec);
            if !buff.peek.is_empty() {
                self.spec_peek.insert(id, buff.peek.clone());
            }
            specs.push(id);
        }
        self.has_programs = !self.programs.is_empty();
        self.enemy_casting_moves.specs.insert(key, specs.clone());
        specs
    }

    fn casting_move_sweep(
        &mut self,
        owner: Uid,
        state: &mut Move,
        start: (Fp, Fp),
        end: (Fp, Fp),
    ) -> Result<(), String> {
        let length = crate::route::distance(start, end);
        let direction = if length > Fp::ZERO {
            ((end.0 - start.0).div(length), (end.1 - start.1).div(length))
        } else {
            state.direction
        };
        for index in 0..state.plan.sweeps.len() {
            let sweep = &state.plan.sweeps[index];
            let targets = self
                .world
                .registered_units
                .iter()
                .copied()
                .filter(|&target| {
                    target != owner
                        && self.world.alive[target as usize]
                        && !state.hit[index].contains(&target)
                        && self.passes(owner, target, sweep.filter)
                        && super::projectile::segment_hit(
                            start,
                            direction,
                            length,
                            self.world.pos[target as usize],
                            sweep.radius,
                        )
                        .is_some()
                })
                .collect::<Vec<_>>();
            let specs = self.casting_move_sweep_specs(owner, &state.plan, index);
            for target in targets {
                state.hit[index].insert(target);
                for &spec in &specs {
                    let epoch = self.node_refusal_epoch;
                    if let Some(id) = self.add_buff(spec, target, Some(owner)) {
                        state.attached.push(id);
                    }
                    if self.node_refusal_epoch != epoch {
                        return Err(format!(
                            "movement sweep payload refused: {}",
                            state.plan.sweeps[index].path
                        ));
                    }
                    if !self.world.alive[owner as usize]
                        || self.enemy_casting_moves.generations.get(&owner) != Some(&state.id)
                    {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }

    fn casting_move_clear(&mut self, state: &mut Move) -> Result<(), String> {
        let epoch = self.node_refusal_epoch;
        for id in std::mem::take(&mut state.attached) {
            if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|b| !b.finished)
            {
                self.remove_buff(id, "casting_move_clear");
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("movement sweep finish payload refused".into())
        } else {
            Ok(())
        }
    }

    fn casting_move_complete(
        &mut self,
        owner: Uid,
        mut state: Move,
        reason: i64,
    ) -> Result<bool, String> {
        if self.enemy_casting_moves.generations.get(&owner) == Some(&state.id) {
            self.enemy_casting_moves.generations.remove(&owner);
            self.enemy_casting_moves.paths.remove(&owner);
        }
        self.casting_move_clear(&mut state)?;
        if let Some(steer) = self.world.steer[owner as usize].as_mut() {
            steer.velocity = crate::steering::V2::ZERO;
        }
        self.enemy_casting_moves
            .completed
            .insert(owner, (state.plan.path.clone(), reason));
        if self.world.alive[owner as usize] {
            if let Some(actions) = state.plan.end_actions.get(&reason) {
                let epoch = self.node_refusal_epoch;
                let cx = crate::systems::nodes::Ctx {
                    source: Some(owner),
                    target: Some(owner),
                    main_target: state.target,
                    ..Default::default()
                };
                self.run_list(&cx, actions);
                if self.node_refusal_epoch != epoch {
                    return Err(format!(
                        "movement end actions refused: {} reason {reason}",
                        state.plan.path
                    ));
                }
            }
        }
        Ok(self.enemy_casting_moves.moves.contains_key(&owner))
    }

    pub(crate) fn enemy_casting_move_start(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
        target: Option<Uid>,
    ) -> Result<Fp, String> {
        self.enemy_casting_move_end(owner, None)?;
        if self.enemy_casting_moves.moves.contains_key(&owner) {
            return Err("movement replaced during previous end actions".into());
        }
        if plan.speed <= Fp::ZERO {
            return Err("movement speed must be positive".into());
        }
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .unwrap_or(false)
        {
            return Err("movement owner is finished".into());
        }
        let target = if let Some(id) = &plan.target_id {
            match target {
                Some(target)
                    if self
                        .world
                        .alive
                        .get(target as usize)
                        .copied()
                        .unwrap_or(false)
                        && self.world.unit_meta[target as usize].id == *id
                        && plan
                            .target_filter
                            .is_none_or(|filter| self.passes(owner, target, filter)) =>
                {
                    Some(target)
                }
                Some(_) => return Err(format!("RushAttack target does not match asset ID {id}")),
                None => self.world.registered_units.iter().copied().find(|&u| {
                    self.world.alive[u as usize]
                        && self.world.unit_meta[u as usize].id == *id
                        && plan
                            .target_filter
                            .is_none_or(|filter| self.passes(owner, u, filter))
                }),
            }
        } else {
            target.filter(|&u| self.world.alive.get(u as usize).copied().unwrap_or(false))
        };
        if target.is_none() && !plan.allow_no_target {
            return Err("movement cast has no valid target".into());
        }
        let start = self.world.pos[owner as usize];
        // Assumption for the text's locked rush target: capture direction
        // and destination at launch. Target motion does not make a homing
        // path; the authored target-death flag remains independently active.
        let offset = target.map(|t| {
            (
                self.world.pos[t as usize].0 - start.0,
                self.world.pos[t as usize].1 - start.1,
            )
        });
        let target_distance = offset.map(|o| crate::route::distance((Fp::ZERO, Fp::ZERO), o));
        let mut direction = match offset.zip(target_distance).filter(|(_, d)| *d > Fp::ZERO) {
            Some((o, d)) => (o.0.div(d), o.1.div(d)),
            None => {
                let face = self.world.native_facing[owner as usize]
                    .body_direction
                    .vector();
                (Fp::from_f32(face.0), Fp::from_f32(face.1))
            }
        };
        if plan.backwards {
            direction = (-direction.0, -direction.1);
        }
        let mut distance = plan
            .distance
            .or(target_distance)
            .ok_or("movement distance needs a target")?;
        if plan.check_reach_target && !plan.backwards {
            if let Some(target_distance) = target_distance {
                distance = distance.min(target_distance);
            }
        }
        let duration = plan.pre_delay + distance.div(plan.speed);
        self.enemy_casting_moves.next += 1;
        let id = self.enemy_casting_moves.next;
        self.enemy_casting_moves.generations.insert(owner, id);
        self.enemy_casting_moves
            .paths
            .insert(owner, plan.path.clone());
        self.enemy_casting_moves.completed.remove(&owner);
        self.enemy_casting_moves.moves.insert(
            owner,
            Move {
                id,
                hit: vec![Default::default(); plan.sweeps.len()],
                attached: vec![],
                start_at: self.play_time + plan.pre_delay,
                last_at: self.play_time,
                remaining: distance,
                released: false,
                plan,
                target,
                direction,
            },
        );
        Ok(duration)
    }

    /// True means this owner's current movement is still live. Natural stop
    /// (1), wall stop (2), and interruption/target loss (3) remain distinct.
    pub(crate) fn enemy_casting_move_tick(&mut self, owner: Uid) -> Result<bool, String> {
        let Some(mut state) = self.enemy_casting_moves.moves.remove(&owner) else {
            return Ok(false);
        };
        if !self
            .world
            .alive
            .get(owner as usize)
            .copied()
            .unwrap_or(false)
            || self.world.abnormal[owner as usize]
                & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN)
                != 0
            || (state.plan.stop_if_target_dead
                && state.target.is_some_and(|t| !self.world.alive[t as usize]))
        {
            return self.casting_move_complete(owner, state, 3);
        }
        if self.play_time < state.start_at {
            state.last_at = self.play_time;
            self.enemy_casting_moves.moves.insert(owner, state);
            return Ok(true);
        }
        if !state.released {
            self.release_block(owner);
            state.released = true;
        }
        let delta = (self.play_time - state.last_at.max(state.start_at)).max(Fp::ZERO);
        state.last_at = self.play_time;
        let distance = state.plan.speed.mul(delta).min(state.remaining);
        let start = self.world.pos[owner as usize];
        let (end, collision) =
            match self.casting_move_segment(&state.plan, start, state.direction, distance) {
                Ok(value) => value,
                Err(error) => {
                    self.enemy_casting_moves.generations.remove(&owner);
                    self.enemy_casting_moves.paths.remove(&owner);
                    self.casting_move_clear(&mut state)?;
                    return Err(error);
                }
            };
        let travelled = crate::route::distance(start, end);
        let epoch = self.node_refusal_epoch;
        self.casting_move_set_position(owner, end, state.direction);
        if self.node_refusal_epoch != epoch {
            self.enemy_casting_moves.generations.remove(&owner);
            self.enemy_casting_moves.paths.remove(&owner);
            self.casting_move_clear(&mut state)?;
            return Err("movement root-tile callback refused".into());
        }
        if self.world.alive[owner as usize]
            && self.enemy_casting_moves.generations.get(&owner) == Some(&state.id)
        {
            if let Err(error) = self.casting_move_sweep(owner, &mut state, start, end) {
                self.enemy_casting_moves.generations.remove(&owner);
                self.enemy_casting_moves.paths.remove(&owner);
                self.casting_move_clear(&mut state)?;
                return Err(error);
            }
        }
        state.remaining = (state.remaining - travelled).max(Fp::ZERO);
        if !self.world.alive[owner as usize]
            || self.enemy_casting_moves.generations.get(&owner) != Some(&state.id)
        {
            if self.enemy_casting_moves.generations.get(&owner) == Some(&state.id) {
                self.enemy_casting_moves.generations.remove(&owner);
                self.enemy_casting_moves.paths.remove(&owner);
            }
            self.casting_move_clear(&mut state)?;
            return Ok(self.enemy_casting_moves.moves.contains_key(&owner));
        }
        if collision {
            return self.casting_move_complete(owner, state, 2);
        }
        if state.remaining <= Fp::ZERO {
            return self.casting_move_complete(owner, state, 1);
        }
        self.enemy_casting_moves.moves.insert(owner, state);
        Ok(true)
    }

    pub(crate) fn enemy_casting_move_end(
        &mut self,
        owner: Uid,
        path: Option<&str>,
    ) -> Result<(), String> {
        let matches = self
            .enemy_casting_moves
            .paths
            .get(&owner)
            .is_some_and(|active| path.is_none_or(|path| path == active));
        if !matches {
            if path.is_none() {
                self.enemy_casting_moves.generations.remove(&owner);
                self.enemy_casting_moves.paths.remove(&owner);
            }
            return Ok(());
        }
        self.enemy_casting_moves.generations.remove(&owner);
        self.enemy_casting_moves.paths.remove(&owner);
        if let Some(state) = self.enemy_casting_moves.moves.remove(&owner) {
            self.casting_move_complete(owner, state, 3)?;
        }
        if let Some(steer) = self.world.steer[owner as usize].as_mut() {
            steer.velocity = crate::steering::V2::ZERO;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        component::TargetFilter,
        enemy_casting_move::{Kind, Sweep},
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
        // Module tests use one real map, with a controlled straight ground row.
        let ground = b
            .level
            .tiles
            .iter()
            .find(|t| t.height_type == 0 && t.walkable() && t.kind != TileKind::Hole)
            .unwrap()
            .clone();
        for tile in &mut b.level.tiles {
            *tile = ground.clone();
        }
        let owner = b.world.spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ONE), attrs());
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(4), Fp::ONE), attrs());
        b.world.unit_meta[target as usize].id = "trap_059_peacokfool".into();
        b.buffs.ensure_owner(owner);
        b.buffs.ensure_owner(target);
        (b, owner, target)
    }
    fn rush() -> Plan {
        crate::enemy_casting_move::compile(
            "enemy_5011_mstrfd",
            "enemy_5011_mstrfd/Modes/Default/Skills/Rush",
            &|k| (k == "move_speed").then_some(8.),
        )
        .unwrap()
    }
    #[test]
    // TEXT RushAttack move_speed "蓄力后冲向锁定目标" (_preDelay=3, move_speed=8)
    fn preparation_keeps_position_then_moves_at_eight_to_the_asset_selected_target() {
        let (mut b, owner, target) = field();
        let p = Arc::new(rush());
        let from = b.world.pos[owner as usize];
        assert_eq!(
            b.enemy_casting_move_start(owner, p, None).unwrap(),
            Fp::from_data(3.5)
        );
        b.play_time = Fp::from_data(2.99);
        assert!(b.enemy_casting_move_tick(owner).unwrap());
        assert_eq!(b.world.pos[owner as usize], from);
        b.play_time = Fp::from_data(3.25);
        assert!(b.enemy_casting_move_tick(owner).unwrap());
        assert_eq!(b.world.pos[owner as usize].0, Fp::from_int(2));
        b.play_time = Fp::from_data(3.5);
        assert!(!b.enemy_casting_move_tick(owner).unwrap());
        assert_eq!(b.world.pos[owner as usize], b.world.pos[target as usize]);
    }
    #[test]
    // TEXT enemy_1573_pyczog Rush1.dist "若撞上高台会停止冲刺，对经过的我方单位造成伤害"
    fn swept_hits_are_once_per_unit_and_grid_boundary_stops_at_high_ground() {
        let (mut b, owner, target) = field();
        let mut p = rush();
        p.kind = Kind::Jump;
        p.target_id = None;
        p.pre_delay = Fp::ZERO;
        p.speed = Fp::from_int(2);
        p.distance = Some(Fp::from_int(8));
        p.check_reach_target = false;
        let original = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_1393_dhele").unwrap(),
            "enemy_1393_dhele",
        )
        .unwrap();
        let raw = original
            .comps
            .iter()
            .find(|c| c.class == "ProjectileToTileAbility" && c.path.ends_with("/Enhance"))
            .unwrap()
            .buffs["_activeBuffs"][0]
            .clone();
        let buff = crate::component::bind_buff(
            &raw,
            &|k| (k == "atk_scale_magic").then_some(1.),
            true,
            true,
        )
        .unwrap()
        .unwrap();
        p.sweeps = vec![Sweep {
            path: "text_move_sweep".into(),
            radius: Fp::from_data(0.3),
            filter: TargetFilter {
                same_side: false,
                side_any: false,
                motion: 3,
                category: 1,
                tf: false,
                atf: false,
             selective: None, },
            buffs: vec![buff],
        }];
        let across = b.world.spawn(Side::Ally, 1, (Fp::ONE, Fp::ONE), attrs());
        b.buffs.ensure_owner(across);
        let wall = Cell { row: 1, col: 3 };
        b.level.tiles[(wall.row * b.level.width + wall.col) as usize].height_type = 1;
        let cost = b.cost;
        p.end_actions.insert(
            2,
            vec![crate::nodes::Op::ModifyCost {
                src: crate::nodes::Role::Source,
                delta: 3,
            }],
        );
        b.enemy_casting_move_start(owner, Arc::new(p), Some(target))
            .unwrap();
        let hp = b.world.hp[across as usize];
        b.play_time = Fp::from_data(0.5);
        assert!(b.enemy_casting_move_tick(owner).unwrap());
        let after = b.world.hp[across as usize];
        assert!(after < hp);
        b.play_time = Fp::from_data(0.6);
        assert!(b.enemy_casting_move_tick(owner).unwrap());
        assert_eq!(b.world.hp[across as usize], after);
        b.play_time = Fp::from_int(2);
        assert!(!b.enemy_casting_move_tick(owner).unwrap());
        assert_eq!(World::cell_of(b.world.pos[owner as usize]).col, 2);
        assert_eq!(b.cost, cost + 3);
        assert_eq!(b.enemy_casting_moves.completed[&owner].1, 2);
    }
    #[test]
    // TEXT RushAttack _interuptIfTargetDead "冲向锁定目标" (目标失效时停止，死亡/结束清理)
    fn target_loss_and_explicit_end_retire_motion_without_arrival_actions() {
        let (mut b, owner, target) = field();
        b.enemy_casting_move_start(owner, Arc::new(rush()), Some(target))
            .unwrap();
        b.world.alive[target as usize] = false;
        assert!(!b.enemy_casting_move_tick(owner).unwrap());
        assert!(b.enemy_casting_moves.moves.is_empty());
        b.world.alive[target as usize] = true;
        b.enemy_casting_move_start(owner, Arc::new(rush()), Some(target))
            .unwrap();
        b.enemy_casting_move_end(owner, None).unwrap();
        assert!(b.enemy_casting_moves.moves.is_empty());
        b.enemy_casting_move_start(owner, Arc::new(rush()), Some(target))
            .unwrap();
        b.world.alive[owner as usize] = false;
        assert!(!b.enemy_casting_move_tick(owner).unwrap());
        assert!(b.enemy_casting_moves.generations.is_empty());
        assert!(b.enemy_casting_moves.paths.is_empty());
    }
}
