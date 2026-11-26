//! [STUB Buff lifecycle nodes] Shared graph actions, no enemy-ID dispatch.
use super::nodes::{CancelReason, Ctx};
use crate::{
    battle::Battle,
    enemy_buff_lifecycle_hosts::Plan,
    event::{Kind, Payload, Sink},
    fp::Fp,
};

impl<S: Sink> Battle<S> {
    pub(crate) fn run_buff_lifecycle_host(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match plan {
            Plan::Siege { at, buffs } => {
                let (Some(source), Some(parent)) = (self.node_role(cx, *at), cx.buff) else {
                    return false;
                };
                // [STUB DywqgsCheckChessSiege] Four adjacent chess pieces
                // surround a unit; map boundaries and nondeployable walls
                // close a side. At least one actual piece must be present.
                let chess = self.lifecycle_chess_cells("trap_226_dychss");
                let targets = (0..self.world.len())
                    .filter(|&u| {
                        self.world.alive[u]
                            && self.world.side[u] != self.world.side[source as usize]
                            && (self.world.op[u].is_some()
                                || self.world.unit_meta[u].actual_character)
                    })
                    .map(|u| u as u32)
                    .collect::<Vec<_>>();
                let mut applied = false;
                for target in targets {
                    let cell = crate::world::World::cell_of(self.world.pos[target as usize]);
                    if !self.lifecycle_surrounded(cell, &chess) {
                        continue;
                    }
                    for child in buffs {
                        let sid = self.node_child_spec(child, parent);
                        self.add_buff(sid, target, Some(source));
                    }
                    applied = true;
                }
                applied
            }
            Plan::ChessSpawn {
                at,
                key,
                range,
                count,
                random,
            } => {
                let Some(source) = self.node_role(cx, *at) else {
                    return false;
                };
                let Some(offsets) = self.range_grids.get(range).cloned() else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        format!("chess range {range} missing"),
                    );
                    return false;
                };
                let mut occupied = self.lifecycle_chess_cells(key);
                let targets = (0..self.world.len())
                    .filter(|&u| {
                        self.world.alive[u]
                            && self.world.side[u] != self.world.side[source as usize]
                            && (self.world.op[u].is_some()
                                || self.world.unit_meta[u].actual_character)
                    })
                    .map(|u| crate::world::World::cell_of(self.world.pos[u]))
                    .collect::<Vec<_>>();
                let mut spawned = false;
                for centre in targets {
                    if self.lifecycle_surrounded(centre, &occupied) {
                        continue;
                    }
                    let mut cells = offsets
                        .iter()
                        .map(|&(r, c)| crate::data::Cell {
                            row: centre.row + r,
                            col: centre.col + c,
                        })
                        .filter(|c| {
                            *c != centre
                                && self.level.tile(*c).is_some_and(|t| t.buildable != 0)
                                && !occupied.contains(&(c.row, c.col))
                                && !self.lifecycle_character_at(*c)
                        })
                        .collect::<Vec<_>>();
                    for _ in 0..(*count).min(cells.len()) {
                        let i = if *random {
                            self.roll_index(cells.len())
                        } else {
                            0
                        };
                        let cell = cells.remove(i);
                        match self.global_aura_spawn_cell(source, key, cell) {
                            Ok(true) => {
                                occupied.insert((cell.row, cell.col));
                                spawned = true;
                            }
                            Ok(false) => {}
                            Err(e) => {
                                self.refuse(crate::backend::Mech::Component, e);
                                return false;
                            }
                        }
                    }
                }
                spawned
            }
            Plan::Between {
                at,
                trap,
                enemy,
                count,
                motion,
                offset,
                unharmful,
                wait,
            } => {
                let Some(source) = self.node_role(cx, *at) else {
                    return false;
                };
                let chess = self.lifecycle_chess_cells(trap);
                let mut cells = vec![];
                for row in 0..self.level.height {
                    for col in 0..self.level.width {
                        let cell = crate::data::Cell { row, col };
                        if self.level.tile(cell).is_some_and(|t| t.buildable != 0)
                            && !self.lifecycle_character_at(cell)
                            && !chess.contains(&(row, col))
                            && self.lifecycle_surrounded(cell, &chess)
                        {
                            cells.push(cell);
                        }
                    }
                }
                let mut spawned = false;
                for start in cells {
                    let Some(end) = self
                        .level
                        .routes
                        .iter()
                        .flatten()
                        .map(|r| r.end)
                        .min_by_key(|c| {
                            let dx = i64::from(c.col - start.col);
                            let dy = i64::from(c.row - start.row);
                            dx * dx + dy * dy
                        })
                    else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "chess summon endpoint missing".into(),
                        );
                        return false;
                    };
                    let spec = crate::nodes::RuntimeSummonSpec {
                        snapshot_tile: false,
                        source: *at,
                        target: *at,
                        host: None,
                        key: enemy.clone(),
                        motion: *motion,
                        unharmful: *unharmful,
                        always_count_as_killed: false,
                        wait: *wait,
                        bound: crate::nodes::BbRef::Lit(Some(offset.as_f32())),
                        bound_default: offset.as_f32(),
                        source_grid: None,
                        target_grid: None,
                        source_end: false,
                        no_end: false,
                        certain_offset: (0, 0),
                        avoid_highland: false,
                        buffs: vec![],
                        buffs_source: *at,
                    };
                    for _ in 0..*count {
                        let Some(delta) = self.map_random_offset((
                            offset.as_f32(),
                            offset.as_f32(),
                        )) else {
                            return false;
                        };
                        spawned |= self
                            .summon_runtime_route(source, start, end, &spec, delta)
                            .is_some();
                    }
                }
                spawned
            }
            Plan::ModifierValue {
                out,
                filter_cancelled,
            } => {
                let (Some(b), Some(info)) = (cx.buff, cx.modk) else {
                    return false;
                };
                if *filter_cancelled && self.modifier_is_cancelled(info.cancelled, info.value) {
                    return false;
                }
                self.bb_set(
                    b,
                    *out,
                    self.packet_value.unwrap_or(info.value).as_f32(),
                );
                true
            }
            Plan::Disappear { at, hidden } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                if self.world.disappeared[u as usize] == *hidden {
                    return true;
                }
                if *hidden {
                    self.casting_before_disappear(u);
                } else if !self.casting_before_appear(u) {
                    return false;
                }
                self.world.disappeared[u as usize] = *hidden;
                if *hidden {self.route_lifecycle_target_invalid(u);}
                true
            }
            Plan::Clear { at, durable, retained } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                match self.unit_is_valid(u) {
                    Ok(true)=>{},
                    Ok(false)=>return false,
                    Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return false;},
                }
                let scan=self.buffs.owner_event_iter(u);
                let ids=scan.iter().collect::<Vec<_>>();
                let mut keep=retained.iter().flatten().cloned().collect::<std::collections::BTreeSet<_>>();
                // PC91 10c6fa0 / 6b1290: the whitelist branch protects
                // *keys*, including every key of a durable instance. Empty
                // input calls Clear(false), clearing even durable instances;
                // its bool is immediatelyFinishEffect, not a durable mask.
                if !retained.is_empty() && !durable {
                    for &id in &ids {
                        let spec=self.buffs.spec_of(id);
                        if spec.graph.as_ref().is_some_and(|g|g.literal_durable) {
                            keep.insert(spec.key.clone());
                        }
                    }
                }
                for id in ids {
                    let inst = self.buffs.insts[id as usize];
                    if !inst.finished && !keep.contains(&self.buffs.spec_of(id).key) {
                        self.remove_buff(id, "clear_all_buffs");
                    }
                }
                true
            }
            Plan::SaveHp { at, key, always } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                let Some(id) = self.lifecycle_named_buff(u, key) else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        format!("HP save donor {key} missing"),
                    );
                    return false;
                };
                if *always || self.lifecycle_number(id, "dynamic").is_none() {
                    self.lifecycle_set_number(
                        id,
                        "dynamic",
                        self.world.hp[u as usize].as_f32(),
                    );
                }
                true
            }
            Plan::FetchHp {
                at,
                key,
                value,
                ratio,
            } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                let Some(saved) = self
                    .lifecycle_named_buff(u, key)
                    .and_then(|b| self.lifecycle_number(b, value))
                else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        format!("HP fetch donor {key}/{value} missing"),
                    );
                    return false;
                };
                let target = if *ratio {
                    self.world.stats[u as usize].max_hp.mul(Fp::from_f32(saved))
                } else {
                    Fp::from_f32(saved)
                };
                let delta = target - self.world.hp[u as usize];
                if delta > Fp::ZERO {
                    self.heal_from(cx.source, u, delta);
                } else if delta < Fp::ZERO {
                    self.no_source_damage(u, -delta, false);
                }
                true
            }
            Plan::BossColumns { at, min, max } => {
                let (Some(u), Some(b)) = (self.node_role(cx, *at), cx.buff) else {
                    return false;
                };
                // [STUB AssignGiantBossColRangeToBB] Text distinguishes lateral
                // attacks. Assumption: use the occupied root column when the
                // table does not define a wider logical footprint.
                let col = crate::world::World::cell_of(self.world.pos[u as usize]).col as f32;
                self.bb_set(b, *min, col);
                self.bb_set(b, *max, col);
                true
            }
            Plan::Evade { mask, prob } => {
                let (Some(info), Some((src, dst)), Some(b)) = (cx.modk, cx.modifier, cx.buff)
                else {
                    return false;
                };
                let Some(value) = self.bb_get(b, *prob) else {
                    self.refuse(crate::backend::Mech::Component, "Evade prob missing".into());
                    return false;
                };
                if self.modifier_is_cancelled(info.cancelled, info.value)
                    || !info.damage
                    || !mask.has(info.dtype)
                    || src.is_some_and(|u| {
                        self.ammo_unavoidable(u)
                            || self.active_wz_unavoidable(u)
                            || self.equipment_mode_unavoidable(u, dst, info.dtype)
                    })
                {
                    return false;
                }
                let prob = Fp::from_f32(value);
                if !self.roll(prob) {
                    return false;
                }
                if !self.cancel_live_modifier(CancelReason::Miss, info.value) {
                    return false;
                }
                let s = src.map(|u| self.world.uref(u));
                let d = self.world.uref(dst);
                self.emit(Kind::Dodge, s, Some(d), || Payload::Dodge {
                    prob,
                    rule: "buff_evade",
                });
                if let Some(source) = self.buffs.insts[b as usize].source {
                    let after = self.evade_damage_event(source, src, dst, info, info.shared);
                    self.packet_value = Some(after.value);
                }
                true
            }
            Plan::Attribute {
                at,
                attr,
                formula,
                value,
            } => {
                let (Some(b), Some(owner)) = (cx.buff, self.node_role(cx, *at)) else {
                    return false;
                };
                if owner != self.buffs.insts[b as usize].owner {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "AttributeModifierWithBB requires its owner".into(),
                    );
                    return false;
                }
                let Some(value) = self.bb_get(b, *value) else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "attribute BB value missing".into(),
                    );
                    return false;
                };
                let mut channels = self
                    .buffs
                    .channel_overrides
                    .get(&b)
                    .and_then(|a| a.iter().find(|(a, _)| a == attr))
                    .map(|(_, c)| *c)
                    .unwrap_or_else(|| {
                        let mut c = [Fp::ZERO, Fp::ZERO, Fp::ZERO, Fp::ONE];
                        for &(a, f, v) in &self.buffs.spec_of(b).mods {
                            if a != *attr {
                                continue;
                            }
                            match f {
                                crate::attributes::FormulaItem::Addition => c[0] += v,
                                crate::attributes::FormulaItem::Multiplier => c[1] += v,
                                crate::attributes::FormulaItem::FinalAddition => c[2] += v,
                                crate::attributes::FormulaItem::FinalScaler => {
                                    c[3] = c[3].mul(crate::attributes::process_final_scaler(v))
                                }
                                _ => {}
                            }
                        }
                        c
                    });
                let slot = match formula {
                    crate::attributes::FormulaItem::Addition => 0,
                    crate::attributes::FormulaItem::Multiplier => 1,
                    crate::attributes::FormulaItem::FinalAddition => 2,
                    crate::attributes::FormulaItem::FinalScaler => 3,
                    _ => return false,
                };
                channels[slot] = if slot == 3 {
                    crate::attributes::process_final_scaler(Fp::from_f32(value))
                } else {
                    Fp::from_f32(value)
                };
                self.node_set_attribute_channels(b, *attr, channels);
                true
            }
            Plan::CanAttack { at } => self.node_role(cx, *at).is_some_and(|u| {
                self.world.alive[u as usize]
                    && !self.world.disappeared[u as usize]
                    && self.world.abnormal[u as usize]
                        & (crate::buff::ABN_STUNNED
                            | crate::buff::ABN_DISARMED_ANY
                            | crate::buff::ABN_SLEEP
                            | crate::buff::ABN_FROZEN)
                        == 0
            }),
            Plan::Stationary { at } => self.node_role(cx, *at).is_some_and(|u| {
                !self.enemy_is_moving_by_self(u)
                    || self.world.blocked_by[u as usize].is_some()
                    || self.world.mover[u as usize].is_some_and(|m| m.wait_until.is_some())
            }),
            Plan::RouteMove { at } => self
                .node_role(cx, *at)
                .and_then(|u| self.world.mover[u as usize])
                .is_some_and(|m| {
                    matches!(
                        self.plans[m.plan as usize]
                            .as_ref()
                            .unwrap()
                            .steps
                            .get(m.step as usize),
                        Some(crate::route::Step::MoveTo { .. })
                    )
                }),
            Plan::Reached { at, back, index } => {
                let (Some(u), Some(b)) = (self.node_role(cx, *at), cx.buff) else {
                    return false;
                };
                let Some(index) = self.bb_get(b, *index) else {
                    return false;
                };
                let Some(m) = self.world.mover[u as usize] else {
                    return false;
                };
                let n = self.plans[m.plan as usize].as_ref().unwrap().steps.len();
                let target = if *back {
                    n.saturating_sub(index as usize + 1)
                } else {
                    index as usize
                };
                m.step as usize >= target
            }
            Plan::Hole { at, radius, keys } => {
                let Some(u) = self.node_role(cx, *at) else {
                    return false;
                };
                let pos = self.world.pos[u as usize];
                self.level.tiles.iter().enumerate().any(|(i, t)| {
                    let dx = pos.0 - Fp::from_int((i as i32 % self.level.width) as i64);
                    let dy = pos.1 - Fp::from_int((i as i32 / self.level.width) as i64);
                    (if keys.is_empty() {
                        t.kind == crate::data::TileKind::Hole
                    } else {
                        keys.contains(&t.key)
                    }) && dx.mul(dx) + dy.mul(dy) <= radius.mul(*radius)
                })
            }
        }
    }
    fn lifecycle_chess_cells(&self, key: &str) -> std::collections::BTreeSet<(i32, i32)> {
        (0..self.world.len())
            .filter(|&u| self.world.alive[u] && self.world.unit_meta[u].id == key)
            .map(|u| {
                let c = crate::world::World::cell_of(self.world.pos[u]);
                (c.row, c.col)
            })
            .collect()
    }
    fn lifecycle_character_at(&self, cell: crate::data::Cell) -> bool {
        (0..self.world.len()).any(|u| {
            self.world.alive[u]
                && (self.world.op[u].is_some() || self.world.unit_meta[u].actual_character)
                && crate::world::World::cell_of(self.world.pos[u]) == cell
        })
    }
    fn lifecycle_surrounded(
        &self,
        cell: crate::data::Cell,
        chess: &std::collections::BTreeSet<(i32, i32)>,
    ) -> bool {
        let mut piece = false;
        for (dr, dc) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = crate::data::Cell {
                row: cell.row + dr,
                col: cell.col + dc,
            };
            if chess.contains(&(next.row, next.col)) {
                piece = true;
            } else if self.level.tile(next).is_some_and(|t| t.buildable != 0) {
                return false;
            }
        }
        piece
    }
    fn lifecycle_named_buff(&self, u: u32, key: &str) -> Option<u32> {
        self.buffs
            .by_owner
            .get(u as usize)?
            .iter()
            .copied()
            .find(|&id| {
                !self.buffs.insts[id as usize].finished
                    && self.buffs.spec_of(id).key.eq_ignore_ascii_case(key)
            })
    }
    fn lifecycle_number(&self, id: u32, key: &str) -> Option<f32> {
        let slot = self
            .buffs
            .spec_of(id)
            .graph
            .as_ref()
            .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)));
        slot.and_then(|s| self.rt_bb.get(&id)?.get(s).copied().flatten())
            .or_else(|| {
                self.rt_numbers
                    .get(&id)?
                    .get(&key.to_ascii_lowercase())
                    .copied()
            })
    }
    fn lifecycle_set_number(&mut self, id: u32, key: &str, value: f32) {
        let slot = self
            .buffs
            .spec_of(id)
            .graph
            .as_ref()
            .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)));
        if let Some(s) = slot {
            self.bb_set(id, s as u8, value);
        }
        self.rt_numbers
            .entry(id)
            .or_default()
            .insert(key.to_ascii_lowercase(), value);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{buff::SourceKind, data::GameData, event::NullSink, snapshot::Snapshot};
    fn data() -> &'static GameData {
        static DATA: std::sync::OnceLock<GameData> = std::sync::OnceLock::new();
        DATA.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
    }
    #[test]
    // TEXT enemy_2120_dywqgs ChessSiege "失气": native NOT_WITHDRAWABLE blocks manual retreat until its actual Buff finishes, and forced retreat bypasses it.
    fn siege_native_flag_is_a_real_withdrawal_gate() {
        let snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let mut b = Battle::new(data(), &snap, NullSink, false).unwrap();
        b.cost=99; // Fixture: deploy two real operators for normal/forced retreat cases.
        b.tick();
        let owner = (0..b.world.len())
            .find(|&u| b.world.op[u].is_some() && b.world.alive[u])
            .unwrap() as u32;
        let mut spec =
            crate::buff::BuffSpec::simple("text_siege", SourceKind::EnemyTalent, None, vec![]);
        spec.native_abnormal_flags = Ok(1 << 27);
        let sid = b.buffs.register(spec);
        let id = b.add_buff(sid, owner, Some(owner)).unwrap();
        assert!(!b.withdraw_node(owner, false, false, true));
        assert!(b.world.alive[owner as usize]);
        b.remove_buff(id, "text_siege_open");
        b.tick_buffs(owner);
        assert!(b.withdraw_node(owner, false, false, true));
        let owner = (0..b.world.len())
            .find(|&u| b.world.op[u].is_some() && b.world.alive[u])
            .unwrap() as u32;
        b.add_buff(sid, owner, Some(owner));
        assert!(b.withdraw_node(owner, false, true, true));
    }
    #[test]
    // TEXT enemy_10113_ymgung HoleTileTrigger.range_radius "遇到地穴时短暂起飞一段时间"
    // TEXT enemy_10113_ymgung_2 HoleTileTrigger.range_radius "遇到地穴时短暂起飞一段时间": the shared predicate reads the authored 0.8 radius and tile key, not enemy IDs.
    fn hole_predicate_uses_blackboard_radius_and_actual_tiles() {
        let snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let mut b = Battle::new(data(), &snap, NullSink, false).unwrap();
        let u = b.world.spawn(
            crate::event::Side::Enemy,
            1,
            (Fp::from_data(2.2), Fp::from_int(2)),
            crate::attributes::AttrSet::new([Fp::ONE; crate::attributes::N_ATTR]),
        );
        let cell = crate::data::Cell { row: 2, col: 3 };
        let i = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[i].key = "tile_hole".into();
        b.level.tiles[i].kind = crate::data::TileKind::Hole;
        let raw = serde_json::json!({"_sourceType":"SOURCE","_useCircle":true,"_radius":1.,"_tileKeys":["tile_hole"]});
        let op = crate::enemy_buff_lifecycle_hosts::compile("CheckTileInRange", &raw, &|k| {
            (k == "range_radius").then_some(0.8)
        })
        .unwrap()
        .unwrap();
        let cx = Ctx {
            source: Some(u),
            ..Default::default()
        };
        assert!(b.run_op(&cx, &op));
        b.world.pos[u as usize].0 = Fp::from_data(2.19);
        assert!(!b.run_op(&cx, &op));
    }
    #[test]
    // TEXT enemy_10045_parrot_2 ThrowEnemy.checkpoint "有时会携带": the throw gate uses the authored route checkpoint and its source board.
    // TEXT enemy_2056_smedzi BlinkTrigger "每次移动后": blink is eligible only on a MOVE checkpoint, before the existing attack-state/skill-ready gates.
    fn route_predicates_use_current_checkpoint_and_reverse_index() {
        let snap = Snapshot::from_json(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        let mut b = Battle::new(data(), &snap, NullSink, false).unwrap();
        let u = b.world.spawn(
            crate::event::Side::Enemy,
            1,
            (Fp::ONE, Fp::ONE),
            crate::attributes::AttrSet::new([Fp::ONE; crate::attributes::N_ATTR]),
        );
        b.buffs.ensure_owner(u);
        let sid = b.buffs.register(crate::buff::BuffSpec::simple(
            "text_route_gate",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let buff = b.add_buff(sid, u, Some(u)).unwrap();
        b.plans.push(Some(crate::route::RoutePlan {
            steps: vec![
                crate::route::Step::MoveTo {
                    x: Fp::ONE,
                    y: Fp::ONE,
                    remain_after: Fp::ONE,
                    fallback: false,
                },
                crate::route::Step::WaitSeconds(Fp::ONE),
                crate::route::Step::MoveTo {
                    x: Fp::ONE,
                    y: Fp::ONE,
                    remain_after: Fp::ZERO,
                    fallback: false,
                },
            ],
            ..Default::default()
        }));
        let index = b.plans.len() - 1;
        b.world.mover[u as usize] = Some(crate::world::Mover {
            plan: index as u16,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        let cx = Ctx {
            buff: Some(buff),
            source: Some(u),
            ..Default::default()
        };
        let reached = Plan::Reached {
            at: crate::nodes::Role::Source,
            back: true,
            index: crate::nodes::BbRef::Lit(Some(0.)),
        };
        let moving = Plan::RouteMove {
            at: crate::nodes::Role::Source,
        };
        assert!(!b.run_buff_lifecycle_host(&cx, &reached));
        assert!(b.run_buff_lifecycle_host(&cx, &moving));
        b.world.mover[u as usize].as_mut().unwrap().step = 1;
        assert!(!b.run_buff_lifecycle_host(&cx, &moving));
        b.world.mover[u as usize].as_mut().unwrap().step = 2;
        assert!(b.run_buff_lifecycle_host(&cx, &reached));
    }
}
