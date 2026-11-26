//! [STUB casting complex nodes] Effects use actual runtime blackboards,
//! attached selectors, ordinary interruption and independently compiled routes.
use crate::{
    battle::Battle,
    data::Cell,
    enemy_casting_complex::Plan,
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Role},
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    fn complex_read(&self, cx: &Ctx, r: BbRef) -> Option<Fp> {
        match r {
            BbRef::Lit(v) => v,
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, r)),
        }
        .map(Fp::from_f32)
    }
    fn complex_endpoint(&self, cell: Cell) -> Option<Cell> {
        self.level
            .routes
            .iter()
            .flatten()
            .map(|r| r.end)
            .min_by_key(|&c| {
                crate::route::distance(crate::route::centre(cell), crate::route::centre(c))
            })
    }
    fn complex_summon_tiles(&mut self, owner: Uid, name: &str) -> Result<Vec<Cell>, String> {
        let selector = self
            .attached_selector(owner, name)
            .ok_or("summon named ability is not attached")?
            .ok_or("summon named ability has no selector")?;
        self.complex_summon_selector_tiles(owner,&selector)
    }
    fn complex_summon_selector_tiles(&mut self,owner:Uid,selector:&crate::selector_runtime::SelectorSpec)->Result<Vec<Cell>,String> {
        if !selector.tile_only {
            return self
                .find_selector_targets_rng(owner, owner, &selector, &[])
                .map(|v| {
                    v.into_iter()
                        .map(|u| World::cell_of(self.world.pos[u as usize]))
                        .collect()
                });
        }
        let enemy =
            self.world.enemy[owner as usize].ok_or("tile summon selector owner Enemy missing")?;
        let template = &self.level.enemies[enemy.template as usize];
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get()
                .enemy(&template.prefab)
                .ok_or("summon prefab missing")?,
            &template.prefab,
        )?;
        let raw = p
            .at(&selector.range_path)
            .find(|c| c.class == selector.class)
            .ok_or("summon tile selector original component missing")?;
        if raw.class == "MostCharacterSurroundTileSelector" {
            let mut cells = self.skill_object_surround_tiles(raw)?;
            cells.truncate(selector.max);
            return Ok(cells);
        }
        if raw.class=="TileSelector"&&matches!(raw.opt_i64("_filterType"),8|21|38|39|41) {let mut cells=self.tile_deployment_cells(owner,raw,&p,true)?;cells.truncate(selector.max);return Ok(cells);}
        let root = World::cell_of(self.world.pos[owner as usize]);
        let mut cells = if raw.class == "TargetOffsetTileSelector" {
            // [STUB TargetOffsetTileSelector] The serialized self selector + four
            // cardinal offsets chooses a real adjacent passable cell.
            if raw.opt_i64("_useFourDirTiles") == 0 {
                return Err("summon offset tile requires authored cardinal branch".into());
            }
            let d = raw.opt_i64("_offsetDistance") as i32;
            vec![
                Cell {
                    row: root.row - d,
                    col: root.col,
                },
                Cell {
                    row: root.row,
                    col: root.col + d,
                },
                Cell {
                    row: root.row + d,
                    col: root.col,
                },
                Cell {
                    row: root.row,
                    col: root.col - d,
                },
            ]
        } else {
            // Literal filterType0 permits actual map cells. Assume passable ground
            // cells for an Enemy summon; this does not substitute an occupant UID.
            if !matches!(raw.opt_i64("_filterType"),0|23|45) {
                return Err(format!(
                    "summon tile filter {} requires its native branch",
                    raw.opt_i64("_filterType")
                ));
            }
            (0..self.level.height)
                .flat_map(|row| (0..self.level.width).map(move |col| Cell { row, col }))
                .collect()
        };
        if raw.opt_i64("_filterType")==45 {
            // [STUB TileSelector.FILTER_BY_BLACKBOARD] Spawn only on cells
            // carrying the authored marker; an unmarked map gives no targets.
            let key=raw.opt_str("_filterBlackboardKey");
            if key.is_empty(){return Err("tile blackboard filter key missing".into());}
            cells.retain(|&cell|self.level.tile(cell).is_some_and(|tile|tile.blackboard.iter().any(|(k,v,_)|k==key&&*v!=0.)));
        }
        if raw.opt_i64("_filterType")==23 {
            // [STUB TileSelector] The literal no-target casket summon uses
            // owner-respawn tiles (23), with the original build/pass/height
            // options. No entity UID stands in for a candidate map cell.
            let options=&raw.opts["_options"];
            for key in ["checkExtraBuildableCheckers","checkTileMode","checkTileMoveCost","checkTileTypes","checkTileHidden"] {
                if options[key].as_i64().ok_or_else(||format!("summon respawn tile option {key} missing"))?!=0{return Err(format!("summon respawn tile option {key} needs its explicit Host"));}
            }
            let n=|key:&str|options[key].as_i64().ok_or_else(||format!("summon respawn tile option {key} missing"));
            let (build,pass,height)=(n("buildableType")?,n("passableMask")?,n("heightType")?);
            let mut verified=Vec::new();
            for cell in cells {
                let tile=self.level.tile(cell).ok_or("summon candidate tile missing")?;
                let current=crate::tile_options::current(tile)?;
                let b=i64::from(current.buildable);let p=i64::from(current.passable);
                let build_ok=(b==0&&n("allowNoneBuildableType")?!=0)||b&build!=0;
                let pass_ok=(p==0&&n("allowNonePassableMask")?!=0)||p&pass!=0;
                let masks=if n("checkBuildableOrPassable")?!=0{build_ok||pass_ok}else{build_ok&&pass_ok};
                let motion=if self.world.enemy[owner as usize].is_some_and(|e|e.flying){2}else{1};
                let advanced=raw.opt_i64("_ownerRespawnSelfIgnoreAdvancedBuildableMask")!=0
                    ||i64::from(current.advanced)&n("advancedBuildableMask")?!=0;
                if masks&&p&motion!=0&&advanced&&(n("checkHeightType")?==0||i64::from(current.height)==height){verified.push(cell);}
            }
            cells=verified;
        } else {
            cells.retain(|&c| self.level.tile(c).is_some_and(|t| t.height_type == 0 && t.passable_mask & 1 != 0));
        }
        if raw.opt_i64("_excludeOwnerRootTile") != 0 {
            cells.retain(|&c| c != root);
        }
        if raw.opt_i64("_alwaysRandomInTheEnd") != 0 || raw.opt_i64("_randomBeforeShrink") != 0 {
            for i in (1..cells.len()).rev() {
                self.rng_rolls += 1;
                let j = (self.rng.next_f64() * (i + 1) as f64) as usize;
                cells.swap(i, j.min(i));
            }
        }
        cells.truncate(selector.max);
        Ok(cells)
    }
    pub(crate) fn run_casting_complex_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        let result = (|| -> Result<bool, String> {
            match p {
                Plan::HpSnapshot { at, out } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let b = cx.buff.ok_or("HP snapshot requires buff")?;
                    let max = self.world.stats[u as usize].max_hp;
                    if max <= Fp::ZERO {
                        return Ok(false);
                    };
                    self.bb_set(b, *out, self.world.hp[u as usize].div(max).to_f64() as f32);
                    Ok(true)
                }
                Plan::HpTrigger {
                    at,
                    cmp,
                    step,
                    fallback,
                    count,
                    start,
                    min,
                } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let b = cx.buff.ok_or("HP threshold requires buff")?;
                    let step = self.complex_read(cx, *step).unwrap_or(*fallback);
                    if step <= Fp::ZERO {
                        return Err("HP threshold step must be positive".into());
                    }
                    let max = self.world.stats[u as usize].max_hp;
                    if max <= Fp::ZERO {
                        return Ok(false);
                    }
                    let mut ratio = self.world.hp[u as usize].div(max);
                    if let Some(min) = min {
                        ratio = ratio.max(
                            self.complex_read(cx, *min)
                                .ok_or("HP threshold minimum missing")?,
                        );
                    }
                    let loss = self.complex_read(cx, *start).unwrap_or(Fp::ONE) - ratio;
                    let cnt = self.bb_get(b, BbRef::Rt(*count)).unwrap_or(1.).max(1.) as i64;
                    if ratio <= Fp::ZERO
                        || !cmp.test_source(loss, step.mul(Fp::from_int(cnt)), true)
                    {
                        return Ok(false);
                    }
                    // [STUB HpRatioTrigger] The comparison already admits
                    // the native epsilon around a boundary. Consume that
                    // same boundary when advancing its counter, including
                    // authored float steps such as 0.2; otherwise an accepted
                    // loss can floor just below the integer and fire again.
                    let crossed = (loss + Fp::from_raw(crate::enemy_sm::IS_ZERO_RAW))
                        .div(step)
                        .floor_int()
                        .max(0);
                    self.bb_set(b, *count, (crossed + 1).max(cnt + 1) as f32);
                    Ok(true)
                }
                Plan::Interrupt {
                    at,
                    reset,
                    buff_only,
                } => {
                    let Some(u) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    if !self.enemy_host(u) {
                        return Ok(false);
                    }
                    // [STUB InterruptEnemyAbility] Stop the actual current cast, including
                    // held owner buffs. The fixed checkBuffAbility caller is a jump's buff
                    // controller; assume it interrupts the active cast rather than its UID.
                    let _ = buff_only;
                    self.enemy_casting_interrupt(u, None);
                    if let Some(t) = self.comp_tpl(u) {
                        let names = (0..self.comp_n(t))
                            .filter_map(|i| {
                                let a = self.comp_ability(t, i);
                                matches!(a.kind, crate::component::CKind::CommonAnimated { .. })
                                    .then(|| a.alias.clone())
                            })
                            .collect::<Vec<_>>();
                        for name in names {
                            if let Some(r) = self.common_named_control(u, &name, false) {
                                r?;
                            }
                        }
                    }
                    if *reset {
                        for cd in &mut self.world.enemy_skill_cd[u as usize] {
                            cd.0 = Fp::ZERO;
                        }
                    }
                    Ok(true)
                }
                Plan::KillApopsis { source } => {
                    let Some(host) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    if !self.enemy_host(host) {
                        return Ok(false);
                    }
                    let children = self
                        .world
                        .registered_units
                        .iter()
                        .copied()
                        .filter(|&u| {
                            self.world.alive[u as usize]
                                && self.world.host[u as usize] == Some(host)
                                && self.world.enemy[u as usize].is_some()
                        })
                        .collect::<Vec<_>>();
                    for u in children {
                        self.suicide(u, true, true);
                    }
                    Ok(true)
                }
                Plan::Summon {
                    end_at_owner,
                    source,
                    selector,
                    inline,
                    specs,
                    count,
                    nearest_passable,
                    ignore_missing_end,
                    managed,
                } => {
                    let Some(host) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let b = cx.buff.unwrap_or(u32::MAX - host);
                    let mut cells = if let Some(inline) = inline {
                        // [STUB SummonEnemyToTileAbility] An inline tile
                        // selector is the same real map-cell producer as a
                        // named selector, never an invented entity target.
                        self.complex_summon_selector_tiles(host,inline)?
                    } else if let Some((at, name)) = selector {
                        let Some(owner) = self.node_role(cx, *at) else {
                            return Ok(false);
                        };
                        self.complex_summon_tiles(owner, name)?
                    } else {
                        vec![World::cell_of(self.world.pos[host as usize])]
                    };
                    if *nearest_passable {
                        cells = cells
                            .into_iter()
                            .filter_map(|c| {
                                self.nearest_passable_tile(crate::route::centre(c), 1, false)
                            })
                            .collect();
                    }
                    if cells.is_empty() {
                        return Ok(false);
                    }
                    let count = if inline.is_some() {
                        (*count).min(cells.len() as u32)
                    } else {
                        *count
                    };
                    for n in 0..count {
                        let cell = cells[n as usize % cells.len()];
                        let label = selector
                            .as_ref()
                            .map_or("nearest-end", |(_, n)| n.as_str())
                            .to_owned();
                        let cursor = self
                            .enemy_casting_complex
                            .cursor
                            .entry((b, label))
                            .or_default();
                        let spec = specs[*cursor % specs.len()].clone();
                        *cursor += 1;
                        let end = if spec.no_end {
                            Cell { row: 0, col: 0 }
                        } else if *end_at_owner {
                            World::cell_of(self.world.pos[host as usize])
                        } else {
                            match self.complex_endpoint(cell) {
                                Some(c) => c,
                                None if *ignore_missing_end => continue,
                                None => {
                                    return Err(
                                        "summon nearest endpoint absent from actual routes".into()
                                    )
                                }
                            }
                        };
                        let offset = self
                            .map_random_offset((spec.bound_default, spec.bound_default))
                            .ok_or("summon random offset unavailable")?;
                        let Some(child) = self.summon_runtime_route(host, cell, end, &spec, offset)
                        else {
                            return Ok(false);
                        };
                        self.set_summoned_enemy_managed(child, *managed, false);
                        for buff in &spec.buffs {
                            let kind = cx.buff.map_or(crate::buff::SourceKind::EnemyTalent, |b| {
                                self.buffs.spec_of(b).source_kind
                            });
                            let s = crate::systems::components::spec_of(
                                &buff.0,
                                kind,
                                &mut self.programs,
                            );
                            let s = self.buffs.register(s);
                            self.rt_parent = self.rt_bb.get(&b).cloned();
                            self.add_buff(s, child, Some(host));
                            self.rt_parent = None;
                        }
                    }
                    Ok(true)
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
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        nodes::{Ev, Graph, RtInit},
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
        let u = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(r));
        b.buffs.ensure_owner(u);
        (b, u)
    }
    #[test] // TEXT enemy_ubbplwq speech hp_ratio "受到相当于开始时生命值的伤害时停止演说": actual HP snapshot and successive threshold use runtime slots.
    fn snapshot_and_threshold_read_real_hp_and_only_cross_each_boundary_once() {
        let (mut b, u) = field();
        let mut sp = BuffSpec::simple("text_speech_hp", SourceKind::EnemyTalent, None, vec![]);
        sp.graph = Some(Arc::new(Graph { disable_on_status:Vec::new(),before_fall:Vec::new(),before_exit_unbalanced:Vec::new(),before_dead:Vec::new(), ability_spell:Vec::new(), bound_strings:Vec::new(), before_disappear:Vec::new(),before_appear:Vec::new(),abnormal_dirty:Vec::new(),literal_anti:0, literal_durable:false,before_target_modifier:Vec::new(),
            ability_events_hosted: false,
            ability_finish: Vec::new(),
            events: vec![],
            trigger: None,
            trigger_count: None,
            rt_keys: vec!["max_hp_ratio".into(), "cnt".into()],
            rt: vec![
                RtInit {
                    init: None,
                    own: false,
                },
                RtInit {
                    init: None,
                    own: false,
                },
            ],
        }));
        let s = b.buffs.register(sp);
        let id = b.add_buff(s, u, Some(u)).unwrap();
        let cx = Ctx {
            buff: Some(id),
            source: Some(u),
            target: Some(u),
            ..Default::default()
        };
        assert!(b.run_casting_complex_op(
            &cx,
            &Plan::HpSnapshot {
                at: Role::BuffOwner,
                out: 0
            }
        ));
        assert_eq!(b.bb_get(id, BbRef::Rt(0)), Some(1.));
        let gate = Plan::HpTrigger {
            at: Role::BuffOwner,
            cmp: crate::nodes::Cmp::Ge,
            step: BbRef::Lit(Some(0.2)),
            fallback: Fp::ONE,
            count: 1,
            start: BbRef::Rt(0),
            min: None,
        };
        b.world.hp[u as usize] = Fp::from_int(801);
        assert!(!b.run_casting_complex_op(&cx, &gate));
        b.world.hp[u as usize] = Fp::from_int(800);
        assert!(b.run_casting_complex_op(&cx, &gate));
        assert!(!b.run_casting_complex_op(&cx, &gate));
        b.world.hp[u as usize] = Fp::from_int(600);
        assert!(b.run_casting_complex_op(&cx, &gate));
        assert!(!b.run_casting_complex_op(&cx, &gate));
        b.world.hp[u as usize] = Fp::from_int(200);
        assert!(b.run_casting_complex_op(&cx, &gate));
        assert_eq!(b.bb_get(id, BbRef::Rt(1)), Some(5.));
        assert!(!b.run_casting_complex_op(&cx, &gate));
    }
    #[test] // TEXT skzlcp_s1 interrupt "施法中断后清除召唤的凋亡造物": host UID excludes foreign summons; native Enemy enumeration supplies the target type.
    fn apoptosis_cleanup_keeps_other_hosts_and_retires_only_actual_host_summons() {
        let (mut b, u) = field();
        let mut template = b.level.enemies[0].clone();
        template.prefab = "enemy_2066_skzlcp".into();
        b.level.enemies[0] = template;
        let ec = crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        };
        b.world.enemy[u as usize] = Some(ec);
        b.live_enemies.push(u);
        b.sched.wave_live += 1;
        let attrs = b.world.attrs[u as usize];
        let mut ids = vec![];
        for i in 0..3 {
            let x = b.world.spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), attrs);
            b.buffs.ensure_owner(x);
            b.world.enemy[x as usize] = Some(ec);
            // The fixture creates real managed enemies, so their ordinary
            // death path must also own a native wave-live registration.
            b.live_enemies.push(x);
            b.sched.wave_live += 1;
            b.world.host[x as usize] = Some(if i == 1 { 999 } else { u });
            b.world.unit_meta[x as usize].native_kind =
                if i == 2 { "Enemy" } else { "ApopsisEnemy" };
            ids.push(x);
        }
        assert!(b.run_casting_complex_op(
            &Ctx {
                target: Some(u),
                ..Default::default()
            },
            &Plan::KillApopsis {
                source: Role::Target
            }
        ));
        assert!(!b.world.alive[ids[0] as usize]);
        assert!(b.world.alive[ids[1] as usize]);
        assert!(!b.world.alive[ids[2] as usize]);
        assert_eq!(b.sched.wave_live, 2);
    }
    #[test] // TEXT enemy_dhnzzh summon "召唤水手向最近的出口前进": independent actual route endpoint and same real host survive scheduler creation.
    fn nearest_endpoint_summon_uses_real_route_not_the_hosts_old_cursor() {
        let (mut b, u) = field();
        let key = b.level.enemies[0].prefab.clone();
        b.level.summon_index.push((key.clone(), 0));
        let cell = World::cell_of(b.world.pos[u as usize]);
        let end = b
            .complex_endpoint(cell)
            .expect("fixture has an authored exit");
        let spec = crate::nodes::RuntimeSummonSpec {snapshot_tile:false,
            source: Role::Target,
            target: Role::Target,
            host: None,
            key,
            motion: 0,
            unharmful: false,
            always_count_as_killed: false,
            wait: Fp::ZERO,
            bound: BbRef::Lit(Some(0.)),
            bound_default: 0.,
            source_grid: None,
            target_grid: None,
            source_end: false,
            no_end: false,
            certain_offset: (0, 0),
            avoid_highland: false,
            buffs: vec![],
            buffs_source: Role::Target,
        };
        let sp = b.buffs.register(BuffSpec::simple(
            "text_summon_holder",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let id = b.add_buff(sp, u, Some(u)).unwrap();
        let n = b.world.len();
        assert!(
            b.run_casting_complex_op(
                &Ctx {
                    buff: Some(id),
                    target: Some(u),
                    ..Default::default()
                },
                &Plan::Summon {
                    end_at_owner: false,
                    source: Role::Target,
                    selector: None,
                    inline: None,
                    specs: vec![Arc::new(spec)],
                    count: 1,
                    nearest_passable: true,
                    ignore_missing_end: false,
                    managed: true
                }
            ),
            "{:?}",
            b.refused
        );
        assert_eq!(b.world.len(), n + 1);
        assert_eq!(b.world.host[n], Some(u));
        let mv = b.world.mover[n].unwrap();
        assert_eq!(b.level.routes[mv.plan as usize].as_ref().unwrap().end, end);
    }
    #[test]
    // TEXT enemy_2066_skzlcp OngoingApoptosis "在目标位置召唤凋亡造物，施法中断时清除": the original ability uses an actual selected opponent tile.
    fn original_summon_ability_selects_a_real_target_then_spawns_an_independent_route() {
        let (mut b, owner) = field();
        b.world.enemy[owner as usize] = Some(crate::world::EnemyComp {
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
        let target = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_data(1.5), Fp::ONE),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(target);
        b.level.summon_index.push(("enemy_2086_skzdwx".into(), 0));
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_2066_skzlcp").unwrap(),
            "enemy_2066_skzlcp",
        )
        .unwrap();
        let a = p
            .at("enemy_2066_skzlcp/Skills/OngoingApoptosis/SummonApoptosis")
            .find(|c| c.class == "SummonEnemyToTileAbility")
            .unwrap();
        let op =
            crate::enemy_casting_complex::compile_ability(&p, a, &|_| None, &|_| None).unwrap();
        let crate::nodes::Op::CastingComplex(plan) = op else {
            panic!("actual scheduler adapter");
        };
        let Plan::Summon { specs, .. } = &*plan else {
            panic!("actual summon plan");
        };
        assert_eq!(specs[0].key, "enemy_2086_skzdwx");
        assert_eq!(specs[0].motion, 1);
        assert!(specs[0].unharmful);
        assert_eq!(specs[0].wait, Fp::from_int(99999));
        let before = b.world.len();
        assert!(
            b.run_casting_complex_op(
                &Ctx {
                    source: Some(owner),
                    target: Some(owner),
                    ..Default::default()
                },
                &plan
            ),
            "{:?}",
            b.refused
        );
        assert_eq!(b.world.len(), before + 1);
        assert_eq!(b.world.host[before], Some(owner));
        assert!(b.sched.unmanaged.contains(&(before as Uid)));
        assert_eq!(
            World::cell_of(b.world.pos[before]),
            World::cell_of(b.world.pos[target as usize])
        );
        assert!(b.world.enemy[before].unwrap().unharmful);
    }
}
