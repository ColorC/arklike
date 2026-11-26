//! [STUB enemy force trace] Flying trace owns a temporary destination;
//! the original route/cursor stays intact for the return and later walking.
use crate::{
    attributes::Attr,
    battle::Battle,
    data::Cell,
    enemy_casting_trace::{Plan, Trace},
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Role},
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    fn casting_trace_read(&self, cx: &Ctx, r: BbRef) -> Result<Fp, String> {
        match r {
            BbRef::Lit(v) => v,
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, r)),
        }
        .map(Fp::from_f32)
        .ok_or_else(|| "trace runtime coordinate missing".into())
    }
    pub(crate) fn run_casting_trace_op(&mut self, cx: &Ctx, op: &Plan) -> bool {
        let result = (|| -> Result<bool, String> {
            match op {
                Plan::Assign { at, x, y, map } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let b = cx.buff.ok_or("trace position write needs buff")?;
                    let (a, c) = if *map {
                        self.world.pos[u as usize]
                    } else {
                        let c = World::cell_of(self.world.pos[u as usize]);
                        (Fp::from_int(c.row as i64), Fp::from_int(c.col as i64))
                    };
                    self.bb_set(b, *x, a.to_f64() as f32);
                    self.bb_set(b, *y, c.to_f64() as f32);
                    Ok(true)
                }
                Plan::Select {
                    owner,
                    row,
                    col,
                    mark,
                    derived,
                    finish,
                } => {
                    let Some(owner) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let b = cx.buff.ok_or("trace selector needs buff")?;
                    // Literal selection is the already running ordinary ability's selector
                    // and real input target. No fabricated unit stands in for an empty tile.
                    let cast = self
                        .enemy_casting_held
                        .casts
                        .iter()
                        .filter(|((u, _), _)| *u == owner)
                        .max_by_key(|(_, c)| c.id)
                        .map(|(_, c)| c.clone())
                        .ok_or("trace selector has no running ability")?;
                    let target = if let Some(t) = cast
                        .target
                        .filter(|&u| u != owner && self.world.alive[u as usize])
                    {
                        Some(t)
                    } else if let Some(s) = &cast.plan.selector {
                        self.find_selector_targets_rng(owner, owner, s, &[])?
                            .first()
                            .copied()
                    } else {
                        None
                    };
                    let Some(target) = target else {
                        return Ok(false);
                    };
                    let cell = World::cell_of(self.world.pos[target as usize]);
                    self.bb_set(b, *row, cell.row as f32);
                    self.bb_set(b, *col, cell.col as f32);
                    if let Some(mark) = mark {
                        let kind = self.buffs.spec_of(b).source_kind;
                        let sp =
                            crate::systems::components::spec_of(&mark.0, kind, &mut self.programs);
                        let sp = self.buffs.register(sp);
                        self.rt_parent = self.rt_bb.get(&b).cloned();
                        let id = self.add_buff(sp, target, Some(owner));
                        self.rt_parent = None;
                        if let Some(id) = id.filter(|_| *derived) {
                            if !self.buffs.insts[b as usize].finished {
                                self.derived_buffs.entry(b).or_default().push(id);
                            } else if *finish {
                                self.remove_buff(id, "trace_parent_finished");
                            }
                        }
                    }
                    Ok(true)
                }
                Plan::SelectorPosition{source,offset,stop_if_empty}=>{
                    let Some(owner)=self.node_role(cx,*source).filter(|&u|self.enemy_host(u))else{return Ok(false);};
                    // [STUB EnemyForceTracePosition] Text gives no tie-break:
                    // use the current cast's real selector, otherwise the same
                    // ordinary range query as this enemy's normal attack.
                    let cast=self.enemy_casting_held.casts.iter().filter(|((u,_),_)|*u==owner).max_by_key(|(_,c)|c.id).map(|(_,c)|c.clone());
                    let target=if let Some(c)=cast {
                        if let Some(selector)=&c.plan.selector{self.find_selector_targets_rng(owner,owner,selector,&[])?.first().copied()}
                        else{c.target.filter(|&u|u!=owner&&self.world.alive[u as usize])}
                    }else{self.enemy_range_target(owner).0};
                    let Some(target)=target else{if *stop_if_empty{self.enemy_casting_traces.active.remove(&owner);}return Ok(false);};
                    let p=self.world.pos[target as usize];self.release_block(owner);
                    self.enemy_casting_traces.active.insert(owner,Trace{end:(p.0+offset.0,p.1+offset.1)});Ok(true)
                }
                Plan::TargetPosition{anchor,owner,offset,stop_if_empty}=>{
                    let Some(owner)=self.node_role(cx,*owner).filter(|&u|self.enemy_host(u))else{return Ok(false);};
                    let Some(anchor)=self.node_role(cx,*anchor).filter(|&u|self.world.alive[u as usize])else{
                        if *stop_if_empty{self.enemy_casting_traces.active.remove(&owner);}return Ok(false);
                    };
                    let p=self.world.pos[anchor as usize];self.release_block(owner);
                    self.enemy_casting_traces.active.insert(owner,Trace{end:(p.0+offset.0,p.1+offset.1)});Ok(true)
                },
                Plan::Begin {
                    source,
                    target,
                    first,
                    second,
                    map,
                    offset,
                } => {
                    let Some(owner) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let _ = self.node_role(cx, *target);
                    if !self.enemy_host(owner) {
                        return Ok(false);
                    };
                    let (a, c) = (
                        self.casting_trace_read(cx, *first)?,
                        self.casting_trace_read(cx, *second)?,
                    );
                    let p = if *map {
                        (a, c)
                    } else {
                        crate::route::centre(Cell {
                            row: a.floor_int() as i32,
                            col: c.floor_int() as i32,
                        })
                    };
                    self.release_block(owner);
                    self.enemy_casting_traces.active.insert(
                        owner,
                        Trace {
                            end: (p.0 + offset.0, p.1 + offset.1),
                        },
                    );
                    Ok(true)
                }
                Plan::Check {
                    at,
                    first,
                    second,
                    map,
                    center,
                    tolerance,
                } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let (a, c) = (
                        self.casting_trace_read(cx, *first)?,
                        self.casting_trace_read(cx, *second)?,
                    );
                    let pos = self.world.pos[u as usize];
                    if *map {
                        return Ok(crate::route::distance(pos, (a, c)) <= *tolerance);
                    };
                    let cell = Cell {
                        row: a.floor_int() as i32,
                        col: c.floor_int() as i32,
                    };
                    Ok(if *center {
                        crate::route::distance(pos, crate::route::centre(cell)) <= *tolerance
                    } else {
                        World::cell_of(pos) == cell
                    })
                }
                Plan::IsTracing { at } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    Ok(self.enemy_casting_traces.active.contains_key(&u))
                }
                Plan::FinishEveryCharacter {
                    key,
                    source,
                    decrement,
                } => {
                    let source = source.map(|r| self.node_role(cx, r));
                    let ids = self
                        .buffs
                        .insts
                        .iter()
                        .enumerate()
                        .filter_map(|(i, b)| {
                            (!b.finished
                                && self.world.unit_meta[b.owner as usize].actual_character
                                && self.buffs.specs[b.spec as usize].key == *key
                                && source.is_none_or(|s| b.source == s))
                            .then_some(i as u32)
                        })
                        .collect::<Vec<_>>();
                    for id in ids {
                        if *decrement {
                            self.dec_stack_or_finish(id, 1, "trace_finish_character_mark");
                        } else {
                            self.remove_buff(id, "trace_finish_character_mark");
                        }
                    }
                    Ok(true)
                }
                Plan::TriggerSkill {
                    owner,
                    target,
                    name,
                    active,
                    ready,
                    force_selector,
                    interrupt,
                    clear_palsy,
                    direct,
                } => {
                    let Some(owner) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let Some(t) = self.world.enemy[owner as usize].map(|e| e.template as usize)
                    else {
                        return Ok(false);
                    };
                    let candidate = self.level.enemies[t].skills.iter().enumerate().find_map(
                        |(i, s)| match s {
                            crate::enemy_skill::EnemySkillImpl::CastingBuff { plan }
                                if plan.prefab_key == *name =>
                            {
                                Some((i, plan.clone()))
                            }
                            _ => None,
                        },
                    );
                    let Some((i, plan)) = candidate else {
                        let Some(slot) = self.comp_enemy_skill(owner, name) else {
                            return Ok(false);
                        };
                        return Ok(self.trigger_enemy_skill(owner, slot, *interrupt));
                    };
                    if *active
                        && (!plan.enabled
                            || plan.mode.is_some_and(|m| {
                                self.world.comp[owner as usize]
                                    .as_ref()
                                    .is_none_or(|s| s.mode != m)
                            }))
                    {
                        return Ok(false);
                    }
                    if *ready
                        && (self.world.enemy_skill_cd[owner as usize]
                            .get(i)
                            .is_none_or(|(cd, count)| *cd > Fp::ZERO || crate::enemy_skill::is_used_up(plan.max_trigger,*count,true))
                            || self.world.enemy_sp[owner as usize] < plan.sp_cost)
                    {
                        return Ok(false);
                    }
                    let target = if *force_selector {
                        let s = plan
                            .selector
                            .as_ref()
                            .ok_or("forced skill selector missing")?;
                        self.find_selector_targets_rng(owner, owner, s, &[])?
                            .first()
                            .copied()
                    } else {
                        self.node_role(cx, *target)
                    };
                    if target.is_none() && !*direct {
                        return Ok(false);
                    }
                    if *clear_palsy {
                        let ids = self
                            .buffs
                            .insts
                            .iter()
                            .enumerate()
                            .filter_map(|(i, b)| {
                                (!b.finished
                                    && b.owner == owner
                                    && self.buffs.specs[b.spec as usize].abnormal
                                        & crate::buff::ABN_PALSY
                                        != 0)
                                    .then_some(i as u32)
                            })
                            .collect::<Vec<_>>();
                        for id in ids {
                            self.remove_buff(id, "trace_clear_palsy");
                        }
                    }
                    if *interrupt != 0 {
                        self.interrupt_cast(owner);
                    }
                    Ok(self.casting_start(owner, i, target))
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
    pub(crate) fn enemy_casting_trace_tick(&mut self, owner: Uid) -> bool {
        let Some(trace) = self.enemy_casting_traces.active.get(&owner).cloned() else {
            return false;
        };
        let u = owner as usize;
        if !self.world.alive[u] {
            self.enemy_casting_traces.active.remove(&owner);
            return false;
        }
        if self.world.abnormal[u]
            & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN | crate::buff::ABN_UNMOVABLE_ANY)
            != 0
        {
            return true;
        }
        let pos = self.world.pos[u];
        let distance = crate::route::distance(pos, trace.end);
        let step = self.world.attrs[u]
            .get(Attr::MoveSpeed)
            .mul(self.dt)
            .mul(self.level.options.move_multiplier);
        // [STUB EnemyForceTracePosition] The fixed caller is flying: use its
        // authored movement speed on the straight map segment, not a fake route
        // endpoint or a fitted animation time. Original cursor progress is untouched.
        if distance <= step || distance <= Fp::from_data(0.00001) {
            self.world.pos[u] = trace.end;
            self.enemy_casting_traces.active.remove(&owner);
        } else if step > Fp::ZERO {
            let delta = (trace.end.0 - pos.0, trace.end.1 - pos.1);
            self.world.pos[u] = (
                pos.0 + delta.0.div(distance).mul(step),
                pos.1 + delta.1.div(distance).mul(step),
            );
            self.native_set_body(
                owner,
                (delta.0.to_f64() as f32, delta.1.to_f64() as f32),
                false,
            );
        }
        self.update_enemy_current_tile(owner, false);
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        nodes::{Graph, RtInit},
    };
    use std::sync::Arc;
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut r = [Fp::ZERO; N_ATTR];
        r[Attr::MaxHp.idx()] = Fp::from_int(1000);
        r[Attr::MoveSpeed.idx()] = Fp::from_int(2);
        let u = b.world.spawn(
            Side::Enemy,
            1,
            crate::route::centre(Cell { row: 1, col: 1 }),
            AttrSet::new(r),
        );
        b.buffs.ensure_owner(u);
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: true,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.motion[u as usize].mode = 1;
        (b, u)
    }
    fn holder(b: &mut Battle<NullSink>, u: Uid) -> u32 {
        let mut sp = BuffSpec::simple("text_vampir_coords", SourceKind::EnemyTalent, None, vec![]);
        sp.graph = Some(Arc::new(Graph {
            rt_keys: vec!["row".into(), "col".into(), "map_x".into(), "map_y".into()],
            rt: vec![
                RtInit {
                    init: None,
                    own: false
                };
                4
            ],
            ..Default::default()
        }));
        let sp = b.buffs.register(sp);
        b.add_buff(sp, u, Some(u)).unwrap()
    }
    #[test] // TEXT enemy_6034_vampir Fly "飞向目标所在地块并返回": coordinates snapshot actual positions, flight uses authored speed and preserves the original cursor.
    fn coordinate_writes_fly_and_return_keep_the_real_route_cursor() {
        let (mut b, u) = field();
        let id = holder(&mut b, u);
        let cx = Ctx {
            buff: Some(id),
            target: Some(u),
            source: Some(u),
            ..Default::default()
        };
        let start = b.world.pos[u as usize];
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Assign {
                at: Role::Target,
                x: 0,
                y: 1,
                map: false
            }
        ));
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Assign {
                at: Role::Target,
                x: 2,
                y: 3,
                map: true
            }
        ));
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(1.));
        assert_eq!(b.bb_get(id, BbRef::Rt(1)), Some(1.));
        assert_eq!(b.bb_get(id, BbRef::Rt(2)), Some(start.0.to_f64() as f32));
        b.world.mover[u as usize] = Some(crate::world::Mover {
            plan: 0,
            step: 7,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        let old = b.world.mover[u as usize].unwrap();
        b.dt = Fp::ONE;
        b.level.options.move_multiplier = Fp::ONE;
        let goal = crate::route::centre(Cell { row: 2, col: 3 });
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Begin {
                source: Role::Target,
                target: Role::Target,
                first: BbRef::Lit(Some(2.)),
                second: BbRef::Lit(Some(3.)),
                map: false,
                offset: (Fp::ZERO, Fp::ZERO)
            }
        ));
        assert!(b.run_casting_trace_op(&cx, &Plan::IsTracing { at: Role::Target }));
        assert!(b.enemy_casting_trace_tick(u));
        let moved = crate::route::distance(start, b.world.pos[u as usize]);
        assert!((moved - Fp::from_int(2)).abs() < Fp::from_data(0.0001));
        assert!(b.enemy_casting_trace_tick(u));
        assert_eq!(b.world.pos[u as usize], goal);
        assert!(!b.run_casting_trace_op(&cx, &Plan::IsTracing { at: Role::Target }));
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Check {
                at: Role::Target,
                first: BbRef::Lit(Some(2.)),
                second: BbRef::Lit(Some(3.)),
                map: false,
                center: false,
                tolerance: Fp::from_data(0.1)
            }
        ));
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Begin {
                source: Role::Target,
                target: Role::Target,
                first: BbRef::Rt(2),
                second: BbRef::Rt(3),
                map: true,
                offset: (Fp::ZERO, Fp::ZERO)
            }
        ));
        while b.enemy_casting_traces.active.contains_key(&u) {
            b.enemy_casting_trace_tick(u);
        }
        assert_eq!(b.world.pos[u as usize], start);
        let now = b.world.mover[u as usize].unwrap();
        assert_eq!(
            (now.plan, now.step, now.fragment_start),
            (old.plan, old.step, old.fragment_start)
        );
    }
    #[test] // TEXT vampir flag "标记选中目标，目标死亡后获得闪避": real selection marks a Character; its ordinary death runs the original graph and clears the marks.
    fn selected_target_and_marker_are_real_and_cleanup_is_character_scoped() {
        let (mut b, u) = field();
        let mut t = b.level.enemies[0].clone();
        t.prefab = "enemy_10203_mumag".into();
        let row = serde_json::json!({"prefabKey":"ChargeRift","cooldown":10.0,"initCooldown":0.0,"spCost":0,"blackboard":[{"key":"def","value":2.0},{"key":"sp","value":1.0},{"key":"duration","value":15.0},{"key":"hit_duration","value":15.0}]});
        t.skills_raw = vec![row.clone()];
        let object = crate::enemy_skill_objects::catalog().enemies["enemy_10203_mumag"]
            .iter()
            .find(|o| o.skill_key == "ChargeRift")
            .unwrap();
        let plan = crate::enemy_casting_buff::compile_skill(&t, &row, object).unwrap();
        b.level.enemies[0] = t;
        let target = b.world.spawn(
            Side::Ally,
            1,
            crate::route::centre(Cell { row: 2, col: 3 }),
            b.world.attrs[u as usize],
        );
        b.world.unit_meta[target as usize].actual_character = true;
        b.buffs.ensure_owner(target);
        assert!(b.casting_start_plan(u, 123, Some(target), Arc::new(plan)));
        let id = holder(&mut b, u);
        let body = crate::enemy_casting_buff::template_info("vampir[fly]")
            .unwrap()
            .body
            .as_ref()
            .unwrap();
        let raw = body["eventToActions"]["ON_BUFF_START"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| {
                v["$type"]
                    .as_str()
                    .is_some_and(|s| s.contains("AssignTraceTargetPosToBBBySelector"))
            })
            .unwrap();
        let mark = crate::component::bind_buff(
            &crate::nodes::prefab_buff_of_template_json(&raw["_buffToTraceTarget"]).unwrap(),
            // Explicit creator values for the complete mark graph's return
            // and evasion branches. These are controlled fixture inputs;
            // the marker's real start/finish lists are retained unchanged.
            &|key| match key {
                "move_speed" => Some(2.),
                "prob" => Some(0.5),
                _ => None,
            },
            false,
            true,
        )
        .unwrap()
        .unwrap();
        let mark = Arc::new(mark);
        let cx = Ctx {
            buff: Some(id),
            source: Some(u),
            target: Some(u),
            ..Default::default()
        };
        assert!(b.run_casting_trace_op(
            &cx,
            &Plan::Select {
                owner: Role::Target,
                row: 0,
                col: 1,
                mark: Some(crate::nodes::ChildBuff(mark.clone())),
                derived: false,
                finish: false
            }
        ));
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(2.));
        assert_eq!(b.bb_get(id, BbRef::Rt(1)), Some(3.));
        assert!(b.buffs.contains_enabled(target, "vampir[flag]", Some(u)));
        b.remove_buff(id, "text_parent_finish");
        assert!(b.buffs.contains_enabled(target, "vampir[flag]", Some(u)));
        assert!(b.run_casting_trace_op(
            &Ctx::default(),
            &Plan::FinishEveryCharacter {
                key: "vampir[flag]".into(),
                source: None,
                decrement: false
            }
        ));
        assert!(!b.buffs.contains_enabled(target, "vampir[flag]", Some(u)));

        // Control only the source's attack-state predicate with a real buff.
        // The target retains the complete original flag graph, whose
        // ON_OWNER_DYING branch must create the authored evade child itself.
        let attack = b.buffs.register(BuffSpec::simple(
            "vampir[in_attack]",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let attack = b.add_buff(attack, u, Some(u)).unwrap();
        let parent = holder(&mut b, u);
        let epoch = b.node_refusal_epoch;
        assert!(b.run_casting_trace_op(
            &Ctx {
                buff: Some(parent),
                source: Some(u),
                target: Some(u),
                ..Default::default()
            },
            &Plan::Select {
                owner: Role::Target,
                row: 0,
                col: 1,
                mark: Some(crate::nodes::ChildBuff(mark)),
                derived: false,
                finish: false
            }
        ));
        assert!(b.buffs.contains_enabled(target, "vampir[flag]", Some(u)));
        b.suicide(target, false, true);
        assert!(!b.world.alive[target as usize]);
        assert!(b.world.alive[u as usize]);
        assert!(b.buffs.insts[attack as usize].finished);
        assert!(b.buffs.contains_enabled(u, "vampir[evade]", Some(u)));
        assert!(!b.buffs.contains_enabled(target, "vampir[flag]", Some(u)));
        assert_eq!(b.node_refusal_epoch, epoch);
    }
}
