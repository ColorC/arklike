//! [STUB TileSelector/SpawnTokenOnTargetTile] Real cells and ordinary deployed
//! entities; handbook geometry and authored counts are resolved before casting.
use crate::{
    battle::Battle,
    data::Cell,
    enemy_casting_tile::TileShot,
    enemy_tile_cast_deployment_hosts::{self as model, Area, Payload, Spawn},
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    pub(crate) fn run_tile_deployment_node(&mut self, cx: &Ctx, p: &model::Node) -> bool {
        if let model::Node::Spawn(p) = p {
            return self.run_tile_deployment(cx, p);
        }
        let result = (|| -> Result<bool, String> {
            match p {
                model::Node::Spawn(_) => unreachable!(),
                model::Node::Giant(target) => {
                    let Some(target) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let Some(e) = self.world.enemy[target as usize] else {
                        return Ok(false);
                    };
                    let key = &self.level.enemies[e.template as usize].prefab;
                    let prefab = crate::prefab::get()
                        .enemy(key)
                        .ok_or("giant boss prefab missing")?;
                    Ok(prefab
                        .comps
                        .iter()
                        .any(|c| c.class.contains("GiantBoss") || c.opt_i64("_isGiantBoss") != 0))
                }
                model::Node::Rebuild {
                    target,
                    owner,
                    range,
                } => {
                    let Some(target) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let Some(owner) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let grids = model::assets()["ranges"][range]
                        .as_array()
                        .ok_or("rebuild range missing")?;
                    let root = World::cell_of(self.world.pos[owner as usize]);
                    let Some(op) = self.world.op[target as usize].as_ref() else {
                        return Ok(false);
                    };
                    let build = if op.melee { 1 } else { 2 };
                    let cells = grids
                        .iter()
                        .map(|g| Cell {
                            row: root.row + g[0].as_i64().unwrap() as i32,
                            col: root.col + g[1].as_i64().unwrap() as i32,
                        })
                        .filter(|&c| {
                            self.level.tile(c).is_some_and(|t| t.buildable & build != 0)
                                && self.op_at_cell[(c.row * self.level.width + c.col) as usize]
                                    .is_none()
                        })
                        .collect::<Vec<_>>();
                    if cells.is_empty() {
                        return Ok(false);
                    }
                    self.rng_rolls += 1;
                    let cell =
                        cells[(self.rng.next_f64() * cells.len() as f64) as usize % cells.len()];
                    let old = self.world.op[target as usize].as_ref().unwrap().tile;
                    let i = (old.row * self.level.width + old.col) as usize;
                    if self.op_at_cell[i] == Some(target) {
                        self.op_at_cell[i] = None
                    }
                    for enemy in self.live_enemies.clone() {
                        if self.world.blocked_by[enemy as usize] == Some(target) {
                            self.release_block(enemy);
                        }
                    }
                    self.world.op[target as usize].as_mut().unwrap().tile = cell;
                    self.op_at_cell[(cell.row * self.level.width + cell.col) as usize] =
                        Some(target);
                    self.cleanup_place(target, crate::route::centre(cell));
                    self.rebuild_range(target);
                    Ok(true)
                }
                model::Node::Route { target, host } => {
                    let Some(target) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let Some(host) = self.node_role(cx, *host) else {
                        return Ok(false);
                    };
                    if self.world.enemy[target as usize].is_none() {
                        return Ok(false);
                    }
                    let root = World::cell_of(self.world.pos[host as usize]);
                    let cells = (-1..=1)
                        .flat_map(|row| {
                            (-1..=1).map(move |col| Cell {
                                row: root.row + row,
                                col: root.col + col,
                            })
                        })
                        .filter(|&c| {
                            c != root
                                && self.level.tile(c).is_some_and(|t| t.passable_mask & 1 != 0)
                        })
                        .collect::<Vec<_>>();
                    if cells.is_empty() {
                        return Ok(false);
                    }
                    self.rng_rolls += 1;
                    let cell =
                        cells[(self.rng.next_f64() * cells.len() as f64) as usize % cells.len()];
                    // [STUB OverwriteEnemyRoute] A newly routed summon leaves
                    // its stationary placement state; ordinary control Buffs
                    // keep their own timers and are not discarded.
                    let stationary = self.buffs.by_owner[target as usize]
                        .iter()
                        .copied()
                        .filter(|&id| {
                            !self.buffs.insts[id as usize].finished
                                && self.buffs.spec_of(id).abnormal
                                    & crate::buff::ABN_UNMOVABLE_PRIVATE
                                    != 0
                        })
                        .collect::<Vec<_>>();
                    for id in stationary {
                        self.remove_buff(id, "runtime_route_rebuilt");
                    }
                    self.release_block(target);
                    self.cleanup_place(target, crate::route::centre(cell));
                    if let Some(m) = self.world.mover[host as usize] {
                        self.world.mover[target as usize] = Some(m);
                    }
                    // Continue along a fresh route to the inherited endpoint.
                    Ok(self.run_attack_payload_node(
                        &Ctx {
                            source: Some(host),
                            target: Some(target),
                            ..Default::default()
                        },
                        &crate::enemy_attack_payload_hosts::Node::RouteToEnd {
                            target: crate::nodes::Role::Target,
                        },
                    ))
                }
            }
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(crate::backend::Mech::Component, e);
                false
            }
        }
    }
    pub(crate) fn tile_deployment_cells(
        &mut self,
        owner: Uid,
        raw: &crate::prefab::Comp,
        p: &crate::prefab::EnemyPrefab,
        randomize: bool,
    ) -> Result<Vec<Cell>, String> {
        let kind = raw.opt_i64("_filterType");
        if !matches!(kind, 0 | 1 | 2 | 8 | 14 | 15 | 21 | 23 | 24 | 26 | 38 | 39 | 41) {
            return Err(format!("tile selector filter {kind} unsupported"));
        }
        let root = World::cell_of(self.world.pos[owner as usize]);
        let mut cells = Vec::new();
        let options = &raw.opts["_options"];
        let n = |k: &str| options[k].as_i64().unwrap_or(0);
        let occupants = |cell: Cell| {
            self.world
                .registered_units
                .iter()
                .copied()
                .filter(|&u| {
                    self.world.alive[u as usize]
                        && World::cell_of(self.world.pos[u as usize]) == cell
                })
                .collect::<Vec<_>>()
        };
        let chars = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                self.world.alive[u as usize]
                    && self.world.unit_meta[u as usize].actual_character
                    && self.target_side_matches(owner, u, raw.opt_i64("_targetSide"))
                    && self.unit_category(u) & raw.opt_i64("_targetCategory") != 0
            })
            .collect::<Vec<_>>();
        // [STUB TileSelector._DoFilter] Filter 2 removes cells whose
        // Character passes its authored TargetOptions, not every occupied cell.
        let matches_character=|u:Uid| {
            self.world.op[u as usize].is_some()
                && self.passes(owner,u,crate::component::TargetFilter{
                    same_side:raw.opt_i64("_targetSide")==1,side_any:raw.opt_i64("_targetSide")==3,
                    motion:raw.opt_i64("_targetMotion"),category:raw.opt_i64("_targetCategory"),tf:true,atf:true,
                 selective: None, })
                && self.passes_masks(u,(if raw.opt_i64("_needProfessionMask")!=0{raw.opt_i64("_professionMask")}else{0},if raw.opt_i64("_checkUnitType")!=0{raw.opt_i64("_unitTypeMask")}else{0}))
                && (raw.opt_i64("_excludeCamouflagCharacter")==0||self.world.abnormal[u as usize]&crate::buff::ABN_CAMOUFLAGE==0)
        };
        let output_tokens=p.comps.iter().filter(|a|a.class=="SpawnTokenOnTileAbility"&&a.opts.get("_selector").and_then(|v|v["$ref"].as_str()).is_some_and(|r|r==format!("{}#{}",raw.path,raw.class)))
            .filter_map(|a|a.opts.get("_tokenToSpawn").and_then(|v|v["inst"]["characterKey"].as_str())).collect::<Vec<_>>();
        let radius = p
            .circle_ranges
            .get(&raw.path)
            .or_else(|| p.physics_ranges.get(&raw.path))
            .and_then(|r| {
                r.radius.map(|v| {
                    Fp::from_data(v).mul(if r.scaleble {
                        self.world.enemy[owner as usize].map_or(Fp::ONE, |e| e.range_radius)
                    } else {
                        Fp::ONE
                    })
                })
            });
        let grid=p.at(&raw.path).find(|c|c.class=="ConstBoxRange").map(|r|{
            if r.opt_i64("_extendable")!=0||r.opt_i64("_useBlackboardRangeId")!=0{return Err("tile ConstBoxRange dynamic options unsupported".to_string());}
            crate::selector_runtime::fixed_grid(r.opt_str("_rangeId")).ok_or_else(||format!("tile ConstBoxRange {}: source grid not extracted",r.opt_str("_rangeId")))
        }).transpose()?;
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let cell = Cell { row, col };
                let tile = self.level.tile(cell).ok_or("tile candidate missing")?;
                if grid.is_some_and(|g|!self.fixed_grid_contains_cell(owner,g,cell)){continue;}
                if raw.opt_i64("_excludeOwnerRootTile") != 0 && cell == root {
                    continue;
                }
                if radius.is_some_and(|r| {
                    crate::route::distance(
                        self.world.pos[owner as usize],
                        crate::route::centre(cell),
                    ) > r
                }) {
                    continue;
                }
                if n("checkHeightType") != 0 && tile.height_type != n("heightType") {
                    continue;
                }
                let build = n("buildableType");
                let pass = n("passableMask");
                if build != 0
                    && tile.buildable & build == 0
                    && !(tile.buildable == 0 && n("allowNoneBuildableType") != 0)
                {
                    continue;
                }
                if pass != 0
                    && tile.passable_mask & pass == 0
                    && !(tile.passable_mask == 0 && n("allowNonePassableMask") != 0)
                {
                    continue;
                }
                if n("allowAllAdvancedBuildableMask") == 0
                    && (tile.advanced_buildable_mask & n("advancedBuildableMask") != 0)
                        == (n("advancedBuildableMaskExcept") != 0)
                {
                    continue;
                }
                if raw.opt_i64("_ignoreHitRange")==0 && !self.env_source_tile_hit_range(owner,(row*self.level.width+col)as usize)? {continue;}
                let on = occupants(cell);
                let chosen = match kind {
                    // A permanent seal is already a blocked deployment cell.
                    // Other admitted occupants retain their actual UID for
                    // the authored on-tile action before token creation.
                    2 => tile.buildable != 0 && !on.iter().any(|&u|matches_character(u)||output_tokens.contains(&self.world.unit_meta[u as usize].id.as_str())),
                    8 | 41 => {
                        raw.opts["_tileOrTokenIdListPreferred"]
                            .as_array()
                            .ok_or("tile preferred identifiers missing")?
                            .iter()
                            .any(|k| {
                                let tokens=on.iter().copied().filter(|&u|self.world.op[u as usize].is_some()).collect::<Vec<_>>();
                                if tokens.is_empty(){k.as_str()==Some(&tile.key)}else{tokens.iter().any(|&u|k.as_str()==Some(&self.world.unit_meta[u as usize].id))}
                            })
                            && (kind != 41
                                || !self
                                    .enemy_casting_tiles
                                    .shots
                                    .iter()
                                    .any(|s| s.cell == cell && s.expires > self.play_time))
                    }
                    14 | 15 | 24 | 26 => {
                        chars.iter().any(|u| on.contains(u))
                            && (kind != 26 || tile.height_type == 0)
                    }
                    38 => {
                        (cell.row - root.row).abs() <= 1
                            && (cell.col - root.col).abs() <= 1
                            && cell != root
                            && !on.iter().any(|&u| {
                                self.world.enemy[u as usize].is_some_and(|e| {
                                    raw.opts["_enemyKeys"].as_array().is_some_and(|keys| {
                                        keys.iter().any(|k| {
                                            k.as_str()
                                                == Some(
                                                    &self.level.enemies[e.template as usize].prefab,
                                                )
                                        })
                                    })
                                })
                            })
                    }
                    39 => {
                        on.is_empty()
                            && chars.iter().any(|&u| {
                                let c = World::cell_of(self.world.pos[u as usize]);
                                (c.row - cell.row).abs() + (c.col - cell.col).abs() == 1
                            })
                    }
                    21 | 23 => on.is_empty() && tile.buildable != 0,
                    _ => true,
                };
                if chosen {
                    cells.push(cell)
                }
            }
        }
        if matches!(kind, 14 | 15) {
            let count = |cell: Cell| {
                chars
                    .iter()
                    .filter(|&&u| {
                        let c = World::cell_of(self.world.pos[u as usize]);
                        (c.row - cell.row).abs() <= 1 && (c.col - cell.col).abs() <= 1
                    })
                    .count()
            };
            cells.sort_by_key(|&c| {
                if kind == 14 {
                    usize::MAX - count(c)
                } else {
                    count(c)
                }
            });
        } else if randomize
            && (raw.opt_i64("_alwaysRandomInTheEnd") != 0
                || raw.opt_i64("_randomBeforeShrink") != 0)
        {
            for i in (1..cells.len()).rev() {
                self.rng_rolls += 1;
                let j = (self.rng.next_f64() * (i + 1) as f64) as usize;
                cells.swap(i, j.min(i));
            }
        }
        Ok(cells)
    }
    pub(crate) fn run_tile_deployment(&mut self, cx: &Ctx, p: &Spawn) -> bool {
        let result = (|| -> Result<bool, String> {
            let source = self
                .node_role(cx, p.source)
                .ok_or("tile deployment source missing")?;
            let cell = cx
                .tile
                .or_else(|| {
                    self.node_role(cx, p.target)
                        .map(|u| World::cell_of(self.world.pos[u as usize]))
                })
                .ok_or("tile deployment cell missing")?;
            let tile = self.level.tile(cell).ok_or("tile deployment outside map")?;
            if p.check_buildable && (tile.buildable == 0 || tile.advanced_buildable_mask & 1 == 0) {
                return Ok(false);
            }
            let occupants = self
                .world
                .registered_units
                .iter()
                .copied()
                .filter(|&u| {
                    self.world.alive[u as usize]
                        && self.world.op[u as usize].is_some()
                        && World::cell_of(self.world.pos[u as usize]) == cell
                })
                .collect::<Vec<_>>();
            // [STUB SpawnTokenOnTileAbility] On-tile actions retain the
            // selected UID. Never retarget InstantKill to a later occupant.
            // A pure terrain target has no unit actions; its normal occupancy
            // check below protects any character arriving before the spell.
            let epoch = self.node_refusal_epoch;
            if !p.actions.is_empty() {
                if let Some(uid) = self.node_role(cx,p.target) {
                    if !self.world.alive.get(uid as usize).copied().unwrap_or(false)
                        || self.world.op[uid as usize].is_none()
                        || World::cell_of(self.world.pos[uid as usize]) != cell
                        || occupants.iter().any(|&other|other != uid)
                    {
                        return Ok(false);
                    }
                    self.run_list(&Ctx {source:Some(source), target:Some(uid), tile:Some(cell), ..*cx}, &p.actions);
                }
            }
            if epoch != self.node_refusal_epoch {
                return Err("tile spawn occupant action refused".into());
            }
            let occupants = occupants.into_iter().filter(|&uid|self.world.alive[uid as usize]).collect::<Vec<_>>();
            if !occupants.is_empty() && !p.force {
                return Ok(false);
            }
            for uid in occupants {
                self.withdraw_node(uid, false, true, true);
            }
            let before = self.world.len();
            if !self.global_aura_spawn_cell(source, &p.key, cell)? {
                return Ok(false);
            }
            let uid = before as Uid;
            self.world.unit_meta[uid as usize].token_host = Some(source);
            for b in &p.buffs {
                let spec = super::components::spec_of(
                    &b.0,
                    crate::buff::SourceKind::EnemyTalent,
                    &mut self.programs,
                );
                let spec = self.buffs.register(spec);
                self.add_buff(spec, uid, Some(source));
            }
            self.has_programs = !self.programs.is_empty();
            Ok(true)
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(crate::backend::Mech::Component, e);
                false
            }
        }
    }
    pub(crate) fn tile_literal_cleanup(&mut self, shot: &mut TileShot, p: &Payload) {
        if p.lock_cost {
            self.enemy_casting_tiles.cost_locks.remove(&shot.batch);
        }
        let keys = self
            .enemy_casting_tiles
            .literal_buffs
            .keys()
            .filter(|(b, _)| *b == shot.batch)
            .copied()
            .collect::<Vec<_>>();
        for key in keys {
            if let Some(ids) = self.enemy_casting_tiles.literal_buffs.remove(&key) {
                if p.detach_end {
                    for id in ids {
                        self.remove_buff(id, "tile_projectile_stopped");
                    }
                }
            }
        }
        if let Some(state)=&mut shot.extra {self.projectile_controller_event(state,Some(shot.source),shot.trace,crate::projectile_stop_buffs::Event::Stopped{eliminated:false});}
    }
    pub(crate) fn tile_literal_hit(&mut self, shot: &mut TileShot, p: &Payload) -> Result<(), String> {
        let epoch = self.node_refusal_epoch;
        if p.lock_cost {
            self.enemy_casting_tiles.cost_locks.insert(shot.batch);
            return Ok(());
        }
        let centre = crate::route::centre(shot.cell);
        let mut targets = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                if !self.world.alive[u as usize] || !self.passes(shot.source, u, p.filter) {
                    return false;
                }
                let pos = self.world.pos[u as usize];
                let cell = World::cell_of(pos);
                match &p.area {
                    Area::Grid(g) => {
                        g.contains(&(cell.row - shot.cell.row, cell.col - shot.cell.col))
                    }
                    Area::Circle(r) => crate::route::distance(centre, pos) <= *r,
                    Area::Box(x, y) => {
                        (pos.0 - centre.0).abs() < *x && (pos.1 - centre.1).abs() < *y
                    }
                }
            })
            .collect::<Vec<_>>();
        // Text does not state an order inside a splash; ordinary hatred decides
        // any authored cap, while the projectile retains its per-target history.
        targets.sort_by_key(|&u| std::cmp::Reverse(self.native_hatred(u)));
        if p.detach_leave {
            let left = self
                .enemy_casting_tiles
                .literal_buffs
                .keys()
                .filter(|(b, u)| *b == shot.batch && !targets.contains(u))
                .copied()
                .collect::<Vec<_>>();
            for key in left {
                if let Some(ids) = self.enemy_casting_tiles.literal_buffs.remove(&key) {
                    if let Some(hit) = self.enemy_casting_tiles.hit_batches.get_mut(&shot.batch) {
                        hit.remove(&key.1);
                    }
                    for id in ids {
                        self.remove_buff(id, "tile_projectile_leave");
                    }
                }
            }
        }
        let specs = self.casting_tile_register(shot.source, &shot.plan.path, &shot.plan.active);
        for target in targets {
            let hits = self
                .enemy_casting_tiles
                .hit_batches
                .entry(shot.batch)
                .or_default();
            if (p.once && hits.contains(&target))
                || (!hits.contains(&target) && hits.len() >= p.max)
            {
                continue;
            }
            hits.insert(target);
            if p.stop_hits {if let Some(state)=&mut shot.extra {self.projectile_controller_event(state,Some(shot.source),shot.trace,crate::projectile_stop_buffs::Event::StopHit(target));}}
            let damage = shot.atk.mul(shot.plan.atk_scale);
            if damage > Fp::ZERO {
                self.deal_damage(
                    shot.source,
                    target,
                    damage,
                    shot.plan.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            if self.world.alive[target as usize] {
                for &spec in &specs {
                    if let Some(id) = self.add_buff(spec, target, Some(shot.source)) {
                        if p.detach_leave || p.detach_end {
                            self.enemy_casting_tiles
                                .literal_buffs
                                .entry((shot.batch, target))
                                .or_default()
                                .push(id);
                        }
                    }
                }
            }
        }
        if epoch == self.node_refusal_epoch {
            Ok(())
        } else {
            Err("tile projectile hit callback refused".into())
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate as ak_game;
    include!("../../../ak_game/tests/text_enemy_tile_cast_deployment_hosts.rs");
    text_tile_cast_deployment_effects!();
}

#[cfg(all(test, feature = "repo-tests"))]
mod spatial_ranges_tests {
    include!("../../../ak_game/tests/support/text_enemy_tile_spatial_ranges.rs");
}
