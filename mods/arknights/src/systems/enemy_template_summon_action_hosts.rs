//! [STUB CheckSpecificEnemyCount] Count real living children of this owner;
//! dead children and another owner's summons do not consume its limit.
use crate::{
    battle::Battle, enemy_template_summon_action_hosts::Node, event::Sink, fp::Fp, nodes::BbRef,
    systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn run_template_summon_node(&mut self, cx: &Ctx, node: &Node) -> bool {
        match node {
            Node::GlobalExists(key) => {
                self.level_global_specs.iter().any(|s| s.key == *key)
                    || self.enemy_environment_tiles.globals.contains_key(key)
            }
            Node::FreeElement {
                at,
                element,
                value,
                fallback,
            } => {
                let Some(target) = self.node_role(cx, *at) else {
                    return false;
                };
                let value = match value {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *value)),
                }
                .map(Fp::from_f32)
                .unwrap_or(*fallback);
                self.element_add_optional_shared(
                    None,
                    target,
                    *element,
                    crate::systems::element::element_formula(value.max(Fp::ZERO), Fp::ZERO),
                    Fp::ZERO,
                    0,
                )
            }
            Node::TileBinding {
                source,
                at,
                key,
                target_side,
                add,
                range,
                buff,
            } => {
                let (Some(source), Some(target)) =
                    (self.node_role(cx, *source), self.node_role(cx, *at))
                else {
                    return false;
                };
                if *add {
                    let Some(range) = range
                        .as_ref()
                        .and_then(|r| crate::selector_runtime::fixed_grid(r))
                    else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "removable tile binding range missing".into(),
                        );
                        return false;
                    };
                    let Some(buff) = buff else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "removable tile binding payload missing".into(),
                        );
                        return false;
                    };
                    let center = crate::world::World::cell_of(self.world.pos[target as usize]);
                    let cells = range
                        .iter()
                        .map(|&(dr, dc)| crate::data::Cell {
                            row: center.row + dr,
                            col: center.col + dc,
                        })
                        .filter(|&c| self.level.tile(c).is_some())
                        .collect::<Vec<_>>();
                    if cells.is_empty() {
                        return false;
                    }
                    self.rng_rolls += 1;
                    let i = (self.rng.next_f64() * cells.len() as f64) as usize;
                    let cell = cells[i.min(cells.len() - 1)];
                    self.enemy_template_summons
                        .tiles
                        .insert((key.clone(), source), vec![cell]);
                    if !self.enemy_environment_tiles.globals.contains_key(key) {
                        let spec = crate::systems::components::spec_of(
                            &buff.0,
                            crate::buff::SourceKind::EnemyTalent,
                            &mut self.programs,
                        );
                        let spec = self.buffs.register(spec);
                        self.enemy_environment_tiles.globals.insert(
                            key.clone(),
                            crate::enemy_environment_tile_condition_hosts::TileGlobal {
                                cells: Default::default(),
                                shared: None,
                                target_side: *target_side,
                                spec,
                                held: Default::default(),
                            },
                        );
                    }
                } else {
                    self.enemy_template_summons
                        .tiles
                        .remove(&(key.clone(), source));
                }
                let cells = self
                    .enemy_template_summons
                    .tiles
                    .iter()
                    .filter(|((k, _), _)| k == key)
                    .flat_map(|((_, source), cells)| {
                        cells.iter().map(move |c| ((c.row, c.col), *source))
                    })
                    .collect();
                if let Some(host) = self.enemy_environment_tiles.globals.get_mut(key) {
                    host.cells = cells;
                }
                self.sync_environment_tile_globals();
                if self
                    .enemy_environment_tiles
                    .globals
                    .get(key)
                    .is_some_and(|g| g.cells.is_empty())
                {
                    self.enemy_environment_tiles.globals.remove(key);
                }
                true
            }
            Node::Apopsis(spec) => {
                let Some(host) = self.node_role(cx, spec.source) else {
                    return false;
                };
                let start = crate::world::World::cell_of(self.world.pos[host as usize]);
                let mask = if spec.motion == 1 { 2 } else { 1 };
                let end = [(-1, 0), (0, 1), (1, 0), (0, -1)]
                    .into_iter()
                    .map(|(dr, dc)| crate::data::Cell {
                        row: start.row + dr,
                        col: start.col + dc,
                    })
                    .find(|&c| {
                        self.level
                            .tile(c)
                            .is_some_and(|t| t.passable_mask & mask != 0)
                    });
                let Some(end) = end else { return false };
                let Some(child) =
                    self.summon_runtime_route(host, start, end, spec, (Fp::ZERO, Fp::ZERO))
                else {
                    return false;
                };
                for buff in &spec.buffs {
                    let Some(parent) = cx.buff else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "apopsis birth buff requires parent".into(),
                        );
                        return false;
                    };
                    let sid = self.node_child_spec(buff, parent);
                    self.rt_parent = self.rt_bb.get(&parent).cloned();
                    self.add_buff(sid, child, Some(host));
                    self.rt_parent = None;
                }
                true
            }
            Node::Devour => {
                let (Some(owner), Some(target)) = (cx.source, cx.target) else {
                    return false;
                };
                if !self.world.alive[owner as usize]
                    || !self.world.alive[target as usize]
                    || self.world.blocked_by[owner as usize] != Some(target)
                    || self.enemy_passive_events.devoured.contains(&owner)
                    || self.world.unit_meta[target as usize]
                        .filter_tags
                        .iter()
                        .any(|t| t == "DEVOUR_IMMU")
                {
                    return false;
                }
                let card = self.world.op[target as usize]
                    .as_ref()
                    .filter(|o| (o.template as usize) < self.n_squad)
                    .map(|o| (o.template as usize, o.range_dir));
                self.enemy_passive_events.devoured.insert(owner);
                self.finish_unit_code(
                    target,
                    Some(owner),
                    "devoured",
                    crate::world::finish::HP_ZERO,
                );
                if let Some((card, direction)) = card {
                    self.enemy_template_summons.held.insert(
                        owner,
                        crate::enemy_template_summon_action_hosts::Held { card, direction },
                    );
                    self.enemy_casting_cards.clocks.entry(card).or_insert(
                        crate::enemy_casting_card::CardClock {
                            ordinary: self.cards[card].ready_frame,
                            written: self.cards[card].ready_frame,
                        },
                    );
                    self.enemy_casting_cards
                        .locks
                        .entry(card)
                        .or_default()
                        .push(crate::enemy_casting_card::CardLock {
                            key: "dyrnge_deck".into(),
                            source: Some(owner),
                            end: Fp::from_raw(i64::MAX),
                            frame: u32::MAX,
                        });
                    self.casting_card_tick();
                }
                let mut spec = crate::buff::BuffSpec::simple(
                    "enemy_dyrnge_devour",
                    crate::buff::SourceKind::EnemyTalent,
                    None,
                    vec![],
                );
                spec.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
                    events: vec![(
                        crate::nodes::Ev::BuffFinish,
                        vec![crate::nodes::Op::TemplateSummon(Box::new(
                            Node::ReleaseDevour,
                        ))],
                    )],
                    ..Default::default()
                }));
                let spec = self.buffs.register(spec);
                self.add_buff(spec, owner, Some(target));
                self.comp_switch_mode(owner, 1, "devour");
                true
            }
            Node::ReleaseDevour => {
                let Some(owner) = cx.target else { return false };
                let Some(held) = self.enemy_template_summons.held.get(&owner).cloned() else {
                    return true;
                };
                // Text says spit the swallowed operator back out. Assume the
                // nearest compatible unoccupied buildable tile to this host.
                let pos = self.world.pos[owner as usize];
                let mask = if self.ops[held.card].melee { 1 } else { 2 };
                let cell = self
                    .level
                    .tiles
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| t.buildable & mask != 0 && self.op_at_cell[*i].is_none())
                    .map(|(i, _)| crate::data::Cell {
                        row: i as i32 / self.level.width,
                        col: i as i32 % self.level.width,
                    })
                    .min_by_key(|c| crate::route::distance(pos, crate::route::centre(*c)));
                let Some(cell) = cell else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "devour release has no compatible buildable tile".into(),
                    );
                    return false;
                };
                if let Err(why)=self.squad_deploy_source_check(held.card,cell) {
                    self.refuse(crate::backend::Mech::Component,why);return false;
                }
                self.enemy_template_summons.held.remove(&owner);
                if let Some(locks) = self.enemy_casting_cards.locks.get_mut(&held.card) {
                    locks.retain(|l| l.key != "dyrnge_deck" || l.source != Some(owner));
                }
                self.casting_card_tick();
                self.finish_card_respawn(held.card);
                if let Err(why)=self.try_deploy_squad_unit(held.card, cell, held.direction, 0) {
                    self.refuse(crate::backend::Mech::Component,why);return false;
                }
                true
            }
            Node::Face {
                target,
                source,
                force,
            } => {
                let (Some(target), Some(source)) =
                    (self.node_role(cx, *target), self.node_role(cx, *source))
                else {
                    return false;
                };
                let (a, b) = (
                    self.world.pos[target as usize],
                    self.world.pos[source as usize],
                );
                self.native_face_to(
                    target,
                    ((b.0 - a.0).as_f32(), (b.1 - a.1).as_f32()),
                    *force,
                    false,
                );
                true
            }
            Node::SkipWait { target } => {
                let Some(target) = self.node_role(cx, *target) else {
                    return false;
                };
                let Some(mut mover) = self.world.mover[target as usize] else {
                    return false;
                };
                let Some(mut plan) = self.plans.get(mover.plan as usize).cloned().flatten() else {
                    return false;
                };
                // [STUB EnemySkipWaitCheckPoint] Remove waiting from this
                // child's private route, preserving every move checkpoint.
                for step in &mut plan.steps {
                    if matches!(
                        step,
                        crate::route::Step::WaitSeconds(_)
                            | crate::route::Step::WaitFragment(_)
                            | crate::route::Step::WaitWave(_)
                    ) {
                        *step = crate::route::Step::WaitSeconds(Fp::ZERO);
                    }
                }
                let Some(index) = u16::try_from(self.plans.len()).ok() else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "skip-wait route capacity exceeded".into(),
                    );
                    return false;
                };
                let Some(mut raw) = self
                    .level
                    .routes
                    .get(mover.plan as usize)
                    .cloned()
                    .flatten()
                else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "skip-wait source route missing".into(),
                    );
                    return false;
                };
                for cp in &mut raw.checkpoints {
                    if matches!(cp.ty, 1 | 3 | 4) {
                        cp.time = Fp::ZERO;
                    }
                }
                self.plans.push(Some(plan));
                self.level.routes.push(Some(raw));
                mover.plan = index;
                mover.wait_until = None;
                self.world.mover[target as usize] = Some(mover);
                true
            }
            Node::Count {
                owner,
                enemy,
                limit,
                fallback,
                cmp,
            } => {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return false;
                };
                let limit = match limit {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *limit)),
                }
                .map(Fp::from_f32)
                .unwrap_or(*fallback);
                let count = self
                    .world
                    .registered_units
                    .iter()
                    .filter(|&&uid| {
                        let u = uid as usize;
                        self.world.alive[u]
                            && self.world.host[u] == Some(owner)
                            && self.world.enemy[u].is_some_and(|e| {
                                self.level.enemies[e.template as usize].key == *enemy
                            })
                    })
                    .count();
                cmp.test_source(Fp::from_int(count as i64), limit, true)
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_template_summon_action_hosts_runtime.rs"]
mod tests;
