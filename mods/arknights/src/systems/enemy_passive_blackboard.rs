//! [STUB PassiveBuffAbility] Consume the current instance's blackboard at events.
use crate::{
    battle::Battle,
    enemy_passive_blackboard::{fp, live_value, Plan},
    event::Sink,
    nodes::{BbRef, Op},
    systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    /// [STUB BuffData.blackboard] Data-only donors use the same live named
    /// storage as AssignBuffBlackboard; initialize it before start callbacks.
    pub(crate) fn initialize_buff_data_pairs(&mut self, buff: u32, spec: crate::buff::SpecId) {
        let Some(initial) = self.spec_peek.get(&spec) else {
            return;
        };
        let graph = self.buffs.specs[spec as usize].graph.as_ref();
        let pairs = initial
            .iter()
            .filter_map(|(key, value)| {
                let live = graph
                    .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)))
                    .and_then(|slot| {
                        self.rt_bb
                            .get(&buff)
                            .and_then(|v| v.get(slot).copied().flatten())
                    });
                live.or(*value)
                    .map(|value| (key.to_ascii_lowercase(), value))
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        if !pairs.is_empty() {
            self.rt_numbers.insert(buff, pairs);
        }
    }
    pub(crate) fn run_passive_blackboard(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        let Some(buff) = cx.buff else { return false };
        if let Plan::RequiredInput(message) = plan {
            self.refuse(crate::backend::Mech::Component, message.clone());
            return false;
        }
        if let Plan::Range {
            source,
            target,
            radius,
            serialized,
        } = plan
        {
            let Some(radius) = live_value(self.bb_get(buff, *radius), *radius, *serialized) else {
                return false;
            };
            let (Some(source), Some(target)) =
                (self.node_role(cx, *source), self.node_role(cx, *target))
            else {
                return false;
            };
            let (a, b) = (
                self.world.pos[source as usize],
                self.world.pos[target as usize],
            );
            let (dx, dy) = (a.0 - b.0, a.1 - b.1);
            return dx.mul(dx) + dy.mul(dy) <= fp(radius).mul(fp(radius));
        }
        if let Plan::Timing {
            trigger,
            interval,
            first,
            count,
        } = plan
        {
            let data = crate::prefab::PrefabBuff {
                trigger: *trigger,
                ..Default::default()
            };
            let bb = |key: &str| {
                match key {
                    "interval" => self.bb_get(buff, *interval),
                    "first_trigger_interval" => self.bb_get(buff, *first),
                    "trig_cnt" => self.bb_get(buff, *count),
                    _ => None,
                }
                .map(|v| v as f64)
            };
            let timing = crate::component::trigger_timing(&data, &bb);
            let count = crate::buff_key_trigger::bound_count(data.trigger, &bb);
            let (Ok(timing), Ok(count)) = (timing, count) else {
                return false;
            };
            // The instantiated timer belongs to this UID, not the shared spec.
            let mut spec = self.buffs.spec_of(buff).clone();
            if let Some(g) = &mut spec.graph {
                let g = std::sync::Arc::make_mut(g);
                g.trigger = timing;
                g.trigger_count = (count > 0).then_some(count as u32);
            }
            self.buffs.insts[buff as usize].spec = self.buffs.register(spec);
            self.buffs.insts[buff as usize].trigger_count = Some(count);
            return true;
        }
        if let Plan::Attribute {
            attr,
            formula,
            value,
            serialized,
        } = plan
        {
            let Some(value) = live_value(self.bb_get(buff, *value), *value, *serialized) else {
                return false;
            };
            let mut channels = self
                .buffs
                .channel_overrides
                .get(&buff)
                .and_then(|v| v.iter().find(|(a, _)| a == attr))
                .map(|(_, c)| *c)
                .unwrap_or_else(|| {
                    let mut c = [
                        crate::fp::Fp::ZERO,
                        crate::fp::Fp::ZERO,
                        crate::fp::Fp::ZERO,
                        crate::fp::Fp::ONE,
                    ];
                    for &(a, f, v) in &self.buffs.spec_of(buff).mods {
                        if a == *attr {
                            let i = match f {
                                crate::attributes::FormulaItem::Addition => 0,
                                crate::attributes::FormulaItem::Multiplier => 1,
                                crate::attributes::FormulaItem::FinalAddition => 2,
                                crate::attributes::FormulaItem::FinalScaler => 3,
                                _ => continue,
                            };
                            c[i] = if i == 3 {
                                crate::attributes::process_final_scaler(v)
                            } else {
                                v
                            };
                        }
                    }
                    c
                });
            channels[*formula] = if *formula == 3 {
                crate::attributes::process_final_scaler(fp(value))
            } else {
                fp(value)
            };
            self.node_set_attribute_channels(buff, *attr, channels);
            return true;
        }
        let get = |operand: BbRef| self.bb_get(buff, operand);
        let mut node = match plan {
            Plan::Summon { node, .. }
            | Plan::Damage { node, .. }
            | Plan::Backward { node, .. }
            | Plan::Switch { node, .. }
            | Plan::Stack { node, .. } => (**node).clone(),
            Plan::Attribute { .. }
            | Plan::Timing { .. }
            | Plan::Range { .. }
            | Plan::RequiredInput(_) => unreachable!(),
        };
        match (plan, &mut node) {
            (
                Plan::Summon {
                    count,
                    delay,
                    bound,
                    ..
                },
                Op::Summon(spec),
            ) => {
                let Some(count) = live_value(get(*count), *count, spec.count as f32) else {
                    return false;
                };
                let Some(delay) = live_value(get(*delay), *delay, spec.delay.to_f64() as f32)
                else {
                    return false;
                };
                let Some(bound) = live_value(get(*bound), *bound, spec.bound.to_f64() as f32)
                else {
                    return false;
                };
                let spec = std::sync::Arc::make_mut(spec);
                spec.count = count as i32;
                spec.delay = fp(delay);
                spec.bound = fp(bound);
            }
            (
                Plan::Damage {
                    value,
                    multiplier,
                    scale,
                    environment,
                    ..
                },
                Op::NoSourceDamageConfigured {
                    value: amount,
                    environment: env,
                    ..
                },
            ) => {
                let Some(value) = get(*value) else {
                    return false;
                };
                let mult = match multiplier {
                    Some(r) => {
                        let Some(v) = live_value(get(*r), *r, 1.) else {
                            return false;
                        };
                        v.floor()
                    }
                    None => 1.,
                };
                let Some(scale) = live_value(get(*scale), *scale, 1.) else {
                    return false;
                };
                *amount = fp(value).mul(fp(mult)).mul(fp(scale));
                if let Some(value) = get(*environment) {
                    *env = value != 0.;
                } else if matches!(environment, BbRef::Rt(_)) {
                    return false;
                }
            }
            (Plan::Backward { distance, .. }, Op::CastingCleanup(p)) => {
                let Some(value) = get(*distance) else {
                    return false;
                };
                let crate::enemy_casting_cleanup::Plan::BackwardTile { distance, .. } = &mut **p
                else {
                    return false;
                };
                *distance = fp(value);
            }
            (Plan::Switch { mode, .. }, Op::SwitchMode { mode: out, .. }) => {
                let Some(value) = get(*mode) else {
                    return false;
                };
                if !(0. ..8.).contains(&value) {
                    return false;
                }
                *out = value as u8;
            }
            (
                Plan::Stack {
                    threshold, peeling, ..
                },
                Op::FilterStackCount { threshold: out, .. },
            ) => {
                let Some(value) = get(*threshold) else {
                    return false;
                };
                *out = value as i64 + peeling;
            }
            _ => return false,
        }
        self.run_op(cx, &node)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::SourceKind,
        event::{NullSink, Side},
        fp::Fp,
        nodes::{Ev, Role},
    };
    fn field() -> (Battle<NullSink>, u32) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        raw[Attr::MoveSpeed.idx()] = Fp::ONE;
        let u = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::from_int(3), Fp::from_int(2)),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(u);
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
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
        b.world.mover[u as usize] = Some(crate::world::Mover {
            plan: 0,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ZERO,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        (b, u)
    }
    fn bound(template: &str, values: &[(&str, f64)]) -> crate::component::CBuff {
        let pb = crate::prefab::PrefabBuff {
            key: template.into(),
            template: template.into(),
            life_type: 2,
            max_valid_stack: -1,
            max_stack: 1,
            bb: vec![("enemy_key".into(), 0., Some("text_child".into()))],
            trigger: Some((2, 0, 0.1, true, -1.)),
            override_on_event_priority: Some(false),
            on_event_priority: Some(serde_json::json!(0)),
            ..Default::default()
        };
        crate::enemy_passive_blackboard::bind_buff(
            &pb,
            &|k| {
                values
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            },
            true,
            true,
        )
        .unwrap()
        .unwrap()
    }
    fn add(b: &mut Battle<NullSink>, u: u32, cb: &crate::component::CBuff) -> u32 {
        let spec =
            crate::systems::components::spec_of(cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        if !cb.peek.is_empty() {
            b.spec_peek.insert(spec, cb.peek.clone());
        }
        b.add_buff(spec, u, Some(u)).unwrap()
    }
    #[test]
    // TEXT enemy_1207_sfji cnt "攻击消耗断刃；被击倒时未消耗的断刃会生成铜矛头（至少1个）"
    fn death_summons_use_remaining_blades_and_real_death_events() {
        for consumed in [0, 2, 4] {
            let (mut b, u) = field();
            b.level.enemies[0].prefab = "enemy_1207_sfji".into();
            b.level.enemies[0].comp = Default::default();
            b.register_comp_specs();
            b.world.comp[u as usize] = Some(crate::systems::components::CompState {
                mode: 0,
                mode_known: true,
                mode_present: true,
                ..Default::default()
            });
            b.level.summon_index.push(("text_child".into(), 0));
            let cb = bound("enemy_dead_spawn[sfji]", &[("cnt", 4.), ("cnt_add", -1.)]);
            let id = add(&mut b, u, &cb);
            for _ in 0..consumed {
                b.run_buff_graph(id, Ev::OutputAtkOrHeal);
            }
            let slot = cb
                .graph
                .as_ref()
                .unwrap()
                .rt_keys
                .iter()
                .position(|k| k == "cnt")
                .unwrap() as u8;
            assert_eq!(b.bb_get(id, BbRef::Rt(slot)), Some((4 - consumed) as f32));
            b.empty_animated_finish_event(u);
            assert_eq!(
                b.world.comp[u as usize].as_ref().unwrap().mode,
                if consumed == 4 { 1 } else { 0 }
            );
            b.world.finish_reason[u as usize] = crate::world::finish::HP_ZERO;
            b.owner_finish_events(u, crate::world::finish::HP_ZERO);
            assert_eq!(b.pending_summons.len(), (4 - consumed).max(1));
            assert!(b
                .pending_summons
                .iter()
                .all(|s| s.summoner == u && s.template == 0));
            b.clear_buffs_on_death(u);
            assert!(b.buffs.insts[id as usize].finished);
        }
    }
    #[test]
    // TEXT enemy_2134_shrshep dist "受到攻击时向后传送一段距离": the already-written distance determines the tile, with owner isolation.
    fn backward_tile_consumes_live_distance_after_write() {
        let (mut b, u) = field();
        for tile in &mut b.level.tiles {
            tile.passable_mask = 3;
            tile.height_type = 0;
            tile.kind = crate::data::TileKind::Plain;
        }
        let cb = bound("enemy_cadejo_passive", &[]);
        let id = add(&mut b, u, &cb);
        b.rt_bb
            .insert(id, vec![Some(1.), None, None].into_boxed_slice());
        b.world.facing[u as usize] = 1;
        let raw = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+AssignBackwardTileToBB, Assembly-CSharp","_dist":1.,"_distanceCustomKey":null,"_checkPassable":true});
        let op = crate::nodes::with_rt_keys(&["dist", "row", "col"], || {
            crate::nodes::compile_op(&raw, &|_| None, &|_| None)
        })
        .unwrap();
        let cx = b.buff_ctx(id);
        assert!(b.run_list(&cx, &[op.clone()]));
        assert_eq!(b.bb_get(id, BbRef::Rt(2)), Some(2.));
        b.bb_set(id, 0, 2.);
        assert!(b.run_list(&cx, &[op]));
        assert_eq!(b.bb_get(id, BbRef::Rt(2)), Some(1.));
        assert_eq!(b.world.pos[u as usize].0, Fp::from_int(3));
        let other = b.world.spawn(Side::Enemy, 1, b.world.pos[u as usize], b.world.attrs[u as usize]);
        let blink = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+BlinkNode, Assembly-CSharp","_toNextCheckpoint":false,"_toMapPosition":false,"_useNewRouteBeforeBlink":false,"_branchId":null,"_newRouteStartPointAsTargetPosition":false,"_useAnimSpeed":false,"_withoutSwitchToBlinkState":false,"_skipDisappearCheckpoint":false,"_forceSetDisappear":false,"_forceToMapPosition":false,"_distanceCustomKey":null,"_useRowAndColOnBlackboard":true,"_useRowAndColAsWorldPosition":false,"_failIfTargetGridIsRoot":false,"_switchState":true,"_toEndIfNoCheckpoint":false});
        let blink = crate::nodes::with_rt_keys(&["dist", "row", "col"], || {
            crate::nodes::compile_op(&blink, &|_| None, &|_| None)
        }).unwrap();
        assert!(b.run_list(&cx, &[blink]));
        assert_eq!(b.world.pos[u as usize].0, Fp::from_int(1));
        assert_eq!(b.world.pos[other as usize].0, Fp::from_int(3));
        b.remove_buff(id, "text_blink_unload");
        assert!(b.buffs.insts[id as usize].finished);
    }
    #[test]
    // TEXT PassiveBuffAbility filter "按黑板条件触发": missing differs from zero, and changes select both branches.
    fn filters_do_not_turn_missing_values_into_zero() {
        let (mut b, u) = field();
        let cb = bound("enemy_cadejo_passive", &[]);
        let id = add(&mut b, u, &cb);
        b.rt_bb.insert(id, vec![None].into_boxed_slice());
        let cx = b.buff_ctx(id);
        let op = Op::FilterBbRt {
            at: Role::BuffOwner,
            left: BbRef::Rt(0),
            right: None,
            value: Fp::ZERO,
            cmp: crate::nodes::Cmp::Eq,
        };
        assert!(!b.run_list(&cx, &[op.clone()]));
        b.bb_set(id, 0, 0.);
        assert!(b.run_list(&cx, &[op.clone()]));
        b.bb_set(id, 0, 2.);
        assert!(!b.run_list(&cx, &[op]));
    }

    #[test]
    // TEXT mainline16_g block_mcreep_cnt "能和1名矿工游击队交战": the first stack's count is compared with the current per-owner capacity.
    fn blocking_capacity_uses_current_threshold_and_both_filter_branches() {
        let (mut b, u) = field();
        let cb = bound(
            "mainline16_g[block_mcreep]",
            &[
                ("block_mcreep_cnt", 1.),
                ("range_radius", 0.9),
                ("range_radius_add", 0.1),
            ],
        );
        let id = add(&mut b, u, &cb);
        let cx = b.buff_ctx(id);
        let op = cb.graph.as_ref().unwrap().ops(Ev::BuffTrigger).unwrap()[0].clone();
        assert!(b.run_list(&cx, &[op.clone()]));
        let sid = b.buffs.register(crate::buff::BuffSpec::simple(
            "block_mcreep[stack]",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let mark = b.add_buff(sid, u, Some(u)).unwrap();
        assert!(!b.run_list(&cx, &[op.clone()]));
        let slot = cb
            .graph
            .as_ref()
            .unwrap()
            .rt_keys
            .iter()
            .position(|k| k == "block_mcreep_cnt")
            .unwrap();
        b.bb_set(id, slot as u8, 2.);
        assert!(b.run_list(&cx, &[op]));
        b.remove_buff(mark, "text_unload");
        assert!(b.buffs.insts[mark as usize].finished);
    }

    #[test]
    // TEXT mainline16_g range_radius "能和矿工游击队交战": the link holds both actors, releases out of range, and removes exactly its stack at finish.
    fn miner_link_uses_updated_radius_and_cleans_up_its_stack() {
        let (mut b, source) = field();
        let target = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::from_int(4), Fp::from_int(2)),
            b.world.attrs[source as usize],
        );
        b.buffs.ensure_owner(target);
        let cb = bound(
            "block_mcreep[to_mcreep]",
            &[("range_radius", 0.9), ("range_radius_add", 0.1)],
        );
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        let id = b.add_buff(spec, target, Some(source)).unwrap();
        let stack = *b.buffs.by_owner[source as usize]
            .iter()
            .find(|&&x| b.buffs.spec_of(x).key == "block_mcreep[stack]")
            .unwrap();
        assert_eq!(b.buffs.insts[stack as usize].stack, 1);
        for _ in 0..10 {
            b.tick_buffs(target);
        }
        assert!(!b.buffs.insts[id as usize].finished);
        b.world.pos[target as usize].0 = Fp::from_data(4.2);
        for _ in 0..10 {
            b.tick_buffs(target);
        }
        assert!(b.buffs.insts[id as usize].finished);
        assert!(b.buffs.insts[stack as usize].finished);
        assert!(b.buffs.by_owner[target as usize]
            .iter()
            .any(|&x| !b.buffs.insts[x as usize].finished
                && b.buffs.spec_of(x).key == "enemy_mcreep_able_to_be_blocked"));
    }

    #[test]
    // TEXT enemy_ftprg summon_cnt "侵入点": configured branch data spawns exactly its count at the authored start/interval and cleans both listeners.
    fn configured_spawn_branch_consumes_count_and_finishes() {
        let (mut b, u) = field();
        let _strings =
            crate::component::AbilityBbStr::set(vec![("branch_id".into(), "text_branch".into())]);
        let raw = serde_json::json!({"text_branch":{"phases":[{"preDelay":0.,"actions":[{"actionType":0,"key":b.level.enemies[0].key,"routeIndex":0,"count":1,"preDelay":0.,"interval":0.}]}]}});
        let data = crate::c10e_tests::data().unwrap();
        let original: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.level_path(&b.level.level_id)).unwrap(),
        )
        .unwrap();
        let walking = original["routes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|route| route["motionMode"] == 0)
            .expect("authored walking route");
        let routes = serde_json::json!([walking]);
        b.branch_runtime = crate::branch_runtime::BranchRuntime::new(&raw, &routes, &[]).unwrap();
        let pb = crate::prefab::PrefabBuff {
            key: "enemy_ftprg[start]".into(),
            template: "enemy_ftprg[start]".into(),
            life_type: 2,
            trigger: Some((2, 0, 0.5, true, -1.)),
            bb: vec![("branch_id".into(), 0., Some("text_branch".into()))],
            override_on_event_priority: Some(false),
            on_event_priority: Some(serde_json::json!(0)),
            ..Default::default()
        };
        let values = [
            ("summon_cnt", 2.),
            ("summon_start", 0.2),
            ("summon_interval", 0.3),
            ("action_index", 0.),
            ("disable_preview", 1.),
            ("preview_time", 3.),
            ("preview_less", 0.),
        ];
        let cb = crate::enemy_passive_blackboard::bind_buff(
            &pb,
            &|k| {
                values
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let before = b.world.len();
        let id = add(&mut b, u, &cb);
        for _ in 0..40 {
            b.tick_buffs(u);
        }
        assert_eq!(b.world.len() - before, 2, "{:?}", b.refused);
        assert!(b.buffs.insts[id as usize].finished);
        assert!(b.derived_buffs.get(&id).is_none_or(|children| children
            .iter()
            .all(|&child| b.buffs.insts[child as usize].finished)));
    }

    #[test]
    // TEXT enemy_10003_trwlpl mode "每次吞食需要长时间原地消化": the live mode predicate and SwitchMode consume the same value when the buff finishes.
    fn eating_mode_changes_at_finish_and_uses_the_live_value() {
        let (mut b, u) = field();
        b.level.enemies[0].prefab = "enemy_10003_trwlpl".into();
        b.level.enemies[0].comp = Default::default();
        b.register_comp_specs();
        b.world.comp[u as usize] = Some(crate::systems::components::CompState {
            mode: 0,
            mode_known: true,
            mode_present: true,
            ..Default::default()
        });
        let cb = bound("enemy_cadejo_passive", &[]);
        let id = add(&mut b, u, &cb);
        b.rt_bb.insert(id, vec![None].into_boxed_slice());
        let body = serde_json::json!({"eventToActions":{"ON_BUFF_FINISH":[
            {"$type":"Torappu.Battle.Action.Nodes+FilterByBlackboardValue, Assembly-CSharp","_targetType":"BUFF_OWNER","_anotherBuff":false,"_blackboardKey":"mode","_valueToCompare":2,"_condType":"EQUALS"},
            {"$type":"Torappu.Battle.Action.Nodes+SwitchMode, Assembly-CSharp","_targetType":"BUFF_OWNER","_modeIndex":0,"_loadModeFromBlackboard":true,"_restoreDefault":false,"_restartFSM":true}]}});
        let graph = crate::nodes::with_rt_keys(&["mode"], || {
            crate::nodes::compile("text_eat_finish", &body, &|_| None, &|_| None)
        })
        .unwrap();
        let ops = graph.ops(Ev::BuffFinish).unwrap();
        let cx = b.buff_ctx(id);
        assert!(!b.run_list(&cx, ops));
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
        b.bb_set(id, 0, 1.);
        assert!(!b.run_list(&cx, ops));
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
        let mut spec = b.buffs.spec_of(id).clone();
        spec.graph = Some(std::sync::Arc::new(graph));
        b.buffs.insts[id as usize].spec = b.buffs.register(spec);
        b.bb_set(id, 0, 2.);
        b.remove_buff(id, "text_eating_finish");
        assert!(b.buffs.insts[id as usize].finished);
        b.tick_buffs(u); // Container cleanup owns the deferred ON_BUFF_FINISH.
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 2);
    }

    #[test]
    // TEXT enemy_10003_trwlpl InitEat.cnt/token_key "吞食周围一个目标；被击倒时吐出正在消化的食物": data-only food keeps its initial count/key, subsequent writes, unit isolation and removal.
    fn food_data_pairs_are_initialized_then_read_and_written_by_ordinary_nodes() {
        let members: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_passive_blackboard_members.json"
        ))
        .unwrap();
        let row = members["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == "enemy_10003_trwlpl")
            .unwrap();
        let mut snap = crate::c13_tests::basic();
        snap.level_id = row["level"].as_str().unwrap().into();
        let level = crate::data::Level::load(crate::c10e_tests::data().unwrap(), &snap).unwrap();
        let t = level
            .enemies
            .iter()
            .find(|t| t.key == "enemy_10003_trwlpl")
            .unwrap();
        let food = t
            .comp
            .abilities
            .iter()
            .flat_map(|a| a.kind.buffs())
            .find(|b| b.key == "enemy_trwlpl_food")
            .unwrap()
            .clone();
        let (mut b, u) = field();
        let v = b.world.spawn(
            Side::Enemy,
            1,
            b.world.pos[u as usize],
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(v);
        let first = add(&mut b, u, &food);
        let second = add(&mut b, v, &food);
        assert_eq!(b.rt_numbers[&first]["cnt"], 2.);
        assert_eq!(b.rt_numbers[&second]["cnt"], 2.);
        assert_eq!(b.rt_strings[&first]["token_key"], "trap_173_slfrut");
        let mut receiver = bound("enemy_cadejo_passive", &[]);
        receiver.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            rt_keys: vec!["cnt".into(), "token_key".into()],
            rt: vec![
                crate::nodes::RtInit {
                    init: None,
                    own: true
                };
                2
            ],
            ..Default::default()
        }));
        let target = add(&mut b, u, &receiver);
        let cx = b.buff_ctx(target);
        let read = |value: &str| Op::AssignBbOthers {
            at: Role::BuffOwner,
            slot: if value == "cnt" { 0 } else { 1 },
            key: "enemy_trwlpl_food".into(),
            value_key: value.into(),
            dynamic: true,
            filter_source: None,
        };
        assert!(b.run_list(&cx, &[read("cnt"), read("token_key")]));
        assert_eq!(b.bb_get(target, BbRef::Rt(0)), Some(2.));
        assert_eq!(b.rt_strings[&target]["token_key"], "trap_173_slfrut");
        let raw = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+AssignBuffBlackboard, Assembly-CSharp","_targetType":"BUFF_OWNER","_blackboardKey":"cnt","_valueKey":"cnt","_buffKey":"enemy_trwlpl_food","_useCurBuffBB":false,"_assignString":false,"_defaultValue":0.,"_assignFirstBuff":true,"_checkAssignToBuffSource":false,"_assignToBuffSourceType":"TARGET","_assignToMainBuff":false});
        let op = crate::nodes::with_rt_keys(&["cnt", "token_key"], || {
            crate::nodes::compile_op(&raw, &|_| None, &|_| None)
        })
        .unwrap();
        b.bb_set(target, 0, 1.);
        assert!(b.run_list(&cx, &[op]));
        assert!(b.run_list(&cx, &[read("cnt")]));
        assert_eq!(b.bb_get(target, BbRef::Rt(0)), Some(1.));
        assert_eq!(b.rt_numbers[&second]["cnt"], 2.);
        b.remove_buff(first, "text_food_removed");
        assert!(!b.run_list(&cx, &[read("cnt")]));
    }
}
