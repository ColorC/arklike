//! [STUB casting adjacent nodes] Ordinary projectile, impulse, route and
//! per-instance ability state; no enemy ID dispatch or global-template writes.
use crate::{
    battle::Battle,
    enemy_casting_adjacent::Plan,
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Ev},
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    fn adjacent_value(&self, cx: &Ctx, v: BbRef) -> Result<Fp, String> {
        match v {
            BbRef::Lit(Some(v)) => Ok(Fp::from_f32(v)),
            BbRef::Rt(_) => cx
                .buff
                .and_then(|b| self.bb_get(b, v))
                .map(Fp::from_f32)
                .ok_or("casting adjacent live value missing".into()),
            _ => Err("casting adjacent value missing".into()),
        }
    }
    pub(crate) fn casting_ability_value(&self, owner: Uid, name: &str, key: &str) -> Option<Fp> {
        self.enemy_casting_bridge
            .ability
            .iter()
            .find(|((u, n, k), _)| {
                *u == owner && n.eq_ignore_ascii_case(name) && k.eq_ignore_ascii_case(key)
            })
            .map(|(_, v)| Fp::from_data(*v))
    }
    pub(crate) fn casting_element_ratio(&self, owner: Uid, name: &str, base: Fp) -> Fp {
        self.enemy_casting_held
            .attack_element
            .get(&(owner, name.to_ascii_lowercase()))
            .copied()
            .unwrap_or(base)
    }
    pub(crate) fn casting_bind_live_ability_values(&mut self, buff: u32) {
        let inst = self.buffs.insts[buff as usize];
        let owner = inst.owner;
        let Some(ability) = self.enemy_casting_held.last_ability.get(&owner).cloned() else {
            return;
        };
        let Some(graph) = self.buffs.specs[inst.spec as usize].graph.clone() else {
            return;
        };
        for (slot, key) in graph.rt_keys.iter().enumerate() {
            if let Some(value) = self.casting_ability_value(owner, &ability, key) {
                self.bb_set(buff, slot as u8, value.as_f32());
            }
        }
    }
    /// [STUB EnemyTracePointAwayFromTarget] Prose retreat follows current
    /// movement speed and real ground passability. The ordinary cursor is
    /// paused while tracing the fixed point and resumes at that same step.
    pub(crate) fn casting_retreat_step(&mut self, owner: Uid) -> bool {
        let Some(end) = self.enemy_casting_held.retreats.get(&owner).copied() else {
            return false;
        };
        let start = self.world.pos[owner as usize];
        let d = crate::route::distance(start, end);
        let step = self.world.attrs[owner as usize]
            .get(crate::attributes::Attr::MoveSpeed)
            .mul(self.level.options.move_multiplier)
            .mul(self.dt);
        if step <= Fp::ZERO {
            return true;
        }
        let amount = step.min(d);
        let next = if d <= step {
            end
        } else {
            (
                start.0 + (end.0 - start.0).mul(amount.div(d)),
                start.1 + (end.1 - start.1).mul(amount.div(d)),
            )
        };
        let cell = World::cell_of(next);
        let flying = self.world.motion[owner as usize].mode == 1;
        if self
            .level
            .tile(cell)
            .is_none_or(|t| t.passable_mask & (if flying { 2 } else { 1 }) == 0)
        {
            self.enemy_casting_held.retreats.remove(&owner);
            return true;
        }
        self.world.pos[owner as usize] = next;
        if let Some(steer) = self.world.steer[owner as usize].as_mut() {
            steer.pos = crate::steering::V2 {
                x: next.0.as_f32(),
                y: next.1.as_f32(),
            };
        }
        self.update_enemy_current_tile(owner, false);
        if d <= step {
            self.enemy_casting_held.retreats.remove(&owner);
        }
        true
    }
    pub(crate) fn casting_output_event(&mut self, owner: Uid) {
        self.run_owner_event(owner, Ev::OutputAtkOrHeal, None);
    }
    fn adjacent_cast_input(&self, owner: Uid) -> Option<Uid> {
        self.enemy_casting_held
            .casts
            .iter()
            .filter(|((u, _), _)| *u == owner)
            .max_by_key(|(_, c)| c.id)
            .and_then(|(_, c)| c.target)
            .or_else(|| self.enemy_casting_held.last_input.get(&owner).copied())
    }
    fn casting_adjacent_execute(&mut self, cx: &Ctx, p: &Plan) -> Result<bool, String> {
        match p {
            Plan::HitBuffs(buffs)=>{
                let Some(target)=cx.target.filter(|&u|self.world.alive[u as usize])else{return Ok(false);};
                let epoch=self.node_refusal_epoch;
                let side=usize::from(self.world.enemy[target as usize].is_some());
                for pair in buffs {
                    let buff=pair[side].as_ref().map_err(Clone::clone)?;
                    let spec=self.buffs.register(super::components::spec_of(&buff.0,crate::buff::SourceKind::EnemyTalent,&mut self.programs));
                    self.has_programs=!self.programs.is_empty();
                    self.add_buff(spec,target,cx.source);
                    if epoch!=self.node_refusal_epoch{return Err("projectile carried Buff refused".into());}
                }
                Ok(true)
            },
            Plan::Defaults(values) => {
                let buff = cx.buff.ok_or("default settings buff missing")?;
                for &(slot, value, overwrite) in values {
                    if overwrite || self.bb_get(buff, BbRef::Rt(slot)).is_none() {
                        self.bb_set(buff, slot, value);
                    }
                }
                Ok(true)
            }
            Plan::Emit {
                source,
                name,
                key,
                actions,
                count,
            } => {
                let Some(owner) = self.node_role(cx, *source) else {
                    return Ok(false);
                };
                let selector = self
                    .attached_selector(owner, name)
                    .flatten()
                    .ok_or_else(|| format!("{name}: actual selector missing"))?;
                let targets = self.find_selector_targets_rng(owner, owner, &selector, &[])?;
                let mut spec = (*self
                    .projectile_spec(key)
                    .ok_or_else(|| format!("projectile {key} speed missing"))?)
                .clone();
                spec.actions = actions.clone();
                let ability = self
                    .enemy_casting_held
                    .last_ability
                    .get(&owner)
                    .cloned()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let scale = self.casting_ability_value(owner, &ability, "atk_scale");
                for action in &mut spec.actions {
                    match action {
                        crate::nodes::Op::AdvancedApplyDamage { scale: ratio, .. } => {
                            if let Some(scale) = scale {
                                *ratio = scale;
                            }
                        }
                        crate::nodes::Op::AdvancedApplyDamageRt {
                            src,
                            at,
                            dtype,
                            scale: operand,
                            default,
                        } => {
                            let value = scale
                                .or_else(|| self.adjacent_value(cx, *operand).ok())
                                .unwrap_or(*default);
                            *action = crate::nodes::Op::AdvancedApplyDamage {
                                src: *src,
                                at: *at,
                                dtype: *dtype,
                                scale: value,
                            };
                        }
                        _ => {}
                    }
                }
                for target in targets {
                    for _ in 0..*count {
                        self.spawn_projectile(
                            std::sync::Arc::new(spec.clone()),
                            Some(owner),
                            target,
                            self.world.pos[owner as usize],
                            crate::systems::projectile::Payload::Actions,
                        );
                    }
                }
                Ok(true)
            }
            Plan::Element {
                key: _,
                target,
                name,
                ratio,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                self.enemy_casting_held
                    .attack_element
                    .insert((owner, name.to_ascii_lowercase()), *ratio);
                Ok(true)
            }
            Plan::Force {
                target,
                force,
                length,
                width,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let Some(input) = self.adjacent_cast_input(owner).or(cx.main_target) else {
                    return Ok(false);
                };
                let start = self.world.pos[owner as usize];
                let end = self.world.pos[input as usize];
                let (dx, dy) = ((end.0 - start.0).to_f64(), (end.1 - start.1).to_f64());
                let distance = (dx * dx + dy * dy).sqrt();
                let direction = if distance > 0.000001 {
                    (dx / distance, dy / distance)
                } else {
                    (self.world.facing[owner as usize] as f64, 0.)
                };
                // Text: move the drift boats with a directed wind. The asset's
                // actual selector defines eligible boats; length/width define
                // the forward rectangle. Unspecified edges include equality.
                let plan = self
                    .enemy_casting_held
                    .casts
                    .iter()
                    .filter(|((u, _), _)| *u == owner)
                    .max_by_key(|(_, c)| c.id)
                    .map(|(_, c)| c.plan.clone())
                    .ok_or("wind source cast missing")?;
                let selector = plan
                    .selector
                    .as_ref()
                    .ok_or("wind source selector missing")?;
                let mut selector = (**selector).clone();
                selector.range = crate::component::CRange::Global;
                selector.fixed_grid = None;
                let units = self.find_selector_targets_rng(owner, owner, &selector, &[])?;
                for unit in units {
                    let pos = self.world.pos[unit as usize];
                    let x = (pos.0 - start.0).to_f64();
                    let y = (pos.1 - start.1).to_f64();
                    let along = x * direction.0 + y * direction.1;
                    let across = (-x * direction.1 + y * direction.0).abs();
                    if along >= 0. && along <= length.to_f64() && across <= width.to_f64() / 2. {
                        self.literal_cc_shift_direction(
                            owner,
                            unit,
                            *force,
                            (Fp::from_data(direction.0), Fp::from_data(direction.1)),
                        );
                    }
                }
                Ok(true)
            }
            Plan::Passable { target, mode } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let cell = self.world.motion[owner as usize]
                    .current_tile
                    .unwrap_or_else(|| World::cell_of(self.world.pos[owner as usize]));
                Ok(self
                    .level
                    .tile(cell)
                    .is_some_and(|t| t.passable_mask & (1i64 << *mode) != 0))
            }
            Plan::RouteMotion { target, mode, value } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                // [STUB ChangeEnemyRouteMotionMode] “重生为空中单位”:
                // the same BuffData motion=1 drives both the live motion
                // and its resumed route, rather than restoring default WALK.
                let mode=match value {Some(v)=>self.adjacent_value(cx,*v)?.to_f64() as i32,None=>*mode};
                self.world.motion[owner as usize].path_mode = mode;
                Ok(self.change_motion_mode(owner, mode, false))
            }
            Plan::MarkKilled { target } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let u = owner as usize;
                let Some(enemy) = self.world.enemy[u].as_mut() else {
                    return Ok(false);
                };
                enemy.unharmful = true;
                if !self.world.enemy_marked_killed[u] {
                    if self.live_enemies.contains(&owner) {
                        self.wave_enemy_gone(owner);
                    }
                    self.killed += 1;
                    self.world.enemy_marked_killed[u] = true;
                }
                Ok(true)
            }
            Plan::HeightChanged { target } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                self.update_enemy_current_tile(owner, true);
                Ok(true)
            }
            Plan::Retreat {
                target,
                distance,
                mode,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let Some(input) = self.adjacent_cast_input(owner).or(cx.main_target) else {
                    return Ok(false);
                };
                // Text says escape away, asset distance3. Keep the ordinary
                // route cursor and move at the unit's real walking speed.
                self.change_motion_mode(owner, *mode, false);
                let start = self.world.pos[owner as usize];
                let from = self.world.pos[input as usize];
                let dx = (start.0 - from.0).to_f64();
                let dy = (start.1 - from.1).to_f64();
                let len = (dx * dx + dy * dy).sqrt();
                let dir = if len > 0.000001 {
                    (dx / len, dy / len)
                } else {
                    (self.world.facing[owner as usize] as f64, 0.)
                };
                self.enemy_casting_held.retreats.insert(
                    owner,
                    (
                        start.0 + distance.mul(Fp::from_data(dir.0)),
                        start.1 + distance.mul(Fp::from_data(dir.1)),
                    ),
                );
                Ok(true)
            }
            Plan::AttackScale {
                target,
                name,
                value,
                fallback,
                overwrite,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let value = self.adjacent_value(cx, *value).unwrap_or(*fallback);
                let key = (owner, name.clone(), "atk_scale".into());
                let prior = self
                    .casting_ability_value(owner, name, "atk_scale")
                    .unwrap_or(Fp::ONE);
                self.enemy_casting_bridge.ability.insert(
                    key,
                    (if *overwrite { value } else { prior + value }).to_f64(),
                );
                Ok(true)
            }
            Plan::AbilityValue {
                target,
                name,
                key,
                value,
            } => {
                let Some(owner) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let value = self.adjacent_value(cx, *value)?;
                let name = if name.is_empty() {
                    self.enemy_casting_held
                        .casts
                        .iter()
                        .filter(|((u, _), _)| *u == owner)
                        .max_by_key(|(_, c)| c.id)
                        .map(|(_, c)| c.plan.prefab_key.clone())
                        .or_else(|| self.enemy_casting_held.last_ability.get(&owner).cloned())
                        .ok_or("ModifyAbilityBlackboard source ability missing")?
                } else {
                    name.clone()
                };
                self.enemy_casting_bridge
                    .ability
                    .insert((owner, name, key.to_ascii_lowercase()), value.to_f64());
                Ok(true)
            }
        }
    }
    pub(crate) fn run_casting_adjacent_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.casting_adjacent_execute(cx, p) {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB casting adjacent] {e}"),
                );
                false
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        enemy_casting_adjacent::compile,
        event::{NullSink, Side},
        nodes::{Op, Role},
        world::EnemyComp,
    };
    fn attrs(atk: i64) -> AttrSet {
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(10000);
        a[Attr::Atk.idx()] = Fp::from_int(atk);
        a[Attr::MoveSpeed.idx()] = Fp::ONE;
        a[Attr::BaseAttackTime.idx()] = Fp::ONE;
        a[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        AttrSet::new(a)
    }
    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        // A controlled movement fixture: the imported stage has a 0.5
        // movement rune and a high-ground wall at the raw target position.
        // The prose assertions below specify speed1 on an open corridor.
        b.level.options.move_multiplier=Fp::ONE;
        for (row,col) in [(1,1),(1,2),(1,3),(2,1),(2,2),(2,3),(2,4)]{
            let index=(row*b.level.width+col)as usize;
            b.level.tiles[index].key="tile_road".into();
            b.level.tiles[index].kind=crate::data::TileKind::Plain;
            b.level.tiles[index].height_type=0;
            b.level.tiles[index].passable_mask=3;
            b.level.tiles[index].buildable=1;
            b.pass_ground[index]=true;
        }
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), attrs(100));
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(2), Fp::ONE), attrs(0));
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 2,
            range_radius: Fp::from_int(10),
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.buffs.ensure_owner(target);
        (b, owner, target)
    }
    fn original_node(template: &str, event: &str, class: &str) -> serde_json::Value {
        crate::prefab::template_info(template)
            .unwrap()
            .body
            .as_ref()
            .unwrap()["eventToActions"][event]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["$type"].as_str().unwrap().contains(&format!("+{class},")))
            .unwrap()
            .clone()
    }
    #[test]
    // TEXT enemy_6025_tinker Missile "会发射全图打击的巫术流弹": the actual named selector marks only its real target, and the ordinary projectile applies damage at reach.
    fn authored_selector_projectile_uses_real_mark_and_ordinary_reach() {
        let (mut b, owner, target) = field();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_6025_tinker").unwrap(),
            "enemy_6025_tinker",
        )
        .unwrap();
        let a = p
            .comps
            .iter()
            .find(|c| {
                c.path == "enemy_6025_tinker/CommonAbilities/MissileSelector"
                    && c.class == "EmptyAbility"
            })
            .unwrap();
        let selector = crate::selector_runtime::compile_selector(&p, a, &|_| None).unwrap();
        b.level.enemies[0].comp = Default::default();
        b.level.enemies[0]
            .comp
            .abilities
            .push(crate::component::CAbility { skill_inactive: false,
                toggle_group: None,
                alias: "MissileSelector".into(),
                selector: Some(std::sync::Arc::new(selector)),
                path: a.path.clone(),
                class: a.class.clone(),
                kind: crate::component::CKind::Dormant,
                talent: false,
                mode: None,
            });
        b.register_comp_specs();
        b.comp_on_spawn(owner);
        let mark = b.buffs.register(crate::buff::BuffSpec::simple(
            "enemy_tinker_mark",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        b.add_buff(mark, target, Some(owner));
        let node = original_node(
            "enemy_tinker_s_emit_projectile",
            "ON_BUFF_TRIGGER",
            "EmitProjectileUseAbilitySelector",
        );
        let plan = compile(
            "EmitProjectileUseAbilitySelector",
            &node,
            &|k| (k == "atk_scale").then_some(1.),
            &|k| (k == "projectile").then(|| "projectile_enemy_tinker".into()),
        )
        .unwrap();
        assert!(b.run_list(
            &Ctx {
                source: Some(owner),
                target: Some(owner),
                ..Default::default()
            },
            &[Op::CastingAdjacent(Box::new(plan))]
        ));
        assert_eq!(b.projectiles.len(), 1);
        assert_eq!(b.projectiles[0].trace, target);
        let hp = b.world.hp[target as usize];
        b.dt = Fp::from_int(10);
        b.projectiles_tick();
        assert!(b.projectiles.is_empty());
        assert_eq!(hp - b.world.hp[target as usize], Fp::from_int(100));
    }
    #[test]
    // TEXT enemy_10067_ftsjc Combat.ep_damage_ratio_normal "首次攻击对目标和周围造成大量法术伤害和灼燃损伤": after its first output, 0.25 becomes normal0.2 for the same live owner, not all templates.
    fn elemental_ratio_changes_per_live_ability_and_uses_normal_attack_packets() {
        let (mut b, owner, target) = field();
        b.level.enemies[0].talents = vec![crate::systems::talent::TalentImpl::ElementOnAttack {
            ratio: Fp::from_data(0.25),
            element: 3,
        }];
        b.talent_on_attack_hit(owner, target);
        assert_eq!(b.world.element[target as usize].bar[3], Fp::from_int(25));
        let p=compile("UpdateAttackElementDamageScale",&serde_json::json!({"_targetType":"TARGET","_epDamageRatioKey":"ep_damage_ratio_normal","_abilityName":"Combat"}),&|k|(k=="ep_damage_ratio_normal").then_some(0.2),&|_|None).unwrap();
        assert!(b.run_list(
            &Ctx {
                target: Some(owner),
                ..Default::default()
            },
            &[Op::CastingAdjacent(Box::new(p))]
        ));
        b.talent_on_attack_hit(owner, target);
        assert!(
            (b.world.element[target as usize].bar[3] - Fp::from_int(45)).abs()
                < Fp::from_data(0.0001)
        );
        assert_eq!(b.casting_element_ratio(target, "Combat", Fp::ONE), Fp::ONE);
    }
    #[test]
    // TEXT enemy_10151_nspace reborn "首次被击倒时坠落为一块防御力极高的残骸": root passability, route motion and one-time kill accounting preserve the living remnant and its HP.
    fn wreck_motion_and_kill_accounting_keep_actual_entity_and_no_life_loss() {
        let (mut b, owner, _) = field();
        let cx = Ctx {
            target: Some(owner),
            ..Default::default()
        };
        let hp = b.world.hp[owner as usize];
        let cell = World::cell_of(b.world.pos[owner as usize]);
        let idx = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[idx].passable_mask = 3;
        for p in [
            Plan::Passable {
                target: Role::Target,
                mode: 0,
            },
            Plan::RouteMotion {
                target: Role::Target,
                mode: 0,
                value:None,
            },
            Plan::MarkKilled {
                target: Role::Target,
            },
            Plan::HeightChanged {
                target: Role::Target,
            },
        ] {
            assert!(b.run_list(&cx, &[Op::CastingAdjacent(Box::new(p))]));
        }
        assert!(b.world.alive[owner as usize]);
        assert_eq!(b.world.hp[owner as usize], hp);
        assert_eq!(b.world.motion[owner as usize].path_mode, 0);
        assert!(b.world.enemy[owner as usize].unwrap().unharmful);
        assert_eq!(b.killed, 1);
        assert!(b.run_list(
            &cx,
            &[Op::CastingAdjacent(Box::new(Plan::MarkKilled {
                target: Role::Target
            }))]
        ));
        assert_eq!(b.killed, 1);
        let life = b.life;
        b.enemy_escape(owner);
        assert_eq!(b.life, life);
        assert_eq!(b.killed, 1);
    }
    #[test]
    // TEXT enemy_4051_mublow WindOwner.dist "推动漂流艇并往远处逃跑": the authored three-tile retreat moves at real speed and leaves its route cursor intact.
    fn three_tile_retreat_moves_over_real_tiles_then_releases_the_trace() {
        let (mut b, owner, target) = field();
        b.world.pos[owner as usize] = (Fp::from_int(4), Fp::from_int(2));
        b.world.pos[target as usize] = (Fp::from_int(5), Fp::from_int(2));
        b.enemy_casting_held.last_input.insert(owner, target);
        b.dt = Fp::ONE;
        let cx = Ctx {
            target: Some(owner),
            ..Default::default()
        };
        assert!(b.run_list(
            &cx,
            &[Op::CastingAdjacent(Box::new(Plan::Retreat {
                target: Role::Target,
                distance: Fp::from_int(3),
                mode: 0
            }))]
        ));
        for _ in 0..3 {
            assert!(b.casting_retreat_step(owner));
        }
        assert_eq!(b.world.pos[owner as usize], (Fp::ONE, Fp::from_int(2)));
        assert!(!b.casting_retreat_step(owner));
    }
    #[test]
    // TEXT enemy_4051_mublow WindOwner.force "推动漂流艇": the original selector retains its target filter while the directional range uses length15/width3 and the ordinary force12 impulse.
    fn directed_wind_uses_authored_rectangle_and_shared_force() {
        let (mut b, owner, target) = field();
        let mut t = b.level.enemies[0].clone();
        t.prefab = "enemy_4051_mublow".into();
        t.talent_bb = vec![
            ("Wind.atk_scale".into(), 1., None),
            ("Wind.interval".into(), 1.6, None),
        ];
        t.skills_raw = vec![
            serde_json::json!({"prefabKey":"WindOwner","cooldown":20.,"initCooldown":6.,"spCost":0,"blackboard":[{"key":"dist","value":3.},{"key":"duration","value":5.},{"key":"length","value":15.},{"key":"width","value":3.},{"key":"force","value":12.},{"key":"interval","value":1.6}]}),
        ];
        let plan = crate::enemy_casting_buff::compile_component(
            &t,
            "enemy_4051_mublow/Modes/Fly/Body/Skills/WindOwner",
        )
        .unwrap();
        let outside = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(2), Fp::from_int(3)), attrs(0));
        b.buffs.ensure_owner(outside);
        b.enemy_casting_held.last_input.insert(owner, target);
        b.enemy_casting_held.casts.insert(
            (owner, 0),
            crate::enemy_casting_buff::Cast {
                id: 1,
                plan: std::sync::Arc::new(plan),
                target: Some(target),
                action_state: None,
                spell_at: Fp::ZERO,
                end_at: Fp::from_int(5),
                spelled: true,
                remaining: 1,
                children: vec![],
            },
        );
        let node = original_node(
            "enemy_mublow_skill",
            "ON_BUFF_TRIGGER",
            "CoopApplyForceByTarget",
        );
        let op = compile(
            "CoopApplyForceByTarget",
            &node,
            &|k| match k {
                "force" => Some(12.),
                "length" => Some(15.),
                "width" => Some(3.),
                _ => None,
            },
            &|_| None,
        )
        .unwrap();
        let start = b.world.pos[target as usize];
        let other = b.world.pos[outside as usize];
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "wind_test_source",
            crate::buff::SourceKind::Skill,
            None,
            vec![],
        ));
        let buff = b.add_buff(spec, owner, Some(owner)).unwrap();
        assert!(b.run_list(
            &Ctx {
                buff: Some(buff),
                source: Some(owner),
                target: Some(owner),
                ..Default::default()
            },
            &[Op::CastingAdjacent(Box::new(op))]
        ));
        b.dt = Fp::from_data(0.01);
        b.tick_crowd_displacement();
        assert!(b.world.pos[target as usize].0 > start.0);
        assert_eq!(b.world.pos[target as usize].1, start.1);
        assert_eq!(b.world.pos[outside as usize], other);
    }

    #[test]
    // TEXT enemy_2137_shsdgo Jump "跃至目标所在地": the mark writes the caster's previous tile to the named Jump board and relocates the actual caster to its marked target.
    fn jump_mark_writes_other_ability_board_before_relocation() {
        let (mut b,owner,target)=field();
        let buff=crate::prefab::PrefabBuff{key:"jump_text".into(),template:"enemy_shsdgo_pos".into(),life_type:2,override_on_event_priority:Some(false),..Default::default()};
        let bound=crate::component::bind_buff(&buff,&|_|None,false,true).unwrap().unwrap();
        let spec=b.buffs.register(super::super::components::spec_of(&bound,crate::buff::SourceKind::EnemyTalent,&mut b.programs));
        let old=World::cell_of(b.world.pos[owner as usize]);let to=b.world.pos[target as usize];
        b.add_buff(spec,target,Some(owner));
        assert_eq!(b.casting_ability_value(owner,"Jump","row"),Some(Fp::from_int(old.row as i64)));
        assert_eq!(b.casting_ability_value(owner,"Jump","col"),Some(Fp::from_int(old.col as i64)));
        assert_eq!(b.world.pos[owner as usize],to);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

    #[test]
    // TEXT enemy_2146_cadesd Blink "对周围目标造成法术伤害并降低攻击速度": original radius1 burst deals 1.5ATK and carries -40 attack speed for5s before the caster blinks away.
    fn blink_contact_burst_hits_old_position_and_carries_finite_debuff() {
        let (mut b,owner,target)=field();b.live_ops.push(target);
        let outside=b.world.spawn(Side::Ally,1,(Fp::from_int(5),Fp::ONE),attrs(0));b.buffs.ensure_owner(outside);b.live_ops.push(outside);
        let raw=original_node("enemy_cadejo_blink","ON_BUFF_START","EmitProjectile");
        let graph=crate::nodes::compile("blink_text",&serde_json::json!({"eventToActions":{"ON_BUFF_START":[raw]}}),
            &|k|match k{"atk_scale"=>Some(1.5),"attack_speed"=>Some(-40.),"duration"=>Some(5.),_=>None},&|_|None).unwrap();
        let mut parent=crate::buff::BuffSpec::simple("blink_text",crate::buff::SourceKind::EnemyTalent,None,vec![]);parent.graph=Some(std::sync::Arc::new(graph));
        let spec=b.buffs.register(parent);let before=b.world.hp[target as usize];b.add_buff(spec,owner,Some(owner));
        assert!(((before-b.world.hp[target as usize]).to_f64()-150.).abs()<0.0001);
        assert_eq!(b.world.attrs[target as usize].get(Attr::AttackSpeed),Fp::from_int(60));
        assert_eq!(b.world.attrs[outside as usize].get(Attr::AttackSpeed),Fp::from_int(100));
        b.world.pos[owner as usize]=(Fp::from_int(6),Fp::ONE);
        b.play_time+=Fp::from_int(5);b.dt=Fp::from_int(5);b.tick_buffs(target);
        assert_eq!(b.world.attrs[target as usize].get(Attr::AttackSpeed),Fp::from_int(100));
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

    #[test]
    // TEXT skzgly_m0 effect "被晕眩或冻结后失效": real status changes finish the held effect immediately; unrelated statuses keep it active.
    fn control_status_change_runs_the_real_buff_dirty_event() {
        for flag in [crate::buff::ABN_STUNNED,crate::buff::ABN_FROZEN] {
            let (mut b,owner,_)=field();b.buffs.ensure_owner(owner);
            let buff=crate::prefab::PrefabBuff{key:"skzgly_m0[effect]".into(),template:"skzgly_m0[effect]".into(),life_type:2,override_on_event_priority:Some(false),..Default::default()};
            let bound=crate::component::bind_buff(&buff,&|_|None,true,true).unwrap().unwrap();
            let spec=b.buffs.register(super::super::components::spec_of(&bound,crate::buff::SourceKind::EnemyTalent,&mut b.programs));
            let id=b.add_buff(spec,owner,Some(owner)).unwrap();
            let mut status=crate::buff::BuffSpec::simple("text_silence",crate::buff::SourceKind::Abnormal,None,vec![]);status.abnormal=crate::buff::ABN_SILENCED;status.native_abnormal_flags=Ok(1<<12);
            let sid=b.buffs.register(status);b.add_buff(sid,owner,Some(owner));assert!(!b.buffs.insts[id as usize].finished);
            let mut status=crate::buff::BuffSpec::simple("text_control",crate::buff::SourceKind::Abnormal,None,vec![]);status.abnormal=flag;status.native_abnormal_flags=Ok(if flag==crate::buff::ABN_STUNNED{1}else{1<<16});
            let sid=b.buffs.register(status);b.add_buff(sid,owner,Some(owner));assert!(b.buffs.insts[id as usize].finished);
        }
    }

    #[test]
    // TEXT enemy_1275_dwlock DeathEye "技能期间免疫沉默": the original anti Buff clears existing silence, rejects incoming silence, and stops doing so when that exact cast-owned Buff ends.
    fn casting_anti_rejects_and_removes_only_matching_statuses_until_end() {
        let (mut b,owner,_)=field();
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy("enemy_1275_dwlock").unwrap(),"enemy_1275_dwlock").unwrap();
        let raw=p.comps.iter().flat_map(|c|c.buffs.values().flatten()).find(|b|b.key=="dwlock_skill_anti_flag[silence]").unwrap();
        let anti=crate::enemy_casting_buff::bind_literal(raw,&|_|None,true,true).unwrap().unwrap();
        let spec=b.buffs.register(super::super::components::spec_of(&anti,crate::buff::SourceKind::EnemyTalent,&mut b.programs));
        let mut status=crate::buff::BuffSpec::simple("anti_text_silence",crate::buff::SourceKind::Abnormal,None,vec![]);
        status.abnormal=crate::buff::ABN_SILENCED;status.native_abnormal_flags=Ok(1<<12);
        let silence=b.buffs.register(status);let old=b.add_buff(silence,owner,Some(owner)).unwrap();
        let held=b.add_buff(spec,owner,Some(owner)).unwrap();
        assert!(b.buffs.insts[old as usize].finished);
        assert_eq!(b.world.abnormal[owner as usize]&crate::buff::ABN_SILENCED,0);
        assert!(b.add_buff(silence,owner,Some(owner)).is_none());
        b.remove_buff(held,"text_cast_end");b.flush_finished_buffs_native(owner);
        assert_eq!(b.world.abnormal[owner as usize]&crate::buff::ABN_SILENCED,0,"rejected status must not resurface at cast end");
        assert!(b.add_buff(silence,owner,Some(owner)).is_some());
        assert_ne!(b.world.abnormal[owner as usize]&crate::buff::ABN_SILENCED,0);
    }
}
