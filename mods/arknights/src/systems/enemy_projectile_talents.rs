//! [STUB BslimeTalent_1] Ordinary buff event -> projectile -> damage/Buff.
use super::{
    nodes::Ctx,
    projectile::{Payload, Projectile},
};
use crate::{
    battle::Battle,
    buff::{BuffUid, SpecId},
    enemy_projectile_talents::{Action, Emission},
    event::Sink,
    fp::Fp,
    nodes::{Op, ProjSpec},
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug)]
pub struct State {
    pub plan: Arc<Emission>,
    pub cached_atk: Fp,
    pub buffs: Vec<SpecId>,
    pub buff: Option<BuffUid>,
    pub left: Fp,
    pub reached: bool,
    pub hit: Vec<(Uid, Fp)>,
    pub held: BTreeMap<Uid, Vec<BuffUid>>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        component::CKind,
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::Snapshot,
        world::EnemyComp,
    };

    #[test]
    fn r1_talent_main_target_uses_real_killer_context_and_rejects_missing_snapshot() {
        let (mut b, owner) = crate::c21_tests::battle_with_enemy().unwrap();
        let pos=b.world.pos[owner as usize];let attrs=b.world.attrs[owner as usize];
        let target=b.world.spawn(Side::Ally,0,pos,attrs);
        let roles=crate::enemy_projectile_talents::NodeRoles {
            source: crate::nodes::Role::Source, target: Some(crate::nodes::Role::MainTarget),
            use_source_as_projectile_source:false,
        };
        let mut cx=Ctx {source:Some(owner),main_target:Some(target),kill_target_hosted:true,..Default::default()};
        assert_eq!(b.talent_node_roles(&cx,roles).unwrap(),(owner,target));
        cx.main_target=None;
        assert!(b.talent_node_roles(&cx,roles).unwrap_err().contains("MainTarget"));
    }

    #[test]
    // Device: 06-08 trace 20261118-232745, projectile_snslime born at 328 hits
    // char_112_siege at 359 (all 12 bursts in the battle: born + 31 frames).
    fn snslime_death_burst_hits_when_its_lifetime_ends() {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-2", "rogue_2");
        let mut b = Battle::new(&data, &s, JsonlSink::new(vec![]), false).unwrap();
        b.sched.done = true;
        let ti = b.level.enemies.iter().position(|t| t.key == "enemy_1067_snslime").expect("snslime in rogue_2 2-2");
        let t = &b.level.enemies[ti];
        assert!(t.comp.abilities.iter().any(|a| matches!(a.kind, CKind::DeathBurst { .. })), "{:?}", t.comp.refused);
        let pos = crate::route::centre(crate::data::Cell { row: 1, col: 1 });
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(3000);
        raw[Attr::Atk.idx()] = Fp::from_int(300);
        let u = b.world.spawn(Side::Enemy, 1, pos, AttrSet::new(raw));
        b.buffs.ensure_owner(u);
        b.world.enemy[u as usize] = Some(EnemyComp {
            template: ti as _,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.sched.unmanaged.push(u);
        b.comp_on_spawn(u);
        let mut ally = [Fp::ZERO; N_ATTR];
        ally[Attr::MaxHp.idx()] = Fp::from_int(3000);
        let a = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(ally));
        b.buffs.ensure_owner(a);
        b.kill(u, None);
        assert_eq!(b.projectiles.len(), 1);
        let hp = b.world.hp[a as usize];
        for _ in 0..30 {
            b.projectiles_tick();
            assert_eq!(b.projectiles.len(), 1);
            assert_eq!(b.world.hp[a as usize], hp);
        }
        b.projectiles_tick();
        assert!(b.projectiles.is_empty());
        assert!(b.world.hp[a as usize] < hp);
        // Device 06-08 frame 359: the dead slime's burst hits with m_source
        // null and starts the buff_table row e2c_cold (lifeTime = boom.freeze
        // 10) with source null.
        let cold: Vec<_> = b.buffs.insts.iter().filter(|i| i.owner == a && b.buffs.spec_of(i.uid).key == "e2c_cold").collect();
        assert_eq!(cold.len(), 1, "e2c_cold on the hit unit");
        assert_eq!(cold[0].source, None);
        assert!(b.world.abnormal[a as usize] & crate::buff::ABN_COLD != 0);
    }

    #[test]
    // TEXT enemy_1344_ddlamb Boom._ignoredProjectileEvents "被击败后在所处地块留下洋红蒸汽"
    fn ordinary_spawn_death_tile_event_retains_root_and_respects_each_event_mask() {
        let data = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        for ignore_tile in [false, true] {
            let mut s = Snapshot::from_json(include_str!(
                "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
            ))
            .unwrap();
            s.squad.clear();
            s.deploy_script.clear();
            s.skill_script.clear();
            let mut b = Battle::new(&data, &s, JsonlSink::new(vec![]), false).unwrap();
            b.sched.done = true;
            let t = &mut b.level.enemies[0];
            t.prefab = "enemy_1344_ddlamb".into();
            t.key = t.prefab.clone();
            t.talent_bb.clear();
            t.comp = crate::component::compile(t, &|_| false);
            t.comp
                .abilities
                .retain(|a| matches!(a.kind, CKind::DeathBurst { .. }));
            assert_eq!(t.comp.abilities.len(), 1, "{:?}", t.comp.refused);
            b.register_comp_specs();
            let mut raw = [Fp::ZERO; N_ATTR];
            raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
            let u = b.world.spawn(
                Side::Enemy,
                1,
                crate::route::centre(crate::data::Cell { row: 1, col: 1 }),
                AttrSet::new(raw),
            );
            b.buffs.ensure_owner(u);
            b.world.enemy[u as usize] = Some(EnemyComp {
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
            b.sched.unmanaged.push(u);
            b.comp_on_spawn(u);
            b.deal_buff_damage(u, u, Fp::from_int(2000), crate::data::DamageType::True);
            assert_eq!(b.projectiles.len(), 1);
            let Payload::EnemyTalent(state) = &mut b.projectiles[0].payload else {
                panic!()
            };
            assert!(state.plan.ignore_hit && state.plan.ignore_reach);
            let plan = Arc::make_mut(&mut state.plan);
            plan.ignore_tile = ignore_tile;
            // Deliberate payload probes verify that the ignored hit/reach events
            // cannot change numeric state, while the ordinary tile event can.
            plan.reached = vec![Op::ModifyLifePoint {
                src: crate::nodes::Role::Source,
                delta: -3,
            }];
            plan.actions.push(Action::Damage {
                dtype: crate::data::DamageType::True,
                scale: Fp::ONE,
                cached: true,
            });
            let life = b.life;
            b.world.pos[u as usize] = crate::route::centre(crate::data::Cell { row: 1, col: 5 });
            b.act27_test_init();
            // `_lifeTime` 0.3, `_alwaysReachInTheEnd`: 9 * dt < 0.3 <= 10 * dt.
            for _ in 0..9 {
                b.projectiles_tick();
                assert_eq!(b.projectiles.len(), 1);
                assert!(b.act27_test_cells().get(&(1, 1)).is_none());
            }
            b.projectiles_tick();
            assert_eq!(b.life, life);
            assert_eq!(
                b.act27_test_cells().get(&(1, 1)).copied(),
                if ignore_tile { None } else { Some(2) }
            );
            assert!(b.projectiles.is_empty());
        }
    }
}

impl<S: Sink> Battle<S> {
    fn talent_node_roles(&mut self, cx: &Ctx, roles: crate::enemy_projectile_talents::NodeRoles) -> Result<(Uid, Uid), String> {
        let source = self.node_role(cx, roles.source)
            .ok_or_else(|| format!("talent projectile source {:?}: snapshot producer missing", roles.source))?;
        let target = match roles.target {
            Some(role) => self.node_role(cx, role)
                .ok_or_else(|| format!("talent projectile target {role:?}: snapshot producer missing"))?,
            None => source, // Intrinsic target of EmitProjectileOnSourceRootTile.
        };
        Ok((source, target))
    }

    pub(crate) fn enemy_projectile_talent_emit(&mut self, cx: &Ctx, plan: Arc<Emission>) -> bool {
        let Some(roles) = plan.node_roles else {
            self.refuse(crate::backend::Mech::Component, "talent EmitProjectile node roles source missing".into());
            return false;
        };
        let (at, target) = match self.talent_node_roles(cx, roles) {
            Ok(pair) => pair,
            Err(why) => {self.refuse(crate::backend::Mech::Component, why);return false;}
        };
        // This Host executes stationary contact fields. A resolved distinct
        // target must retain its movement Host, never be changed to the owner.
        if target != at {
            self.refuse(crate::backend::Mech::Component, format!("talent projectile {}: movement Host from resolved source {at} to target {target} not restored", plan.key));
            return false;
        }
        // EmitProjectile1174d10 obtains GetProjectileActions from Buff.ability,
        // independently of the node's source/start/target snapshot roles.
        let Some(buff) = cx.buff.and_then(|b|self.buffs.insts.get(b as usize)) else {
            self.refuse(crate::backend::Mech::Component, "talent projectile Buff.ability producer missing".into());
            return false;
        };
        let (ability_owner, owner_buff_spec) = (buff.owner, buff.spec);
        let Some(t) = self.comp_tpl(ability_owner) else {
            self.refuse(crate::backend::Mech::Component, "talent projectile ability owner component producer missing".into());
            return false;
        };
        let Some(i) = (0..self.comp_n(t)).find(|&i| self.comp_ability(t, i).path == plan.path)
        else {
            self.refuse(crate::backend::Mech::Component, format!("talent projectile ability {} owner binding missing",plan.path));
            return false;
        };
        if !self.comp_specs[t][i].unmanaged.contains(&owner_buff_spec) {
            self.refuse(crate::backend::Mech::Component, format!("talent projectile Buff.ability {} spec binding missing",plan.path));
            return false;
        };
        let projectile_source=roles.projectile_source(ability_owner,at);
        let state = State {
            // Bslime.GetProjectileActionsfdcee0 -> Ability.PreprocessActionsForProjectile603c00
            // passes Ability.owner to AdvancedApplyDamage.Preprocess10f5d50.
            // This cache stays distinct from Init915f60's explicit packet source.
            cached_atk: self.world.stats[ability_owner as usize].atk,
            buffs: self.comp_specs[t][i].main.clone(),
            buff: cx.buff,
            left: plan.lifetime,
            reached: false,
            hit: vec![],
            held: BTreeMap::new(),
            plan: plan.clone(),
        };
        let spec = Arc::new(ProjSpec {
            key: plan.key.clone(),
            speed: Fp::from_int(1000),
            area: None,
            actions: vec![],
            reached_actions: vec![],
            hits: None,
        });
        self.spawn_projectile(
            spec,
            Some(projectile_source),
            target,
            self.world.pos[at as usize],
            Payload::EnemyTalent(state),
        );
        true
    }

    fn enemy_projectile_actions(
        &mut self,
        p: &Projectile,
        state: &State,
        target: Uid,
        tile: Option<crate::data::Cell>,
    ) -> bool {
        let Some(source) = p.source else {
            return false;
        };
        let cx = Ctx {
            buff: state.buff,
            source: Some(source),
            target: Some(target),
            main_target: Some(p.trace),
            projectile: Some((Some(source), Some(p.trace))),
            tile,
            ..Default::default()
        };
        let mut result = true;
        for action in &state.plan.actions {
            let condition = match action {
                Action::Node(op) => op.exec_condition(),
                _ => 1,
            };
            if !(condition == 0 || condition == 1 && result || condition == 2 && !result) {
                return false;
            }
            result = match action {
                Action::Node(Op::IfNot | Op::AlwaysNext) => true,
                Action::Node(op) => self.run_list(&cx, std::slice::from_ref(op)),
                Action::Damage {
                    dtype,
                    scale,
                    cached,
                } => {
                    let atk = if *cached {
                        state.cached_atk
                    } else {
                        self.world.stats[source as usize].atk
                    };
                    if self.world.alive[source as usize] {
                        self.deal_damage_typed(
                            source,
                            target,
                            atk.mul(*scale),
                            *dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                            Some(crate::damage_context::SourceAttackType::SPLASH),
                        )
                    } else {
                        // Projectile.get_source resolves its source
                        // reference, null once the source is gone: device 06-08
                        // (20261118-232745) every projectile_snslime hit after
                        // its slime died has m_source null (modifier and
                        // e2c_cold buff_start), and no hit in 14 device traces
                        // names a dead source.
                        self.node_damage(super::damage::NodePacket {
                            src: None,
                            at: target,
                            dst: target,
                            atk: atk.mul(*scale),
                            dtype: *dtype,
                            attack_type: Some(crate::damage_context::SourceAttackType::SPLASH),
                            calc: false,
                            skip: false,
                            unhurtable: true,
                            ignore_for_sp: false,
                        })
                    }
                }
                Action::Element {
                    element,
                    ratio,
                    cached,
                } => {
                    let atk = if *cached {
                        state.cached_atk
                    } else {
                        self.world.stats[source as usize].atk
                    };
                    self.element_add(source, target, *element, atk.mul(*ratio), *ratio);
                    true
                }
                Action::Cold { life, freeze } => {
                    let duration =
                        if self.world.abnormal[target as usize] & crate::buff::ABN_COLD != 0 {
                            *freeze
                        } else {
                            *life
                        };
                    self.literal_cc_status(source, target, "cold", duration)
                        .is_some()
                }
                Action::TileSide(enemy) => match tile {
                    Some(cell) => match self.enemy_casting_extra_set_tile_side(cell, *enemy) {
                        Ok(result) => result,
                        Err(why) => {
                            self.refuse(crate::backend::Mech::Component, why);
                            false
                        }
                    },
                    None => false,
                },
            };
        }
        result
    }

    /// Returns true while the contact field remains alive. A `reach_at_end`
    /// burst waits out its lifetime and contacts on the update that ends it;
    /// other stationary bursts contact on their first update; a residual field
    /// checks entering/leaving targets for its table lifetime and owns the
    /// BuffUIDs it created.
    pub(crate) fn enemy_projectile_talent_step(&mut self, mut p: Projectile) -> Option<Projectile> {
        let Payload::EnemyTalent(mut state) = std::mem::replace(&mut p.payload, Payload::Actions)
        else {
            return None;
        };
        let source = p.source?;
        if state.plan.reach_at_end {
            // Projectile.OnTick: currentTime += dt, reach (StopMe)
            // once currentTime >= m_lifeTime; nothing hits before that.
            state.left -= self.dt;
            if state.left > Fp::ZERO {
                p.payload = Payload::EnemyTalent(state);
                return Some(p);
            }
        }
        if !state.reached {
            state.reached = true;
            if !state.plan.ignore_reach {
                let cx = Ctx {
                    buff: state.buff,
                    source: Some(source),
                    target: Some(p.trace),
                    main_target: Some(p.trace),
                    projectile: Some((Some(source), Some(p.trace))),
                    ..Default::default()
                };
                self.run_list(&cx, &state.plan.reached);
                if state.plan.filter.is_none() && !state.plan.tile {
                    self.enemy_projectile_actions(&p, &state, p.trace, None);
                }
            }
            if state.plan.tile && !state.plan.ignore_tile {
                let cell = crate::world::World::cell_of(p.pos);
                self.enemy_projectile_actions(&p, &state, source, Some(cell));
            }
        }
        let targets: Vec<_> = if let Some(filter) = state.plan.filter {
            self.world
                .registered_units
                .iter()
                .copied()
                .filter(|&u| {
                    self.world.alive[u as usize]
                        && u != source
                        && self.passes(source, u, filter)
                        && self.passes_masks(u, (state.plan.profession, 0))
                        && state.plan.radius.is_none_or(|r| {
                            crate::route::distance(p.pos, self.world.pos[u as usize]) <= r
                        })
                })
                .collect()
        } else {
            vec![]
        };
        if state.plan.detach_leave {
            let departed: Vec<_> = state
                .held
                .keys()
                .copied()
                .filter(|u| !targets.contains(u))
                .collect();
            for u in departed {
                if let Some(ids) = state.held.remove(&u) {
                    for id in ids {
                        self.remove_buff(id, "projectile_target_left");
                    }
                }
                state.hit.retain(|(x, _)| *x != u);
            }
        }
        if !state.plan.ignore_hit {
            for target in targets {
                if state.hit.iter().any(|&(u, next)| {
                    u == target && (!state.plan.persistent || self.play_time < next)
                }) {
                    continue;
                }
                self.enemy_projectile_actions(&p, &state, target, None);
                if self.world.alive[target as usize] && !state.held.contains_key(&target) {
                    // A dead source's projectile adds its buffs sourceless (above).
                    let buff_source = self.world.alive[source as usize].then_some(source);
                    let ids = state
                        .buffs
                        .iter()
                        .filter_map(|&spec| self.add_buff(spec, target, buff_source))
                        .collect();
                    state.held.insert(target, ids);
                }
                state.hit.retain(|(u, _)| *u != target);
                state
                    .hit
                    .push((target, self.play_time + state.plan.interval));
            }
        }
        state.left -= self.dt;
        if state.plan.persistent && state.left > Fp::ZERO {
            p.payload = Payload::EnemyTalent(state);
            Some(p)
        } else {
            if state.plan.detach_stop {
                for ids in state.held.into_values() {
                    for id in ids {
                        self.remove_buff(id, "projectile_stopped");
                    }
                }
            }
            self.enemy_projectile_reach_event(&p, state.hit.len() as u32);
            None
        }
    }
}
