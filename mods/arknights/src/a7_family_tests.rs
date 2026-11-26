//! A7 (one simple level, every operator skill and enemy): targeted tests of
//! the families the sweep (scripts/m1_a7_sweep.py) found, on ro2_b_8.
use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::snapshot::Snapshot;
use serde_json::{json, Value};

pub(crate) fn snap(squad: Value, deploys: Value, max_ticks: u32) -> Snapshot {
    serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro2_b_8", "levelId": "Obt/Roguelike/RO2/level_rogue2_b-8",
        "difficulty": "NORMAL", "roguelikeInput": {"shield": 0, "hp": 999, "maxHp": 999, "meta": {"zoneType": 0, "topicId": "rogue_2", "seed": 1}},
        "squad": squad, "deployScript": deploys, "maxTicks": max_ticks
    })).unwrap()
}

pub(crate) fn op(id: &str, skill: usize) -> Value {
    let c = &crate::c10e_tests::data().unwrap().character_table[id];
    let phase = c["phases"].as_array().unwrap().len() - 1;
    json!({"charId": id, "evolvePhase": phase, "level": c["phases"][phase]["maxLevel"], "mainSkillLvl": if phase == 2 {10} else {7},
           "skillIndex": skill, "potentialRank": 0, "favorPoint": 0, "currentEquip": null})
}

fn run_one(id: &str, skill: usize, ticks: u32) -> Battle<NullSink> {
    let s = snap(json!([op(id, skill)]), json!([{"tick": 0, "charId": id, "row": 6, "col": 8, "direction": "LEFT"}]), ticks);
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    b.run().unwrap_or_else(|e| panic!("{id}: {e}"));
    b
}

#[test]
// TeamSideEnemy.get_sideTypeIndex / TeamSideEnemyGiantBoss
// return m_teamSide, which _SetSideData ( /, from Init
// ) sets from the spawn options' `unharmful`: 0 if unharmful else 1.
// ArkDexEnemy.get_sideTypeIndex returns 1.
fn team_side_enemy_takes_its_side_from_unharmful() {
    use crate::enemy_side::native_enemy_side_for_spawn as side;
    use crate::event::Side;
    assert_eq!(side("enemy_15001_dqsmwa", false), Ok(Some(Side::Enemy)));
    assert_eq!(side("enemy_15001_dqsmwa", true), Ok(Some(Side::Ally)));
    assert_eq!(side("enemy_15068_dqsui", true), Ok(Some(Side::Ally)), "TeamSideEnemyGiantBoss");
}

#[test]
// RallyPoint.ctor -> Trap.ctor; PropLikeStaticBlockToken.ctor
//  -> Token.ctor; both come out of BattleFactory.CreateToken.
// Before: "Unit Unity RallyPoint successful factory source not established".
fn rally_point_token_owners_run() {
    // Before: run returned the strict creation error.
    let b = run_one("char_427_vigil", 0, 6000);
    let tokens = (0..b.world.len()).filter(|&u| b.world.op[u].as_ref().is_some_and(|o| b.ops[o.template as usize].char_id.starts_with("token_"))).count();
    assert!(tokens > 0, "char_427_vigil: no token was created");
    // RallyPoint derives from Trap, PropLikeStaticBlockToken from Token
    // (BObject validity, recycle delay, character-like node filters).
    for (id, skill) in [("char_249_mlyss", 1), ("char_1042_phatm2", 2)] {
        let b = run_one(id, skill, 6000);
        let r: Vec<&String> = b.refused.iter().map(|(_, d)| d).filter(|d| d.contains("RallyPoint") || d.contains("PropLike")).collect();
        assert!(r.is_empty(), "{id}: {r:?}");
    }
}

#[test]
// char_225_haak talent 1 is haak_t_1 (RandomCreateBuff over haak_t_atk /
// sluggish / stun / heal on every attack) -- no `prob` key; it used to be
// read as the prob-gated ProcRandom plan and panicked on `prob`.
fn haak_random_talent_runs_and_rolls() {
    let b = run_one("char_225_haak", 0, 20000);
    let haak = (0..b.world.len()).find(|&u| b.world.op[u].as_ref().is_some_and(|o| b.ops[o.template as usize].char_id == "char_225_haak")).unwrap() as crate::world::Uid;
    let keys: std::collections::BTreeSet<String> = b.buffs.insts.iter().filter(|x| x.source == Some(haak))
        .map(|x| b.buffs.specs[x.spec as usize].key.clone()).collect();
    assert!(keys.iter().any(|k| k.contains("sluggish")) && keys.iter().any(|k| k.contains("stun")), "haak_t_1 outcomes on targets: {keys:?}");
}

#[test]
// A covered template the prefab extract left body-less binds from the
// original body (data/template_body_fallback.json) instead of refusing
// "template X: body not embedded" (sweep: 44 enemies, e.g. enemy_10004_trdiam
// enemy_trdiam_drop, enemy_mukfub_finish_rage, dragon_fire[damage]).
fn covered_body_less_templates_bind_from_the_original_body() {
    let mut bound = 0;
    for key in ["enemy_trdiam_drop", "enemy_mukfub_finish_rage", "dragon_fire[damage]", "enemy_cjstel_fly", "enemy_mubrut_switch_back"] {
        let ti = crate::prefab::template_info(key).unwrap_or_else(|| panic!("{key}: no template info"));
        assert!(ti.body.is_none() && crate::prefab::fallback_body(key).is_some(), "{key}");
        let pb = crate::nodes::prefab_buff_of_template_json(&json!({"buffKey": key, "templateKey": key, "lifeTimeType": "INFINITY"})).unwrap();
        let r = crate::component::bind_buff(&pb, &|_| None, true, true);
        if let Err(e) = &r { assert!(!e.contains("body not embedded"), "{key}: {e}"); }
        bound += r.is_ok() as usize;
    }
    assert!(bound > 0, "no covered template bound");
}

#[test]
// ModifyEnemySpUIFlag only writes the HUD flag (Enemy.ModifySpUIFlag
//  -> m_showSpUIFlag): a template made of it binds (sweep: 14
// enemies, e.g. xb2animal_show_sp).
fn sp_ui_flag_template_binds() {
    let pb = crate::nodes::prefab_buff_of_template_json(&json!({"buffKey": "xb2animal_show_sp", "templateKey": "xb2animal_show_sp", "lifeTimeType": "INFINITY"})).unwrap();
    crate::component::bind_buff(&pb, &|_| None, true, true).unwrap();
}

#[test]
// AbilitySelectableGroup inputs for every operator group
// (scripts/m1_operator_selectable_groups.py); the self-tile tag/buff
// SelectorTrigger of dagda / flamtl picks the counter attack while the
// owner holds the trigger buff. Before: "operator selectable config source
// missing" (6 skills).
fn selectable_tag_buff_groups_run() {
    for (id, skill) in [("char_157_dagda", 0), ("char_420_flamtl", 0)] {
        let b = run_one(id, skill, 6000);
        let r: Vec<&String> = b.refused.iter().map(|(_, d)| d).filter(|d| d.contains("selectable")).collect();
        assert!(r.is_empty(), "{id}: {r:?}");
    }
}

#[test]
// BasicSkill._PlayBeginAnimation waits the owner's PlayAnimation length,
// SpineAnimator.PlayAnimation  = clip time / (speed * state
// speed). Before: "animator speed 2" refusals (sophia, asbest, absin s2;
// cuttle, huang, slchan, rope, snsant).
fn skill_begin_length_divides_by_the_animator_speed() {
    let f = |id: &str, key: &str| crate::skill_begin::chant(id, key, false).unwrap().unwrap().to_f64();
    assert!((f("char_265_sophia", "Skill_Begin") - 0.5).abs() < 1e-3);
    assert!((f("char_017_huang", "Skill_2_Begin") - 0.8).abs() < 1e-3);
}

#[test]
// BlockedOrAdvancedSelector `_limitedMaxTargetNumToBlockedCnt`
// (DoFindTargets -> BattleUtil.LimitMaxNumToBlockCnt )
// caps the selection at the owner's block count. Before: refused "requires
// its count-limit Host" (huang / savage / varkis s1).
fn block_count_limited_selector_runs() {
    for id in ["char_017_huang", "char_230_savage", "char_4166_varkis"] {
        let b = run_one(id, 0, 6000);
        let r: Vec<&String> = b.refused.iter().map(|(_, d)| d).filter(|d| d.contains("count-limit")).collect();
        assert!(r.is_empty(), "{id}: {r:?}");
    }
}

#[test]
// GridPositionRange.CheckTargetIn: owner.gridPosition + offset,
// unrotated; the owner-tile offset is hosted. Before: "range missing"
// (xb2bullb / xb2crabb / xb2ostrch..., 10 enemies).
fn owner_tile_grid_position_range_compiles() {
    // The compact prefab drops _gridPositions; the extracted table keeps it.
    let g = crate::selector_runtime::grid_position_range("enemy_7088_xb2bullb/Modes/Default/Body/Attack/Selector").unwrap();
    assert_eq!(g.cells, vec![(0, 0)]);
    let (b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    let mut t = b.level.enemies[0].clone();
    t.prefab = "enemy_7088_xb2bullb".into();
    t.talent_bb.clear();
    let plan = crate::component::compile(&t, &|_| false);
    assert!(!plan.refused.iter().any(|r| r.contains("GridPositionRange")), "{:?}", plan.refused);
}

#[test]
// SeparateMoveController ( / ) is a MoveController with a
// separation term; EnemyTraceEnemyAbility  pursues the selector's
// target on the trace route lifecycle. Before: "no root MoveController" and
// "EnemyTraceEnemyAbility (EnemyTraceEnemyAbility)" (89 team-side enemies).
fn team_side_trace_and_separation_bind() {
    let key = "enemy_15001_dqsmwa";
    let p = crate::prefab::get().enemy(key).unwrap();
    assert!(matches!(p.move_controller(key), Some(Ok(_))));
    let s = p.separation(key).unwrap();
    assert_eq!((s.factor, s.radius, s.ticker.period), (1000.0, 0.3, 3));
    use crate::steering::V2;
    let me = V2 { x: 1.0, y: 1.0 };
    // One neighbour 0.1 to the right: pushed left with the full factor; a
    // neighbour outside the radius does not count.
    let f = s.force(me, [V2 { x: 1.1, y: 1.0 }, V2 { x: 1.5, y: 1.0 }].into_iter());
    assert!((f.x + 1000.0).abs() < 1e-3 && f.y.abs() < 1e-3, "{f:?}");
    let (b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    // dqwing: the compact prefab drops the trace fields; the extracted
    // table (scripts/m1_enemy_trace_enemy_fields.py) restores them.
    for key in [key, "enemy_15002_dqwing"] {
        let mut t = b.level.enemies[0].clone();
        t.prefab = key.into();
        t.talent_bb.clear();
        let plan = crate::component::compile(&t, &|_| false);
        assert!(!plan.refused.iter().any(|r| r.contains("EnemyTraceEnemyAbility")), "{key}: {:?}", plan.refused);
        let trace = plan.abilities.iter().find(|a| a.class == "EnemyTraceEnemyAbility").unwrap();
        assert_eq!(trace.selector.as_ref().unwrap().side, 2, "{key}: authored _targetSide");
    }
}

// A7 group 3: UberAnimationEffectEmitter.OnCastStart replaces the
// playing clip per cast (_loopType 0 cycles from variant 0, 1 random).
#[test]
fn uber_animation_variants_are_hosted() {
    let rec = crate::attack_timing::lookup("char_4088_hodrer", "S2", "Attack").expect("hodrer S2 record");
    assert!(rec.refused.is_none(), "{:?}", rec.refused);
    let u = rec.uber.as_ref().expect("uber variants");
    assert_eq!((u.loop_type, u.recs.len()), (1, 2));
    for r in &u.recs {
        crate::attack_timing::compile(Some(r), false).expect("variant timing compiles");
    }
    let cycle = crate::attack_timing::UberRec { loop_type: 0, recs: u.recs.clone() };
    assert_eq!([cycle.next(None, |_| 9), cycle.next(Some(0), |_| 9), cycle.next(Some(1), |_| 9)], [0, 1, 0]);
    for (unit, mode) in [("char_2027_wang", "Default"), ("char_394_hadiya", "Default")] {
        assert!(crate::attack_timing::lookup(unit, mode, "Attack").unwrap().refused.is_none(), "{unit}");
    }
}

// A7 group 3: TraceTargetAbility / SimpleTraceTargetAbility fields restored
// from the extracted trace table (the compact prefab drops _searchCoolDown).
#[test]
fn trace_target_fields_restored() {
    let (b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    for key in ["enemy_1420_lrmm", "enemy_10055_cjgost"] {
        let mut t = b.level.enemies[0].clone();
        t.prefab = key.into();
        t.talent_bb.clear();
        let plan = crate::component::compile(&t, &|_| false);
        assert!(!plan.refused.iter().any(|r| r.contains("trace search cooldown missing")), "{key}: {:?}", plan.refused);
    }
}

// A7 group 4: restored EnergyBuff / ParallelGroup fields, DamageViaAttr
// _applyWay NONE, record-only nodes.
#[test]
fn group4_enemy_families_bind() {
    let (b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata");
    for (key, gone) in [
        ("enemy_1358_esheld", "EnergyBuffAbility selector/non-overload"),
        ("enemy_1338_bhrjst", "AbilityParallelGroup _abilities missing"),
        ("enemy_2125_dylnpp", "_applyWay \"NONE\""),
        ("enemy_4035_mufbsa", "CoopRecordDefenceBossStatus"),
        ("enemy_1205_sfpin", "casting animated attack clip missing"),
        ("enemy_1293_duswrd", "scaling clip missing"),
        ("enemy_1543_cstlrs", "target channel clip missing"),
    ] {
        let mut t = b.level.enemies[0].clone();
        t.prefab = key.into();
        t.talent_bb.clear();
        let plan = crate::component::compile(&t, &|_| false);
        assert!(!plan.refused.iter().any(|r| r.contains(gone)), "{key}: {:?}", plan.refused);
    }
}

// A7 census (ignored): per template, the node kinds that keep it off the
// interpreter (`nodes::covers`), written to $A7_UNCOVERED_OUT.
#[test]
#[ignore]
fn a7_uncovered_template_kinds() {
    let Ok(out) = std::env::var("A7_UNCOVERED_OUT") else { return };
    let mut rows = std::collections::BTreeMap::new();
    for (key, t) in &crate::prefab::get().templates {
        let open: Vec<&str> = t.kinds.iter().map(String::as_str)
            .filter(|k| !crate::component::is_pure_node(k) && !crate::component::is_inert_node(k)
                && !crate::nodes::covers(&[k.to_string()]))
            .collect();
        if !open.is_empty() { rows.insert(key.clone(), open); }
    }
    std::fs::write(out, serde_json::to_string(&rows).unwrap()).unwrap();
}

// A7 group 5: Nodes.TriggerBuff compiles to the context-Buff trigger.
#[test]
fn trigger_buff_node_compiles() {
    let v: serde_json::Value = serde_json::from_str(r#"[{"$type":"Torappu.Battle.Action.Nodes+TriggerBuff, Assembly-CSharp","_force":true,"_triggerDerivedBuffs":false}]"#).unwrap();
    let ops = crate::nodes::compile_list(&v, &|_| None, &|_| None).expect("TriggerBuff");
    assert!(matches!(ops.as_slice(), [crate::nodes::Op::TriggerBuff { force: true, derived: false }]));
    assert!(crate::nodes::covers(&["TriggerBuff".to_string()]));
}

/// P3 D11: an operator whose attack animation ends before its cooldown is
/// ready starts the next attack one frame after the cooldown reaches zero
/// (AttackState.OnTick reads it before the ability loop counts it
/// down; the loop skips the casting ability in its first frame). PC rule-spec
/// deterministic evidence P3 traces 20261116-183454 (main_02-01, seed
/// 30752265): Cardigan 1.2 s attacks every 37 frames (hits 731, 768,...,
/// 1138), Ansel 2.85 s heals every 87 (681, 768,..., 1986).
#[test]
fn d11_attack_cycle_waits_one_frame_after_the_cast_ends() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"topicId": "", "seed": 30752265}},
        "squad": [
            {"charId": "char_209_ardign", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0},
            {"charId": "char_212_ansel", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [
            {"tick": 181, "charId": "char_209_ardign", "row": 3, "col": 8, "direction": "LEFT"},
            {"tick": 631, "charId": "char_212_ansel", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 2400
    })).unwrap();
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut starts: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
    while b.outcome.is_none() && b.frame < 2100 {
        b.tick();
        for &o in &b.live_ops {
            let u = o as usize;
            let (Some(a), Some(op)) = (b.world.attack[u], b.world.op[u].as_ref()) else { continue };
            if b.op_attack_start_frame.get(u).copied().flatten() == Some(b.frame) && a.timer.remaining == a.timer.period {
                starts.entry(b.ops[op.template as usize].char_id.clone()).or_default().push(b.frame);
            }
        }
    }
    for (ch, want) in [("char_209_ardign", 37u32), ("char_212_ansel", 87)] {
        let f = &starts[ch];
        let gaps: Vec<u32> = f.windows(2).map(|w| w[1] - w[0]).filter(|&g| g < want + 20).collect();
        assert!(gaps.len() >= 8, "{ch}: too few back-to-back attacks {f:?}");
        assert!(gaps.iter().all(|&g| g == want), "{ch}: gaps {gaps:?}");
    }
}

/// P3 D9: one cast-to-strike wait for enemies and operators
/// (scheduler::cast_pre_delay_wait). Without `_waitForAttackEvent` it is
/// AsyncUtil.WaitForFixedSeconds(FP): max(1, RoundToInt(pre / dt))
/// frames stepped from the frame after the cast; with it, ceil(pre / dt)
/// whole frames to the attack event.
#[test]
fn d9_cast_wait_follows_the_attack_event_flag() {
    use crate::fp::Fp;
    let dt = crate::battle::FIXED_DELTA_TIME;
    let wait = |s: f64, e: bool| crate::systems::scheduler::cast_pre_delay_wait(Fp::from_data(s), dt, e);
    assert_eq!(wait(0.6, false), dt.mul(Fp::from_int(19)));
    assert_eq!(wait(0.001, false), dt.mul(Fp::from_int(2)));
    assert_eq!(wait(0.5, false), dt.mul(Fp::from_int(16)));
    assert_eq!(wait(0.455, true), dt.mul(Fp::from_int(14)));
    assert_eq!(wait(0.6000000238418579, true), dt.mul(Fp::from_int(19)));
    assert_eq!(wait(0.001, true), dt);
}

/// P3 D9 on device: PC tb10 (20261116-175624, main_02-01) fang at (3,8)
/// LEFT from tick 91. Her attack waits for the clip's OnAttack event
/// (0.4333 s x scale, between 13.5 and 14 frames): the first two strikes
/// land on 515 and 547 (RoundToInt + 1 would give 516 / 548).
#[test]
fn d9_fang_strikes_on_the_device_frames() {
    let s: crate::snapshot::Snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": 1}},
        "squad": [{"charId": "char_123_fang", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 91, "charId": "char_123_fang", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(), &s, crate::event::NullSink, false,
        crate::battle::BattleOpts::default()).unwrap();
    let mut hits = Vec::new();
    let mut hp: Vec<f64> = Vec::new();
    while b.frame < 560 && hits.len() < 2 {
        b.tick();
        let now: Vec<f64> = (0..b.world.len()).map(|u| if b.world.enemy[u].is_some() && b.world.alive[u] { b.world.hp[u].to_f64() } else { -1.0 }).collect();
        if (0..now.len().min(hp.len())).any(|u| now[u] >= 0.0 && hp[u] >= 0.0 && now[u] < hp[u])
            || (0..hp.len().min(now.len())).any(|u| hp[u] > 0.0 && now[u] < 0.0) { hits.push(b.frame); }
        hp = now;
    }
    assert_eq!(hits, vec![515, 547]);
}
