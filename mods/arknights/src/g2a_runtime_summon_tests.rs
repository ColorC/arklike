//!  through ordinary Battle.run_list, the scheduler and movement.
//! The stage is a fixture; assertions exercise shared source/target rules.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, SourceKind};
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Op, Role};
use crate::systems::nodes::Ctx;
use crate::world::{Uid, World};
use serde_json::{json, Value};

fn initial(_unused_config: u32) -> Battle<NullSink> {
    let data = crate::c10e_tests::data().expect("source integration gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    Battle::new_with(data, &snap, NullSink, false, BattleOpts {   ..Default::default() }).unwrap()
}

#[test]
fn explicitly_unseeded_map_stream_never_becomes_seed_zero() {
    let data = crate::c10e_tests::data().expect("gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();

    // Construct the unavailable native stream explicitly; current defaults seed it.
    b.map_rng = None;
    assert!(b.map_rng.is_none());
    let mut expected = b.rng.clone();
    assert!(b.map_random_offset((0.5,0.5)).is_none());
    assert_eq!(b.rng.next_f64(),expected.next_f64(),"Map cannot borrow the controller stream");
    let rolls = b.map_rng_rolls;
    assert_eq!(b.map_random_offset((0.0,0.0)),Some((Fp::ZERO,Fp::ZERO)), "zero range is proven even with default options");
    assert_eq!(b.map_rng_rolls,rolls+2);

    assert!(b.map_rng.is_none(), "zero samples cannot fabricate a seed/state");

    let rolls = b.map_rng_rolls;
    assert_eq!(b.map_random_offset((0.0,0.0)),Some((Fp::ZERO,Fp::ZERO)));
    assert_eq!(b.map_rng_rolls,rolls+2,"zero-range calls still consume two logical Samples");
    assert!(b.map_rng.is_none(),"known zero displacement does not invent the unknown seed");
    assert!(b.map_random_offset((0.5,0.0)).is_none());
}

#[test]
fn normal_birth_samples_the_level_stream_and_installs_its_own_negative_locator() {
    let mut b = initial(0);
    let mut expected = b.map_rng.clone().expect("explicit positive level seed");
    let mut controller = b.rng.clone();
    let extent = 0.125_f32;
    for route in b.level.routes.iter_mut().flatten() {
        route.spawn_random_range = (Fp::from_f32(extent),Fp::from_f32(extent));
    }
    // P3 tb11/tb12 hook trace: the first Route.GetSpawnOffset pair is
    // drawn before Enemy.Spawn and discarded; the second places the enemy.
    expected.next_f64();
    expected.next_f64();
    let x = expected.next_f64() as f32;
    let y = expected.next_f64() as f32;
    let sample = ((extent- -extent)*x+ -extent,(extent- -extent)*y+ -extent);
    let uid = first(&mut b);let u=uid as usize;
    let plan=b.world.mover[u].unwrap().plan as usize;
    let fixed=b.level.routes[plan].as_ref().unwrap().spawn_offset;
    let total=(Fp::from_f32(fixed.0.as_f32()+sample.0),Fp::from_f32(fixed.1.as_f32()+sample.1));
    let start=b.plans[plan].as_ref().unwrap().start;
    // Enemy.Init SetPosition: deterministic 4-decimal rounding (V2::deterministic).
    let placed=crate::steering::V2{x:(start.0+total.0-fixed.0).to_f64() as f32,y:(start.1+total.1-fixed.1).to_f64() as f32}.deterministic();
    assert_eq!(b.world.pos[u],(Fp::from_f32(placed.x),Fp::from_f32(placed.y)));
    let off=b.world.native_cursor[u].as_ref().unwrap().locator_offset.unwrap();
    assert_eq!((off.x,off.y),(-total.0.as_f32(),-total.1.as_f32()));
    assert_eq!(b.map_rng_rolls,4);
    assert_eq!(b.map_rng.as_mut().unwrap().next_f64(),expected.next_f64());
    assert_eq!(b.rng.next_f64(),controller.next_f64(),"map samples cannot move the controller state");
}

fn first(b: &mut Battle<NullSink>) -> Uid {
    for _ in 0..36000 {
        b.tick();
        if let Some(&uid) = b.live_enemies.first() { return uid; }
    }
    panic!("fixture did not spawn an enemy");
}

fn target(b: &mut Battle<NullSink>, host: Uid, cell: crate::data::Cell) -> Uid {
    let attrs = b.world.attrs[host as usize];
    // A visual object in the snapshot, not a combat target in live_ops.
    let uid = b.world.spawn(Side::Ally, 0, crate::route::centre(cell), attrs);
    b.buffs.ensure_owner(uid);
    uid
}

fn raw(key: &str) -> Value {
    json!({
        "$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute, Assembly-CSharp",
        "_source":"SOURCE", "_target":"TARGET", "_useSpecialHost":true, "_host":"SOURCE",
        "_useRandomEnemy":false, "_enemyKey":key, "_motionMode":"WALK",
        "_unharmful":true, "_alwaysCountAsKilled":false, "_waitTime":0.0, "_spawnOffset":0.0,
        "_selectTileInSnapshot":false, "_sourceTileViaBb":false, "_buffs":[],
        "_useSourceEndPosition":false, "_targetTileViaBb":false, "_avoidHighland":false,
        "_noEndPosition":false, "_force":false, "_addBuffsSource":"SOURCE", "_changeSpawnCertainPos":false
    })
}

fn compile(raw: Value) -> Result<Op, String> {
    let body = json!({"eventToActions":{"ON_BUFF_START":[raw]}});
    let graph = crate::nodes::compile("g2a_runtime_summon_fixture", &body, &|_| None, &|_| None)?;
    assert_eq!(graph.events[0].0, Ev::BuffStart);
    Ok(graph.events[0].1[0].clone())
}

fn body_for(b: &mut Battle<NullSink>, host: Uid) -> Value {
    let template = b.world.enemy[host as usize].unwrap().template as usize;
    let key = b.level.enemies[template].key.clone();
    if !b.level.summon_index.iter().any(|(k, _)| k == &key) {
        b.level.summon_index.push((key.clone(), template));
    }
    raw(&key)
}

fn adjacent(b: &Battle<NullSink>, host: Uid) -> crate::data::Cell {
    let c = World::cell_of(b.world.pos[host as usize]);
    [(c.row, c.col + 1), (c.row, c.col - 1), (c.row + 1, c.col), (c.row - 1, c.col)]
        .into_iter().map(|(row, col)| crate::data::Cell { row, col })
        .find(|&c| b.level.tile(c).is_some_and(|t| t.walkable() && t.kind != crate::data::TileKind::Hole))
        .expect("walkable adjacent route endpoint")
}

#[test]
fn runtime_summon_is_immediate_unmanaged_and_uses_a_fresh_waiting_route() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = adjacent(&b, host);
    let t = target(&mut b, host, cell);
    let mut body = body_for(&mut b, host);
    body["_source"] = json!("TARGET");
    body["_waitTime"] = json!(1.0);
    let op = compile(body).unwrap();
    let route_count = b.plans.len();
    let child = b.world.side.len() as Uid;
    let wave_live = b.sched.wave_live;
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    assert_eq!(b.world.side.len(), child as usize + 1);
    assert_eq!(b.world.pos[child as usize], crate::route::centre(cell));
    assert_eq!(b.world.host[child as usize], Some(host));
    assert!(b.world.enemy[child as usize].unwrap().unharmful);
    assert_eq!(b.world.mover[child as usize].unwrap().plan as usize, route_count);
    assert_eq!(b.sched.wave_live, wave_live);
    assert!(b.sched.unmanaged.contains(&child));
    let r = b.level.routes[route_count].as_ref().unwrap();
    assert_eq!((r.start, r.end), (cell, cell));
    assert!(r.visit_every_check_point, "Scheduler060119b6 explicitly sets RouteData+0x43");
    assert!(matches!(b.plans[route_count].as_ref().unwrap().steps[0], crate::route::Step::MoveTo { .. }));
    assert!(matches!(b.plans[route_count].as_ref().unwrap().steps[1], crate::route::Step::WaitSeconds(_)));
    assert!(!b.move_enemy(child), "reaching the endpoint must not skip its waiting checkpoint");
    assert_eq!(b.world.mover[child as usize].unwrap().step, 1);
    b.play_time += Fp::from_int(1);
    assert!(b.move_enemy(child));
}

#[test]
fn runtime_summon_walks_its_new_route_and_unharmful_exit_preserves_life() {
    let mut b = initial(0);
    let host = first(&mut b);
    let end = adjacent(&b, host);
    let t = target(&mut b, host, end);
    let op = compile(body_for(&mut b, host)).unwrap();
    let child = b.world.side.len() as Uid;
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    let life = b.life;
    let start = b.world.pos[child as usize];
    for _ in 0..3000 {
        if !b.world.alive[child as usize] { break; }
        b.tick();
    }
    assert!(!b.world.alive[child as usize], "real mover must finish the runtime route");
    assert_ne!(b.world.pos[child as usize], start);
    assert_eq!(World::cell_of(b.world.pos[child as usize]), end);
    assert_eq!(b.world.finish_reason[child as usize], crate::world::finish::REACH_EXIT);
    assert_eq!(b.life, life);
    assert!(!b.sched.unmanaged.contains(&child));
}

#[test]
fn map_stream_consumes_birth_then_route_and_birth_draws_even_at_zero_range() {
    let mut b = initial(0);
    let mut expected = b.map_rng.clone().expect("fixture has an explicit map seed");
    let host = first(&mut b);
    // Each wave spawn draws two Route.GetSpawnOffset pairs (P3 tb11/tb12).
    for _ in 0..b.spawned * 4 { expected.next_f64(); }
    let mut actual = b.map_rng.clone().unwrap();
    assert_eq!(actual.next_f64(), expected.next_f64());
    let before = b.map_rng.clone().unwrap();
    let mut controller = b.rng.clone();
    let cell = World::cell_of(b.world.pos[host as usize]);
    let t = target(&mut b, host, cell);
    let mut body = body_for(&mut b, host);
    body["_source"] = json!("TARGET");
    body["_waitTime"] = json!(1.0);
    let op = compile(body).unwrap();
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    let mut expected = before;
    for _ in 0..6 { expected.next_f64(); }
    assert_eq!(b.map_rng.clone().unwrap().next_f64(), expected.next_f64());
    assert_eq!(b.rng.clone().next_f64(), controller.next_f64(), "Map.random is independent of controller.randomImp");
}

#[test]
fn host_refusal_cannot_be_swallowed_by_ifnot_or_ifelse_and_repeats_propagate() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = World::cell_of(b.world.pos[host as usize]);
    let t = target(&mut b, host, cell);
    let mut body = body_for(&mut b, host);
    body["_spawnOffset"] = json!(0.5);
    let op = compile(body).unwrap();
    b.map_rng = None;
    let cx = Ctx { source: Some(host), target: Some(t), ..Default::default() };
    let life = b.life;
    let count = b.world.side.len();
    let mark = Op::ModifyLifePoint { src: Role::Source, delta: 1 };
    for _ in 0..2 {
        assert!(!b.run_list(&cx, &[op.clone(), Op::IfNot, mark.clone()]));
        assert!(!b.run_list(&cx, &[Op::IfElse { cond: Box::new(op.clone()), then: vec![], els: vec![mark.clone()] }]));
    }
    assert_eq!(b.life, life);
    assert_eq!(b.world.side.len(), count);
    assert!(b.refused.iter().any(|(_, s)| s.contains("Map.random")));
    // Missing snapshot operands are normal native false results, so IfNot runs.
    assert!(b.run_list(&Ctx::default(), &[op, Op::IfNot, mark]));
    assert_eq!(b.life, life + 1);
}

#[test]
fn grid_blackboard_is_read_live_and_certain_offset_is_applied_before_route_build() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = World::cell_of(b.world.pos[host as usize]);
    let end = adjacent(&b, host);
    let t = target(&mut b, host, end);
    let mut body = body_for(&mut b, host);
    body["_sourceTileViaBb"] = json!(true);
    body["_sourceRowKey"] = json!("row");
    body["_sourceColKey"] = json!("col");
    body["_changeSpawnCertainPos"] = json!(true);
    body["_spawnCertainOffsetX"] = json!(1);
    body["_spawnCertainOffsetY"] = json!(-1);
    let op = crate::nodes::with_rt_keys(&["row", "col"], || compile(body)).unwrap();
    let parent = b.buffs.register(BuffSpec::simple("g2a_grid_parent", SourceKind::EnemyTalent, None, vec![]));
    let pb = b.add_buff(parent, host, Some(host)).unwrap();
    b.rt_bb.insert(pb, vec![Some((cell.row - 1) as f32), Some((cell.col + 1) as f32)].into_boxed_slice());
    let route = b.plans.len();
    assert!(b.run_list(&Ctx { buff: Some(pb), source: Some(host), target: Some(t), ..Default::default() }, &[op.clone()]));
    assert_eq!(b.level.routes[route].as_ref().unwrap().start, cell);
    b.bb_set(pb, 0, (end.row - 1) as f32);
    b.bb_set(pb, 1, (end.col + 1) as f32);
    assert!(b.run_list(&Ctx { buff: Some(pb), source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    assert_eq!(b.level.routes[route + 1].as_ref().unwrap().start, end);
}

#[test]
fn source_route_endpoint_takes_precedence_over_target_grid_and_missing_bb_host_refuses() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = World::cell_of(b.world.pos[host as usize]);
    let t = target(&mut b, host, cell);
    let expected = b.level.routes[b.world.mover[host as usize].unwrap().plan as usize].as_ref().unwrap().end;
    let mut body = body_for(&mut b, host);
    body["_useSourceEndPosition"] = json!(true);
    body["_targetTileViaBb"] = json!(true);
    body["_targetRowKey"] = json!("unused_row");
    body["_targetColKey"] = json!("unused_col");
    let op = crate::nodes::with_rt_keys(&["unused_row", "unused_col"], || compile(body)).unwrap();
    let route = b.plans.len();
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op.clone()]));
    assert_eq!(b.level.routes[route].as_ref().unwrap().end, expected);
    let Op::RuntimeSummon(mut spec) = op else { unreachable!() };
    std::sync::Arc::make_mut(&mut spec).bound = BbRef::Rt(0);
    let count = b.world.side.len();
    assert!(!b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[Op::RuntimeSummon(spec), Op::IfNot]));
    assert_eq!(b.world.side.len(), count);
    assert!(b.refused.iter().any(|(_, s)| s.contains("blackboard requires")));
}

#[test]
fn runtime_summon_adds_real_buffs_with_the_selected_source() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = World::cell_of(b.world.pos[host as usize]);
    let t = target(&mut b, host, cell);
    let parent = b.buffs.register(BuffSpec::simple("g2a_summon_parent", SourceKind::EnemyTalent, None, vec![]));
    let pb = b.add_buff(parent, host, Some(host)).unwrap();
    let mut body = body_for(&mut b, host);
    body["_addBuffsSource"] = json!("TARGET");
    body["_buffs"] = json!([{
        "attributes":{"abnormalFlags":["INVINCIBLE"], "abnormalImmunes":[], "abnormalAntis":[], "abnormalCombos":[], "abnormalComboImmunes":[], "attributeModifiers":[]},
        "overrideOnEventPriority": true, "onEventPriority": 0, "buffKey":"g2a_summoned_invincible", "loadFromDB":false, "templateKey":"empty",
        "disableOverride":false, "overrideKey":null, "overrideType":"DEFAULT",
        "maxStackCnt":1, "maxValidStackCnt":-1, "refreshRemainingTimeWhenStackMax":false,
        "clearAllStackCntWhenTimeUp":false, "independentCharacterSource":false,
        "lifeTimeType":"LIMITED", "durationKey":null, "lifeTime":5.0,
        "triggerLifeType":"IMMEDIATELY", "triggerCnt":0, "triggerInterval":-1.0,
        "waitFirstTriggerInterval":true, "firstTriggerInterval":-1.0, "priority":-1, "blackboard":[]
    }]);
    let op = compile(body).unwrap();
    let child = b.world.side.len() as Uid;
    assert!(b.run_list(&Ctx { buff: Some(pb), source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    let buff = b.buffs.by_owner[child as usize].iter().map(|&uid| b.buffs.insts[uid as usize])
        .find(|i| b.buffs.specs[i.spec as usize].key == "g2a_summoned_invincible").expect("summoned enemy's real BuffContainer");
    assert_eq!(buff.source, Some(t));
    assert_eq!(buff.remaining, Some(Fp::from_int(5)));
    assert_ne!(b.world.abnormal[child as usize] & crate::buff::ABN_INVINCIBLE, 0);
}

#[test]
fn avoid_highland_clears_offset_after_draws_and_empty_grid_keys_keep_visual_position() {
    let mut b = initial(0);
    let host = first(&mut b);
    let cell = World::cell_of(b.world.pos[host as usize]);
    let t = target(&mut b, host, cell);
    let mut body = body_for(&mut b, host);
    body["_sourceTileViaBb"] = json!(true);
    body["_sourceRowKey"] = json!("");
    body["_sourceColKey"] = json!("ignored_col");
    body["_avoidHighland"] = json!(true);
    body["_spawnOffset"] = json!(0.25);
    body["_waitTime"] = json!(1.0);
    // Route construction is degenerate here; height changes only the
    // scheduler's explicit spawn-offset guard, without a path oracle.
    for tile in &mut b.level.tiles { tile.height_type = 1; }
    let mut expected = b.map_rng.clone().unwrap();
    let op = compile(body).unwrap();
    let route = b.plans.len();
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    let r = b.level.routes[route].as_ref().unwrap();
    assert_eq!(r.start, cell);
    assert_eq!(r.spawn_offset, (Fp::ZERO, Fp::ZERO));
    for _ in 0..6 { expected.next_f64(); }
    assert_eq!(b.map_rng.clone().unwrap().next_f64(), expected.next_f64());
}

#[test]
fn runtime_route_has_compile_and_execution_rollback_and_rejects_unknown_branches() {

    assert!(crate::nodes::covers(&["SummonEnemyWithRuntimeRoute".into()]));
    for field in ["_useRandomEnemy", "_force"] {
        let mut body = raw("fixture_enemy");
        body[field] = json!(true);
        assert!(compile(body).unwrap_err().contains(field));
    }
    let mut body = raw("fixture_enemy");
    body["_unknownSourceBranch"] = json!(false);
    assert!(compile(body).unwrap_err().contains("unsupported field"));
    let mut body = raw("fixture_enemy");
    body["_source"] = json!("MAIN_TARGET");
    assert!(compile(body).is_err());
    // The shared Host already supports snapshot tiles. Verify the actual
    // snapshot wins over the source's current position instead of retaining
    // the obsolete assertion that this supported branch must refuse.
    {
        let mut b = initial(0);
        let host = first(&mut b);
        let cell = adjacent(&b, host);
        let mut body = body_for(&mut b, host);
        body["_selectTileInSnapshot"] = json!(true);
        body["_motionMode"] = json!("FLY");
        let op = compile(body).unwrap();
        let route = b.plans.len();
        assert!(b.run_list(&Ctx { source: Some(host), target: Some(host), tile: Some(cell), ..Default::default() }, &[op]));
        assert_eq!(b.level.routes[route].as_ref().unwrap().start, cell);
    }
    let mut b = initial(0);
    let host = first(&mut b);
    let mut body = body_for(&mut b, host);
    body["_spawnOffset"] = json!(0.25); // Nonzero output requires a real native stream.
    let op = compile(body).unwrap();
    // Construct the unavailable native stream explicitly; current defaults seed it.
    b.map_rng = None;
    let count = b.world.side.len();
    assert!(!b.run_list(&Ctx { source: Some(host), target: Some(host), ..Default::default() }, &[op]));
    assert_eq!(b.world.side.len(), count);
}

#[test]
fn no_end_uses_original_zero_target_then_preserves_source_end_and_bb_priority() {
    for overwrite in 0..3 {
        let mut b = initial(0);
        let host = first(&mut b);
        let cell = adjacent(&b, host);
        let t = target(&mut b, host, cell);
        let mut body = body_for(&mut b, host);
        body["_motionMode"] = json!("FLY");
        body["_noEndPosition"] = json!(true);
        let expected = match overwrite {
            0 => crate::data::Cell { row: 0, col: 0 },
            1 => {
                body["_targetTileViaBb"] = json!(true);
                body["_targetRowKey"] = json!("row"); body["_targetColKey"] = json!("col");
                cell
            },
            _ => {
                body["_useSourceEndPosition"] = json!(true);
                body["_targetTileViaBb"] = json!(true);
                body["_targetRowKey"] = json!("row"); body["_targetColKey"] = json!("col");
                b.level.routes[b.world.mover[host as usize].unwrap().plan as usize].as_ref().unwrap().end
            },
        };
        let op = if overwrite == 0 { compile(body).unwrap() } else {
            let graph = json!({"eventToActions":{"ON_BUFF_START":[body]}});
            crate::nodes::compile("g2a_no_end_fixture", &graph,
                &|key| match key { "row" => Some(cell.row as f64), "col" => Some(cell.col as f64), _ => None }, &|_| None)
                .unwrap().events[0].1[0].clone()
        };
        let route_index = b.plans.len();
        assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
        let route = b.level.routes[route_index].as_ref().unwrap();
        assert_eq!(route.end, expected);
        assert_eq!(route.motion_mode, 1);
        assert!(b.plans[route_index].as_ref().unwrap().native.is_some(), "real runtime scheduler uses native FLY Node maps");
    }
}

#[test]
fn actual_global_fly_no_end_nodes_compile_and_missing_enemy_registration_refuses() {
    let template = &crate::template::prefabs().templates["rogue_6_char_first_summon_enemy"];
    let paths = [
        "/eventToActions/ON_BUFF_START/0/_failNodes/0/_succeedNodes/0/_succeedNodes/0",
        "/eventToActions/ON_BUFF_START/0/_failNodes/0/_succeedNodes/0/_failNodes/1",
    ];
    for path in paths {
        let raw = template.pointer(path).expect("actual global node path").clone();
        assert_eq!(raw["_motionMode"], "FLY");
        assert_eq!(raw["_noEndPosition"], true);
        let op = compile(raw).expect("real FLY/NoEnd options are supported");
        let Op::RuntimeSummon(spec) = &op else { panic!("runtime route op"); };
        assert_eq!(spec.motion, 1);
        assert!(spec.no_end);
        assert_eq!(spec.key, "enemy_9012_acloon");
        let mut b = initial(0);
        let host = first(&mut b);
        // Negative Host fixture: do not replace the actual enemy key with a
        // convenient template or treat an unknown registration as success.
        b.level.summon_index.retain(|(key, _)| key != &spec.key);
        let id = b.buffs.register(BuffSpec::simple("g2a_native_global_host", SourceKind::EnemyTalent, None, vec![]));
        let pb = b.add_buff(id, host, Some(host)).unwrap();
        let count = b.world.len(); let plans = b.plans.len();
        assert!(!b.run_list(&Ctx { buff: Some(pb), source: Some(host), target: Some(host), ..Default::default() }, &[op]));
        assert_eq!(b.world.len(), count);
        assert_eq!(b.plans.len(), plans);
        assert!(b.refused.iter().any(|(_, reason)| reason.contains("enemy_9012_acloon not loaded")));
    }
}

#[test]
fn zero_extent_runtime_fly_route_executes_without_a_seeded_map_stream() {
    let data = crate::c10e_tests::data().expect("default runtime fixture gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();

    // Construct the unavailable native stream explicitly; current defaults seed it.
    b.map_rng = None;
    assert!(b.map_rng.is_none());
    let host = first(&mut b);
    let end = adjacent(&b, host);
    let t = target(&mut b, host, end);
    let mut body = body_for(&mut b, host);
    body["_motionMode"] = json!("FLY");
    body["_noEndPosition"] = json!(true);
    body["_spawnOffset"] = json!(0.0);
    let op = compile(body).unwrap();
    let before = b.world.len();
    let plans = b.plans.len();
    let rolls = b.map_rng_rolls;
    let epoch = b.node_refusal_epoch;
    let mut controller = b.rng.clone();
    assert!(b.run_list(&Ctx { source: Some(host), target: Some(t), ..Default::default() }, &[op]));
    assert_eq!(b.world.len(), before + 1);
    assert_eq!(b.plans.len(), plans + 1);
    assert_eq!(b.level.routes[plans].as_ref().unwrap().end, crate::data::Cell { row: 0, col: 0 });
    assert!(b.plans[plans].as_ref().unwrap().native.is_some());
    assert_eq!(b.map_rng_rolls, rolls + 6, "node RandomVector2 plus two Route.GetSpawnOffset calls consume two Samples each");
    assert!(b.map_rng.is_none(), "the zero identity keeps unresolved state opaque");

    assert_eq!(b.node_refusal_epoch, epoch);
    assert_eq!(b.rng.next_f64(), controller.next_f64(), "zero Map samples cannot borrow controller.randomImp");
    assert_eq!(b.world.native_cursor[before].as_ref().unwrap().locator_offset, Some(crate::steering::V2::ZERO));
    let rolls = b.map_rng_rolls;
    assert!(b.map_random_offset((0.25,0.0)).is_none(), "nonzero output still requires explicit Map opt-in");
    assert_eq!(b.map_rng_rolls, rolls);
    assert!(b.map_rng.is_none());
}
