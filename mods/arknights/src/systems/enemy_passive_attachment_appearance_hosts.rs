//! [STUB CheckBlockerContainsBuff] Test the actual blocker, never a nearby ally.
impl<S: crate::event::Sink> crate::battle::Battle<S> {
    /// [STUB AppearTalent] Fire the ordinary ability once for an attach.
    pub(crate) fn passive_appearance_attach_cast(
        &mut self,
        owner: crate::world::Uid,
        t: usize,
        i: usize,
    ) {
        let a = self.level.enemies[t].comp.abilities[i].clone();
        let prefab = &self.level.enemies[t].prefab;
        let Some(p) = crate::prefab::get().enemy(prefab) else {
            return;
        };
        if !p.at(&a.path).any(|c| c.class == "AppearTalent") {
            return;
        }
        let n = self.level.enemies[t].comp.abilities.len();
        let Some(state) = self.world.comp[owner as usize].as_mut() else {
            return;
        };
        state.cast_run.resize(n, false);
        if state.cast_run[i] {
            return;
        }
        state.cast_run[i] = true;
        if self.enemy_component_cast_named_target(owner, &a.alias, Some(owner)) != Some(true) {
            self.refuse(
                crate::backend::Mech::Component,
                format!("AppearTalent {} could not start", a.path),
            );
        }
    }
    pub(crate) fn run_passive_appearance(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        p: &crate::enemy_passive_attachment_appearance_hosts::Node,
    ) -> bool {
        match p {
            crate::enemy_passive_attachment_appearance_hosts::Node::ShiningReach {
                smoke,
                victims,
                buffs,
                scale,
            } => {
                let Some((Some(source), Some(target))) = cx.projectile else {
                    return false;
                };
                let selected = match self.find_selector_targets_rng(source, target, smoke, &[]) {
                    Ok(v) => v,
                    Err(e) => {
                        self.refuse(crate::backend::Mech::Component, e);
                        return false;
                    }
                };
                // Assumption: the unspecified packet snapshot uses the caster's
                // attack at impact; all objects, masks, values and duration are authored.
                let attack = self.world.stats[source as usize].atk.mul(*scale);
                // [STUB SelectorHitBehaviour/Shining] Handbook: illumination
                // suppresses both concealment states on every unit in the area.
                // Ordinary immunity Buffs preserve the underlying providers so
                // their states return at the authored smoke-disable deadline.
                let Some(duration) = buffs.first().and_then(|b| b.0.life) else {
                    self.refuse(
                        crate::backend::Mech::Component,
                        "appearance reveal duration missing".into(),
                    );
                    return false;
                };
                let mut reveal = (**victims).clone();
                reveal.side = 3;
                reveal.ignore_target_free = true;
                reveal.ignore_ally_target_free = true;
                let mut spec = crate::buff::BuffSpec::simple(
                    "appearance_illumination",
                    crate::buff::SourceKind::EnemyTalent,
                    Some(duration),
                    vec![],
                );
                spec.abnormal_immune = crate::buff::ABN_INVISIBLE | crate::buff::ABN_CAMOUFLAGE;
                spec.native_abnormal_immune = Ok((1i64 << 9) | (1i64 << 17));
                spec.independent_source = true;
                spec.override_type = crate::buff::OverrideType::Stack;
                spec.max_stack = 1;
                spec.refresh_when_stack_max = true;
                let reveal_spec = self.buffs.register(spec);
                for smoke in selected {
                    for buff in buffs {
                        let spec =
                            self.casting_specs(source, "appearance_smoke", 0, &[(*buff.0).clone()]);
                        if let Some(&id) = spec.first() {
                            self.add_buff(id, smoke, Some(source));
                        }
                    }
                    let targets = match self.find_selector_targets_rng(source, smoke, victims, &[])
                    {
                        Ok(v) => v,
                        Err(e) => {
                            self.refuse(crate::backend::Mech::Component, e);
                            return false;
                        }
                    };
                    let illuminated =
                        match self.find_selector_targets_rng(source, smoke, &reveal, &[]) {
                            Ok(v) => v,
                            Err(e) => {
                                self.refuse(crate::backend::Mech::Component, e);
                                return false;
                            }
                        };
                    for dst in illuminated {
                        self.add_buff(reveal_spec, dst, Some(source));
                    }
                    for dst in targets {
                        self.node_damage(crate::systems::damage::NodePacket {
                            src: Some(source),
                            at: dst,
                            dst,
                            atk: attack,
                            dtype: crate::data::DamageType::Physical,
                            attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                            calc: false,
                            skip: false,
                            unhurtable: true,
                            ignore_for_sp: false,
                        });
                    }
                }
                true
            }
            crate::enemy_passive_attachment_appearance_hosts::Node::Tiles {
                source,
                grid,
                restore,
                build,
            } => {
                let Some(buff) = cx.buff else {
                    return false;
                };
                let changes = if *restore {
                    self.enemy_passive_templates
                        .ranges
                        .remove(&buff)
                        .unwrap_or_default()
                } else {
                    let Some(owner) = self.node_role(cx, *source) else {
                        return false;
                    };
                    let origin = crate::world::World::cell_of(self.world.pos[owner as usize]);
                    let changes = grid
                        .iter()
                        .filter_map(|&(r, c)| {
                            let cell = crate::data::Cell {
                                row: origin.row + r,
                                col: origin.col + c,
                            };
                            self.level
                                .tile(cell)
                                .map(|t| (cell, t.buildable, t.advanced_buildable_mask))
                        })
                        .collect::<Vec<_>>();
                    self.enemy_passive_templates
                        .ranges
                        .entry(buff)
                        .or_insert_with(|| changes.clone());
                    changes
                };
                for (cell, old, advanced) in changes {
                    let index = (cell.row * self.level.width + cell.col) as usize;
                    let tile = &mut self.level.tiles[index];
                    let mut options = match crate::tile_options::current(tile) {
                        Ok(v) => v,
                        Err(e) => {
                            self.refuse(crate::backend::Mech::SpecialTiles, e);
                            return false;
                        }
                    };
                    options.buildable = if *restore {
                        old as i32
                    } else {
                        build.map(i32::from).unwrap_or(options.buildable)
                    };
                    options.advanced = if *restore { advanced as i32 } else { 1 };
                    if let Err(e) =
                        crate::tile_options::rewrite_zero_dirty_routes(tile, options, false)
                    {
                        self.refuse(crate::backend::Mech::SpecialTiles, e);
                        return false;
                    }
                }
                true
            }
            crate::enemy_passive_attachment_appearance_hosts::Node::Finish { win } => {
                if self.outcome.is_none() {
                    self.remaining_battle_end();
                    let result = if *win {
                        crate::battle::Outcome::Win
                    } else {
                        crate::battle::Outcome::Lose
                    };
                    self.outcome = Some(result);
                    let (life, killed, escaped, spawned) =
                        (self.life, self.killed, self.escaped, self.spawned);
                    let refused = self.refused.iter().cloned().collect();
                    self.emit(crate::event::Kind::BattleEnd, None, None, || {
                        crate::event::Payload::End {
                            result: result.name(),
                            life,
                            killed,
                            escaped,
                            spawned,
                            refused,
                        }
                    });
                }
                true
            }
            crate::enemy_passive_attachment_appearance_hosts::Node::Range {
                target,
                attr,
                min,
                max,
                clear,
                refresh,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return false;
                };
                let old = self.world.attrs[owner as usize];
                let value = |r: &crate::nodes::BbRef| {
                    match r {
                        crate::nodes::BbRef::Lit(v) => *v,
                        crate::nodes::BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *r)),
                    }
                    .map(crate::fp::Fp::from_f32)
                };
                let bounds = if *clear {
                    None
                } else {
                    let (Some(min), Some(max)) = (value(min), value(max)) else {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "attribute range live bounds missing".into(),
                        );
                        return false;
                    };
                    if min > max {
                        self.refuse(
                            crate::backend::Mech::Component,
                            "attribute range inverted".into(),
                        );
                        return false;
                    }
                    Some((min, max))
                };
                self.world.attrs[owner as usize].range_overrides[attr.idx()] = bounds;
                if *refresh {
                    self.recompute_attrs(owner, &old);
                }
                true
            }
            crate::enemy_passive_attachment_appearance_hosts::Node::InstanceLog { target, key } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return false;
                };
                let who = self.world.uref(owner);
                let key = key.clone();
                self.emit(crate::event::Kind::ExtraBattleInfo, Some(who), None, || {
                    crate::event::Payload::Raw {
                        logic: serde_json::json!({"key":key,"instance_id":owner})
                            .as_object()
                            .unwrap()
                            .clone(),
                        pre: Default::default(),
                        post: Default::default(),
                    }
                });
                true
            }
            crate::enemy_passive_attachment_appearance_hosts::Node::Blocker {
                target,
                keys,
                all,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return false;
                };
                let Some(blocker) = self.world.blocked_by[owner as usize] else {
                    return false;
                };
                if !self.world.alive[blocker as usize] || keys.is_empty() {
                    return false;
                }
                if *all {
                    keys.iter()
                        .all(|k| self.buffs.contains_enabled(blocker, k, None))
                } else {
                    keys.iter()
                        .any(|k| self.buffs.contains_enabled(blocker, k, None))
                }
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate as ak_game;
    include!("../../../ak_game/tests/text_enemy_passive_attachment_appearance_hosts.rs");
    text_passive_attachment_effects!();
}
