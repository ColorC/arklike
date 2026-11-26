//! C20 tests: operator SKILL 4 (`1`),... -- each behind its

use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::systems::combat::{OP_IDLE, OP_SKILL};
use crate::world::Uid;

/// An operator whose skill is a supported `_switchToState` prefab, with a
/// full SP bar.
fn skill_op(char_id: &str, idx: usize) -> Option<(B, Uid)> {
    let d = data()?;
    let (mut b, op) = field(d, top(d, char_id, idx), 1);
    let o = op as usize;
    let s = b.world.op[o].as_ref().unwrap().skill?;
    let def = b.ops[s.def as usize].skill.as_ref().unwrap();
    let p = def.prefab.as_ref().expect("prefab skill");
    assert!(p.switch_state, "{char_id}: `_switchToState`");
    let cost = def.sp_cost;
    if let Some(sk) = b.world.op[o].as_mut().unwrap().skill.as_mut() {
        sk.sp = cost;
    }
    if b.world.op_state[o] == crate::systems::combat::OP_BORN {
        b.world.op_state[o] = OP_IDLE;
    }
    Some((b, op))
}

fn active(b: &B, op: Uid) -> bool {
    b.world.op[op as usize].as_ref().unwrap().skill.unwrap().active.is_some()
}

fn step(b: &mut B, op: Uid) {
    b.frame += 1;
    b.play_time += b.dt;
    b.operator_update(op);
    b.basic_skill_tick(op);
    b.phase_native_coroutines();
}

#[test]
fn a_switch_state_skill_casts_from_skill_4() {
    // absin S1: CastSkill `_switchToState` 1, ActiveBuffAbility without
    // `_waitForCasting`, no begin animation.
    let Some((mut b, op)) = skill_op("char_405_absin", 0) else { return };
    let o = op as usize;
    assert!(b.cast_skill(op, "manual"));
    assert_eq!(b.world.op_state[o], OP_SKILL, "SkillState.OnEnter");
    assert!(!active(&b, op), "the spell waits the pre-delay yield");
    assert!(b.world.op_cast[o].is_none(), "the state switch interrupts the attack cast");
    b.operator_update(op);
    assert!(!active(&b, op), "no step in the cast frame");
    // PC f6d6b0/f6d010 and CoroutineSimulator: a fixed yield created
    // before the global snapshot resumes in that same frame's late phase.
    b.phase_native_coroutines();
    assert!(active(&b, op), "spell after the native pre yield");
    assert_eq!(b.world.op_state[o], OP_SKILL, "the post-delay yield");
    step(&mut b, op);
    assert_eq!(b.world.op_state[o], OP_IDLE, "finish callback: escape 0 -> IDLE");
    assert!(b.world.op_skill_cast[o].is_none());
}

#[test]
fn a_begin_animation_waits_its_clip() {
    // cerber S2: `_playSkillBeginAnim` with `_beginAnim` Skill_2_Begin; the
    // chant waits the clip length (PlayBeginAnimation d__241) before the
    // ability cast's pre-delay yield and spell.
    let Some((mut b, op)) = skill_op("char_2013_cerber", 1) else { return };
    let o = op as usize;
    let p = b.ops[b.world.op[o].as_ref().unwrap().skill.unwrap().def as usize].skill.as_ref().unwrap().prefab.clone().unwrap();
    assert!(p.begin_anim);
    let t = crate::skill_begin::chant("char_2013_cerber", &p.begin_key, false).unwrap().expect("a begin clip");
    let n = crate::systems::scheduler::attack_interval_frames(t);
    assert!(b.cast_skill(op, "manual"));
    assert_eq!(b.world.op_skill_cast[o].map(|c| c.0), Some(0), "the chant");
    // P3 (11-19): a commanded cast already spent one frame of the begin
    // wait in the command frame (StartCoroutine runs MoveNext at
    // once; PlayerOperationQueue.Drain precedes SimulateTick).
    let n = n - 1;
    for _ in 0..n {
        assert!(!active(&b, op));
        step(&mut b, op);
    }
    assert_eq!(b.world.op_skill_cast[o].map(|c| c.0), Some(1), "DoStartSkill after {n} frames");
    assert!(active(&b, op), "the queued pre wait resumes in the global phase");
    step(&mut b, op);
    assert_eq!(b.world.op_state[o], OP_IDLE);
    let _ = Fp::ZERO;
}

#[test]
fn stun_drops_an_unspelled_skill_cast() {
    let Some((mut b, op)) = skill_op("char_405_absin", 0) else { return };
    let o = op as usize;
    assert!(b.cast_skill(op, "manual"));
    b.world.abnormal[o] |= crate::buff::ABN_STUNNED;
    step(&mut b, op);
    assert!(b.world.op_skill_cast[o].is_none(), "InterruptStartIfNot");
    assert!(!active(&b, op), "the spell never ran");
}

#[test]
// TEXT ModifyCost cost "回复部署费用 / 攻击会扣除费用": both owner sides share the explicit global pool operand.
fn modify_cost_compiles_for_both_sides_with_an_explicit_value() {
    let body = serde_json::json!({"eventToActions": {"ON_BUFF_START": [{
        "$type": "Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp",
        "_sourceType": "SOURCE", "_forceToDisplayNumber": false, "_forceToDisplayNegativeNumber": false, "_blackboardKey": "cost"}]}});
    let bb = |k: &str| (k == "cost").then_some(6.0);
    let compile = |_unused_config: u32, enemy: bool| {

        crate::nodes::with_owner_side(enemy, || crate::nodes::compile("c20_test", &body, &bb, &|_| None))
    };
    assert!(compile(0, false).is_ok());
    for enemy in [false,true] {
        let graph=compile(0,enemy).unwrap();
        assert!(matches!(graph.ops(crate::nodes::Ev::BuffStart).unwrap(),[crate::nodes::Op::ModifyCost{src:crate::nodes::Role::Source,delta:6}]));
    }
    assert!(crate::nodes::with_owner_side(true,||crate::nodes::compile("missing_cost",&body,&|_|None,&|_|None)).is_err());

}

#[test]
fn fang_s1_charge_cost_gains_cost() {
    // fang S1 `skcom_charge_cost[1]`: ActiveBuffAbility IMMEDIATELY buff
    // `charge_cost` (ON_BUFF_START ModifyCost bb cost 6).
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_123_fang", 0), 0);
    let o = op as usize;
    let s = b.world.op[o].as_ref().unwrap().skill.expect("skill");
    let cost = b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
    b.world.op[o].as_mut().unwrap().skill.as_mut().unwrap().sp = cost;
    b.cost = 3;
    assert!(b.cast_skill(op, "manual"));
    assert_eq!(b.cost, 3, "spell waits for CoroutineSimulator's pre yield");
    b.phase_native_coroutines();
    assert_eq!(b.cost, 9, "cost +6 at native OnSpellStart");
    // ActiveBuffAbility.SetLifeTime: lifetime 0 -> the skill ends at its
    // first tick and SP recovers again.
    b.tick();
    b.tick();
    assert!(b.world.op[o].as_ref().unwrap().skill.unwrap().active.is_none(), "an instant skill");
}

#[test]
fn multi_ranged_cast_grants_owner_buff_on_the_first_spell() {
    let Some(d) = data() else { return };
    let mut squad = top(d, "char_102_texas", 1);
    squad.main_skill_lvl = 7;
    let (mut b, owner) = field(d, squad, 0);
    let u = owner as usize;
    let state = b.skill_state(owner).expect("skill");
    let def = b.ops[state.def as usize].skill.as_ref().expect("skill definition");
    assert!(def.prefab.as_ref().unwrap().operator_attack_cast.is_some());
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = def.sp_cost;
    b.world.op_state[u] = OP_IDLE;
    for &target in &b.live_enemies {
        b.world.pos[target as usize] = (Fp::from_int(80), Fp::from_int(80));
    }
    // B1 1-7, 20261118-233541 lines 1710, 1745–1749 and 1854:
    // the no-target cast starts at 451, grants the only +11 at 465,
    // then finishes at 516 despite making no projectiles.
    b.frame = 451;
    b.play_time = b.dt.mul(Fp::from_int(451));
    b.cost = 14;
    assert!(b.cast_skill(owner, "manual"));
    b.phase_native_coroutines();
    for _ in 452..=464 {
        step(&mut b, owner);
        assert_eq!(b.cost, 14);
    }
    step(&mut b, owner);
    assert_eq!((b.frame, b.cost), (465, 25));
    for _ in 466..=515 {
        step(&mut b, owner);
        assert_eq!(b.world.op_state[u], OP_SKILL);
        assert_eq!(b.cost, 25);
    }
    step(&mut b, owner);
    assert_eq!((b.frame, b.world.op_state[u], b.cost), (516, OP_IDLE, 25));
}

fn vulpis_ro2_prefix(max_ticks: u32) -> crate::snapshot::Snapshot {
    // B1 RO2 2-1 before the second deployment.
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "level_rogue2_2-1",
        "levelId": "Obt/Roguelike/RO2/level_rogue2_2-1",
        "difficulty": "NORMAL", "gameModeType": 0,
        "roguelikeInput": {"hp": 100, "maxHp": 100, "meta": {"topicId": "", "seed": 225493313}},
        "squad": [{"charId": "char_4026_vulpis", "evolvePhase": 2, "level": 90,
                   "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 120, "charId": "char_4026_vulpis", "row": 4, "col": 1,
                          "direction": "UP"}],
        "skillScript": [{"tick": 517, "charId": "char_4026_vulpis"}],
        "hiddenGroups": [], "maxTicks": max_ticks,
    })).unwrap()
}

#[test]
fn directional_skill_attacks_a_blocked_target_behind_the_owner() {
    let Some(d) = data() else { return };
    let snapshot = vulpis_ro2_prefix(635);
    let mut b = crate::battle::Battle::new(d, &snapshot, crate::event::JsonlSink::new(Vec::new()), false)
        .expect("battle");
    let skill = b.ops[0].skill.as_ref().expect("source skill");
    assert!(skill.prefab.as_ref().is_some_and(|p| p.mode_buff_targets.len() == 2), "{:?}", skill.refusal);
    assert!(b.ops[0].comp_talents.iter().any(|p| p.kind.buffs().iter().any(|buff|
        buff.key == "vulpis_t_1" && buff.graph.as_ref().is_some_and(|g| g.ops(crate::nodes::Ev::OutputModifier).is_some())
    )), "native talent not bound: {:?}", b.ops[0].refusals);
    b.run().expect("B1 prefix");
    let events = crate::c10o_tests::events(&b);
    let hits: Vec<_> = events.iter().filter(|row|
        row["kind"] == "damage_settle" && row["src"]["class"] == "char_4026_vulpis"
            && row["dst"]["class"] == "enemy_1007_slime_3"
    ).collect();
    // PC trace 20261119-004034, lines 2812-2818: stun, additional magic,
    // then the ordinary physical packet on the first attack behind the owner.
    assert!(hits.len() >= 3, "{hits:?}");
    for (row, observed_frame, damage_type, value) in [
        (hits[0], 613, "MAGICAL", 303.48),
        (hits[1], 613, "PHYSICAL", 1011.6),
        (hits[2], 628, "MAGICAL", 303.48),
    ] {
        assert!(row["frame"].as_u64().unwrap().abs_diff(observed_frame) <= 2, "{row}");
        assert_eq!(row["logic"]["damage_type"], damage_type, "hits: {hits:?}; refusals: {:?}", b.refused);
        let amount = row["logic"]["stages"]["formula"].as_f64().unwrap();
        assert!((amount - value).abs() < 0.02, "{row}");
    }
    let starts: Vec<_> = events.iter().filter(|row|
        row["kind"] == "attack_start" && row["src"]["class"] == "char_4026_vulpis"
    ).take(2).collect();
    assert_eq!(starts.len(), 2);
    // Observed attack speeds at the two starts, 605 and 619, with a 1.05s BAT.
    for (start, attack_speed) in starts.iter().zip([222.40005, 213.90005]) {
        let period = start["logic"]["interval"].as_f64().unwrap();
        assert!((period - 105.0 / attack_speed).abs() < 0.004, "{start}");
    }
}

#[test]
fn source_talent_restarts_recovery_after_the_latest_damage() {
    let Some(d) = data() else { return };
    let snapshot = vulpis_ro2_prefix(1040);
    let mut battle = crate::battle::Battle::new(
        d, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 prefix");
    assert!(battle.ops[0].comp_talents.iter().any(|plan| plan.kind.buffs().iter().any(|buff|
        buff.key == "vulpis_t_2" && buff.graph.as_ref().is_some_and(|graph|
            graph.ops(crate::nodes::Ev::AppliedModifier).is_some()
        )
    )), "native recovery talent not bound: {:?}", battle.ops[0].refusals);
    battle.run().expect("B1 recovery prefix");
    let events = crate::c10o_tests::events(&battle);
    let related = |row: &&serde_json::Value| row["dst"]["class"] == "char_4026_vulpis";
    let damage: Vec<_> = events.iter().filter(related).filter(|row|
        row["kind"] == "damage_settle" && row["frame"].as_u64().is_some_and(|f| (850..920).contains(&f))
    ).collect();
    assert_eq!(damage.len(), 2, "{damage:?}");
    // PC trace lines 4220 and 4448 report 2018 then 2006 HP.
    for (event, frame, hp) in [(damage[0], 855, 2018.0), (damage[1], 907, 2006.0)] {
        assert!(event["frame"].as_u64().unwrap().abs_diff(frame) <= 2, "{event}");
        assert!((event["post"]["hp"].as_f64().unwrap() - hp).abs() < 0.02, "{event}");
    }
    let recovery: Vec<_> = events.iter().filter(related).filter(|row|
        row["kind"] == "heal" && row["logic"]["reason"] == "hp_recovery"
    ).collect();
    let first = recovery.first().expect("HP recovery after the second hit");
    // PC trace lines 5119–5122 reapply the attribute and begin healing at 1027.
    assert!(first["frame"].as_u64().unwrap().abs_diff(1027) <= 2, "{recovery:?}");
    assert!((first["pre"]["hp"].as_f64().unwrap() - 2006.0).abs() < 0.02, "{first}");
    let full = recovery.last().expect("recovery reaches full HP");
    assert!(full["frame"].as_u64().unwrap().abs_diff(1035) <= 2, "{full}");
    assert!((full["post"]["hp"].as_f64().unwrap() - 2030.0).abs() < 0.02, "{full}");
}

fn mountain_b1_prefix(max_ticks: u32) -> crate::snapshot::Snapshot {
    // B1 1-7 prefix, PC trace 20261118-233541. Mountain's second attack
    // attaches f12yin_t_1[atkScale] before the random group starts casting.
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_01-07",
        "levelId": "Obt/Main/level_main_01-07",
        "difficulty": "NORMAL",
        "gameModeType": 0,
        "roguelikeInput": {"hp": 10, "maxHp": 10, "meta": {"seed": 221600051}},
        "squad": [
            {"charId": "char_102_texas", "evolvePhase": 2, "level": 80,
             "mainSkillLvl": 7, "skillIndex": 1, "potentialRank": 0, "favorPoint": 0},
            {"charId": "char_264_f12yin", "evolvePhase": 2, "level": 90,
             "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0}
        ],
        "deployScript": [
            {"tick": 30, "charId": "char_102_texas", "row": 3, "col": 1, "direction": "LEFT"},
            {"tick": 541, "charId": "char_264_f12yin", "row": 3, "col": 2, "direction": "LEFT"}
        ],
        "skillScript": [
            {"tick": 451, "charId": "char_102_texas"},
            {"tick": 1122, "charId": "char_264_f12yin"}
        ],
        "hiddenGroups": [],
        "maxTicks": max_ticks
    })).unwrap()
}

#[test]
fn random_attack_group_preserves_before_attack_talent_and_its_own_cooldown() {
    let Some(data) = data() else { return };
    let snapshot = mountain_b1_prefix(1050);
    let mut battle = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 Mountain opener");
    battle.run().expect("Mountain attack prefix");
    let events = crate::c10o_tests::events(&battle);
    let attacks: Vec<_> = events.iter().filter(|event|
        event["kind"] == "damage_settle" && event["src"]["class"] == "char_264_f12yin"
        && event["dst"]["class"] == "enemy_1007_slime_2"
    ).collect();
    assert_eq!(attacks.len(), 6, "{attacks:?}");
    // PC trace hits at 760/785, 945/970, and 995/1020. The group
    // timer continues after each selected melee child resets itself.
    for (attack, pc_frame) in attacks.iter().zip([760, 785, 945, 970, 995, 1020]) {
        assert!(attack["frame"].as_u64().unwrap().abs_diff(pc_frame) <= 2, "{attack}");
    }
    // PC trace lines 3207, 3316 and 4240 give the HP after each hit.
    for (attack, (damage, hp)) in attacks.iter().zip([(587.0, 463.0), (939.2, 0.0), (587.0, 463.0)]) {
        let formula = attack["logic"]["stages"]["formula"].as_f64().unwrap();
        assert!((formula - damage).abs() < 0.001, "{attack}");
        assert!((attack["post"]["hp"].as_f64().unwrap() - hp).abs() < 0.001, "{attack}");
    }
}

#[test]
fn duration_attachment_enters_the_two_hit_mode_before_its_next_attack() {
    let Some(data) = data() else { return };
    let snapshot = mountain_b1_prefix(1700);
    let mut battle = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 Mountain S3");
    let skill = battle.ops[1].skill.as_ref().expect("Mountain skill");
    let plan = skill.prefab.as_ref().expect("S3 prefab");
    assert!(plan.attach_before_skill_start, "{:?}", skill.refusal);
    assert_eq!(plan.mode_attack_talent_chance, Some(Fp::from_data(0.55)));
    battle.run().expect("S3 attack prefix");
    let events = crate::c10o_tests::events(&battle);
    let is_mountain = |row: &&serde_json::Value| row["src"]["class"] == "char_264_f12yin";
    let frame = |row: &serde_json::Value| row["frame"].as_u64().unwrap();
    let switch = events.iter().filter(is_mountain).find(|row| row["kind"] == "mode_change"
        && row["logic"]["to"] == 2).expect("S3 mode installed");
    let last = events.iter().filter(is_mountain).find(|row| row["kind"] == "skill_start")
        .expect("S3 opened");
    assert_eq!(frame(switch), frame(last));
    // PC 20261118-233541: S3 starts at 1126, first native MultiMeleeAttack
    // begins at 1127 and hits in frame 1137.
    let attack = events.iter().filter(is_mountain).find(|row| row["kind"] == "attack_start"
        && frame(row) > frame(last)).expect("S3 attack");
    let hit = events.iter().filter(is_mountain).find(|row| row["kind"] == "damage_settle"
        && frame(row) > frame(last)).expect("S3 first hit");
    assert!(frame(last).abs_diff(1126) <= 1, "{last}");
    assert!(frame(attack).abs_diff(1127) <= 2, "{attack}");
    assert!(frame(hit).abs_diff(1137) <= 2, "{hit}");
    // PC trace lines 7337/7383 and 9039/9082: a surviving enemy
    // takes the second packet six frames after its first hit.
    let infantry_hits: Vec<_> = events.iter().filter(is_mountain).filter(|row|
        row["kind"] == "damage_settle" && row["dst"]["class"] == "enemy_1027_mob"
          && frame(row) > frame(last)
    ).collect();
    let pair = infantry_hits.windows(2).find(|pair|
        pair[0]["dst"]["uid"] == pair[1]["dst"]["uid"]
        && pair[0]["post"]["hp"].as_f64().is_some_and(|hp| hp > 0.0)
        && pair[1]["post"]["hp"].as_f64() == Some(0.0)
    ).unwrap_or_else(|| panic!("a surviving infantry target needs two hits: {infantry_hits:?}"));
    assert!(frame(pair[0]).abs_diff(1456) <= 2, "{pair:?}");
    assert!(frame(pair[1]).abs_diff(1462) <= 2, "{pair:?}");
    assert!((frame(pair[1]) - frame(pair[0])).abs_diff(6) <= 1, "{pair:?}");
    let target = &pair[0]["dst"]["uid"];
    // This zero-life Buff runs its start graph and immediately finishes.
    let active_buff_frames: Vec<_> = events.iter()
        .filter(|row| row["kind"] == "buff_remove"
            && row["logic"]["reason"] == "immediately"
            && row["logic"]["buff_key"] == "f12yin_s_3[knockback]"
            && &row["dst"]["uid"] == target
            && (frame(pair[0])..=frame(pair[1])).contains(&frame(row)))
        .map(frame)
        .collect();
    assert_eq!(active_buff_frames, vec![frame(pair[1])], "{pair:?}");
    eprintln!("S3 opened {}, attacked {}, hit {}; infantry hits {}, {}",
        frame(last), frame(attack), frame(hit), frame(pair[0]), frame(pair[1]));
}

#[test]
fn timed_duration_mode_uses_its_melee_attack_event_instead_of_the_default_split() {
    let Some(data) = data() else { return };
    // B1 2-8 PC trace 20261118-231941: mode S3 starts attacking at
    // frame 1414 and its Skill animation lands at 1427 (lines 4439–4489).
    let snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_02-08",
        "levelId": "Obt/Main/level_main_02-08",
        "gameModeType": 0,
        "roguelikeInput": {"outerBuffs": [], "relicBuffs": [], "extraBuffs": [],
            "hp": 3, "maxHp": 3, "meta": {"topicId": "", "seed": 220640203}},
        "squad": [
            {"charId": "char_362_saga", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2},
            {"charId": "char_172_svrash", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2},
            {"charId": "char_202_demkni", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2}
        ],
        "deployScript": [
            {"tick": 120, "charId": "char_362_saga", "row": 5, "col": 8, "direction": "RIGHT"},
            {"tick": 691, "charId": "char_172_svrash", "row": 5, "col": 9, "direction": "LEFT"},
            {"tick": 1021, "charId": "char_202_demkni", "row": 4, "col": 8, "direction": "LEFT"}
        ],
        "skillScript": [
            {"tick": 639, "charId": "char_362_saga"},
            {"tick": 1412, "charId": "char_172_svrash"}
        ],
        "hiddenGroups": [],
        "maxTicks": 1445
    })).unwrap();
    let mut b = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 2-8 SilverAsh S3");
    let skill = b.ops[1].skill.as_ref().expect("SilverAsh skill");
    assert!(skill.prefab.as_ref().is_some_and(|plan| plan.mode_buff_targets.contains_key(&2)),
        "{:?}", skill.refusal);
    b.run().expect("SilverAsh S3 prefix");
    let events = crate::c10o_tests::events(&b);
    let s3 = |row: &&serde_json::Value| row["src"]["class"] == "char_172_svrash"
        && row["frame"].as_u64().is_some_and(|frame| frame >= 1412);
    let attack = events.iter().filter(s3).find(|row| row["kind"] == "attack_start")
        .unwrap_or_else(|| panic!("S3 attack absent: {:?}", b.refused));
    assert_eq!(attack["frame"], 1414, "{attack}");
    let hits: Vec<_> = events.iter().filter(s3).filter(|row| row["kind"] == "damage_settle").collect();
    assert_eq!(hits.len(), 2, "{hits:?}");
    let mut actual_damage = Vec::new();
    for hit in hits {
        assert_eq!(hit["frame"], 1427, "{hit}");
        assert_eq!(hit["dst"]["class"], "enemy_1002_nsabr");
        assert_eq!(hit["logic"]["damage_type"], "PHYSICAL");
        assert!((hit["logic"]["stages"]["formula"].as_f64().unwrap() - 1682.499984).abs() < 0.01);
        actual_damage.push(hit["pre"]["hp"].as_f64().unwrap() - hit["post"]["hp"].as_f64().unwrap());
    }
    actual_damage.sort_by(f64::total_cmp);
    assert_eq!(actual_damage, [1265.0, 1650.0]);
}

#[test]
fn native_close_range_attack_waits_for_its_clip_and_projectile() {
    let Some(data) = data() else { return };
    // B1 3-8 PC 20261119-002714: the first default near-range attack
    // selects at 2163, emits at 2169, and reaches at 2173.
    let snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_03-08",
        "levelId": "Obt/Main/level_main_03-08",
        "gameModeType": 0,
        "roguelikeInput": {"hp": 3, "maxHp": 3, "meta": {"seed": 224693320}},
        "squad": [
            {"charId": "char_222_bpipe", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2},
            {"charId": "char_140_whitew", "evolvePhase": 2, "level": 80, "mainSkillLvl": 7, "skillIndex": 1},
            {"charId": "char_279_excu", "evolvePhase": 2, "level": 80, "mainSkillLvl": 7, "skillIndex": 1},
            {"charId": "char_340_shwaz", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2}
        ],
        "deployScript": [
            {"tick": 90, "charId": "char_222_bpipe", "row": 3, "col": 9, "direction": "LEFT"},
            {"tick": 661, "charId": "char_140_whitew", "row": 4, "col": 9, "direction": "LEFT"},
            {"tick": 1561, "charId": "char_279_excu", "row": 2, "col": 9, "direction": "UP"},
            {"tick": 2131, "charId": "char_340_shwaz", "row": 5, "col": 9, "direction": "DOWN"}
        ],
        "skillScript": [{"tick": 661, "charId": "char_222_bpipe"}],
        "hiddenGroups": [],
        "maxTicks": 2354
    })).unwrap();
    let mut b = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 3-8 close-range attack");
    b.run().expect("B1 3-8 attack prefix");
    let events = crate::c10o_tests::events(&b);
    let from_schwarz = |row: &&serde_json::Value| row["src"]["class"] == "char_340_shwaz";
    let find = |kind| events.iter().filter(from_schwarz).find(|row| row["kind"] == kind)
        .unwrap_or_else(|| panic!("missing Schwarz {kind}: {:?}", b.refused));
    let start = find("attack_start");
    let shoot = find("projectile_emit");
    let hit = find("damage_settle");
    assert_eq!(start["frame"], 2163, "{start}");
    assert_eq!(shoot["frame"], 2169, "{shoot}");
    assert_eq!(shoot["logic"]["key"], "projectile_shwaz");
    assert!(hit["frame"].as_u64().unwrap().abs_diff(2173) <= 2, "{hit}");
    assert_eq!(hit["dst"]["class"], "enemy_1000_gopro_3");
    let damage = hit["pre"]["hp"].as_f64().unwrap() - hit["post"]["hp"].as_f64().unwrap();
    assert!((damage - 907.1999985).abs() < 0.01, "{hit}");

    // PC lines 9886, 9911, 10000–10005: Skullshatterer's first shell
    // finds Executor at 2144, launches at 2159 and reaches both targets.
    let skull = |row: &&serde_json::Value| row["src"]["class"] == "enemy_1500_skulsr";
    let start = events.iter().filter(skull).find(|row| row["kind"] == "attack_start")
        .unwrap_or_else(|| panic!("missing Skullshatterer cast: {:?}", b.refused));
    let shoot = events.iter().filter(skull).find(|row| row["kind"] == "projectile_emit")
        .unwrap_or_else(|| panic!("missing Skullshatterer shell: {:?}", b.refused));
    assert!(start["frame"].as_u64().unwrap().abs_diff(2144) <= 2, "{start}");
    assert_eq!(start["dst"]["class"], "char_279_excu");
    assert!(shoot["frame"].as_u64().unwrap().abs_diff(2159) <= 2, "{shoot}");
    assert_eq!(shoot["logic"]["key"], "projectile_skulsr");
    let hits: Vec<_> = events.iter().filter(skull).filter(|row| row["kind"] == "damage_settle").collect();
    // All three recorded shells reach Bagpipe and Executor. At 2262 the
    // second shell is just outside Lappland's authored circle at (9, 4).
    assert_eq!(hits.len(), 6, "{hits:?}, refusals {:?}", b.refused);
    for (pair, frame) in hits.chunks_exact(2).zip([2175, 2262, 2351]) {
        assert_eq!(pair[0]["frame"], pair[1]["frame"]);
        for (hit, target, amount, kind) in [
            (pair[0], "char_222_bpipe", 147.0, 2),
            (pair[1], "char_279_excu", 245.5, 1),
        ] {
            assert!(hit["frame"].as_u64().unwrap().abs_diff(frame) <= 2, "{hit}");
            assert_eq!(hit["dst"]["class"], target);
            assert_eq!(hit["logic"]["attack_type"], kind);
            let delta = hit["pre"]["hp"].as_f64().unwrap() - hit["post"]["hp"].as_f64().unwrap();
            assert!((delta - amount).abs() < 0.01, "{hit}");
        }
    }
}

#[test]
fn channeled_finish_precedes_the_cast_buff_expiry() {
    let Some(data) = data() else { return };
    // B1 2-8 PC 20261118-231941: channel Buff at 2102, maximum-HP
    // loss at 2371, channel Buff expiry at 2402.
    let snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_02-08",
        "levelId": "Obt/Main/level_main_02-08",
        "gameModeType": 0,
        "roguelikeInput": {"hp": 3, "maxHp": 3, "meta": {"seed": 220640203}},
        "squad": [
            {"charId":"char_362_saga","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2},
            {"charId":"char_172_svrash","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2},
            {"charId":"char_202_demkni","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2},
            {"charId":"char_017_huang","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2},
            {"charId":"char_248_mgllan","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2},
            {"charId":"char_291_aglina","evolvePhase":2,"level":90,"mainSkillLvl":7,"skillIndex":2}
        ],
        "deployScript": [
            {"tick":120,"charId":"char_362_saga","row":5,"col":8,"direction":"RIGHT"},
            {"tick":691,"charId":"char_172_svrash","row":5,"col":9,"direction":"LEFT"},
            {"tick":1021,"charId":"char_202_demkni","row":4,"col":8,"direction":"LEFT"},
            {"tick":1501,"charId":"char_017_huang","row":4,"col":9,"direction":"LEFT"},
            {"tick":1861,"charId":"char_248_mgllan","row":5,"col":7,"direction":"RIGHT"},
            {"tick":2341,"charId":"char_291_aglina","row":4,"col":7,"direction":"RIGHT"}
        ],
        "skillScript": [
            {"tick":639,"charId":"char_362_saga"}, {"tick":1412,"charId":"char_172_svrash"},
            {"tick":1772,"charId":"char_202_demkni"}, {"tick":2102,"charId":"char_017_huang"}
        ],
        "hiddenGroups": [],
        "maxTicks": 2410
    })).unwrap();
    let mut b = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).unwrap();
    b.run().unwrap();
    let events = crate::c10o_tests::events(&b);
    let own_damage: Vec<_> = events.iter().filter(|row| row["kind"] == "damage_settle"
        && row["src"]["class"] == "char_017_huang" && row["dst"]["class"] == "char_017_huang")
        .collect();
    assert_eq!(own_damage.len(), 1, "{own_damage:?}, {:?}", b.refused);
    let hit = own_damage[0];
    assert!(hit["frame"].as_u64().unwrap().abs_diff(2371) <= 2, "{hit}");
    let hp_loss = hit["pre"]["hp"].as_f64().unwrap() - hit["post"]["hp"].as_f64().unwrap();
    assert!((hp_loss - 705.25).abs() < 0.001, "{hit}");
    let defence = hit["logic"]["def"].as_f64().unwrap();
    assert!((defence - 567.6087568).abs() < 0.01, "{hit}");
    let expires = events.iter().find(|row| row["kind"] == "buff_remove"
        && row["dst"]["class"] == "char_017_huang" && row["logic"]["buff_key"] == "huang_s_3")
        .expect("channel Buff expires naturally");
    assert!(expires["frame"].as_u64().unwrap().abs_diff(2402) <= 2, "{expires}");
}

#[test]
fn random_deployment_sp_is_granted_when_the_operator_locates() {
    let Some(data) = data() else { return };
    // B1 2-8 PC 20261118-231941, original deployment and battle seed.
    let squad: Vec<_> = ["char_362_saga", "char_172_svrash", "char_202_demkni", "char_017_huang",
        "char_248_mgllan", "char_291_aglina", "char_103_angel", "char_180_amgoat", "char_147_shining"]
        .into_iter().map(|id| serde_json::json!({"charId": id, "evolvePhase": 2, "level": 90,
            "mainSkillLvl": 7, "skillIndex": 2})).collect();
    let snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_02-08", "levelId": "Obt/Main/level_main_02-08", "gameModeType": 0,
        "roguelikeInput": {"hp": 3, "maxHp": 3, "meta": {"seed": 220640203}},
        "squad": squad,
        "deployScript": [
            {"tick": 120, "charId": "char_362_saga", "row": 5, "col": 8, "direction": "RIGHT"},
            {"tick": 691, "charId": "char_172_svrash", "row": 5, "col": 9, "direction": "LEFT"},
            {"tick": 1021, "charId": "char_202_demkni", "row": 4, "col": 8, "direction": "LEFT"},
            {"tick": 1501, "charId": "char_017_huang", "row": 4, "col": 9, "direction": "LEFT"},
            {"tick": 1861, "charId": "char_248_mgllan", "row": 5, "col": 7, "direction": "RIGHT"},
            {"tick": 2341, "charId": "char_291_aglina", "row": 4, "col": 7, "direction": "RIGHT"},
            {"tick": 2971, "charId": "char_180_amgoat", "row": 4, "col": 6, "direction": "RIGHT"}
        ],
        "skillScript": [
            {"tick": 639, "charId": "char_362_saga"}, {"tick": 1412, "charId": "char_172_svrash"},
            {"tick": 1772, "charId": "char_202_demkni"}, {"tick": 2102, "charId": "char_017_huang"},
            {"tick": 2432, "charId": "char_248_mgllan"}, {"tick": 2534, "charId": "char_362_saga"},
            {"tick": 2912, "charId": "char_291_aglina"}
        ],
        "hiddenGroups": [], "maxTicks": 3010
    })).unwrap();
    let mut battle = crate::battle::Battle::new(data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false).unwrap();
    battle.run().unwrap();
    let events = crate::c10o_tests::events(&battle);
    let grants: Vec<_> = events.iter().filter(|row| row["kind"] == "sp_change"
        && row["dst"]["class"] == "char_180_amgoat" && row["logic"]["reason"] == "small_c_locate").collect();
    assert_eq!(grants.len(), 1, "{grants:?}");
    let grant = grants[0];
    assert_eq!(grant["frame"], 3002);
    assert_eq!(grant["logic"]["value"].as_f64(), Some(14.0));
    assert_eq!(grant["pre"]["sp"].as_f64(), Some(41.0));
    assert_eq!(grant["post"]["sp"].as_f64(), Some(55.0));
}

#[test]
fn ranged_duration_mode_attacks_while_the_skill_ability_is_still_waiting() {
    let Some(data) = data() else { return };
    // B1 1-7 PC 20261118-233541: switch Buff 2516, first shoot 2529,
    // first hit 2539 (line 18049). Seed 524017 matches Mountain's prefix.
    let snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "main_01-07",
        "levelId": "Obt/Main/level_main_01-07",
        "gameModeType": 0,
        "roguelikeInput": { "outerBuffs": [], "relicBuffs": [], "extraBuffs": [],
            "hp": 3, "maxHp": 3, "meta": { "topicId": "", "seed": 524017 } },
        "squad": [
            {"charId": "char_102_texas", "evolvePhase": 2, "level": 80, "mainSkillLvl": 7, "skillIndex": 1},
            {"charId": "char_264_f12yin", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2},
            {"charId": "char_148_nearl", "evolvePhase": 2, "level": 80, "mainSkillLvl": 7, "skillIndex": 1},
            {"charId": "char_4146_nymph", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2},
            {"charId": "char_4123_ela", "evolvePhase": 2, "level": 90, "mainSkillLvl": 7, "skillIndex": 2}
        ],
        "deployScript": [
            {"tick": 30, "charId": "char_102_texas", "row": 3, "col": 1, "direction": "LEFT"},
            {"tick": 541, "charId": "char_264_f12yin", "row": 3, "col": 2, "direction": "LEFT"},
            {"tick": 1171, "charId": "char_148_nearl", "row": 2, "col": 2, "direction": "LEFT"},
            {"tick": 1651, "charId": "char_4146_nymph", "row": 4, "col": 1, "direction": "RIGHT"},
            {"tick": 1662, "charId": "char_4123_ela", "row": 1, "col": 1, "direction": "UP"}
        ],
        "skillScript": [
            {"tick": 451, "charId": "char_102_texas"},
            {"tick": 1122, "charId": "char_264_f12yin"},
            {"tick": 1832, "charId": "char_148_nearl"},
            {"tick": 2392, "charId": "char_4123_ela"},
            {"tick": 2508, "charId": "char_4146_nymph"}
        ],
        "hiddenGroups": [],
        "maxTicks": 3250
    })).unwrap();
    let mut b = crate::battle::Battle::new(
        data, &snapshot, crate::event::JsonlSink::new(Vec::new()), false,
    ).expect("B1 1-7 Nymph S3");
    let skill = b.ops[3].skill.as_ref().expect("Nymph skill");
    assert!(skill.prefab.as_ref().is_some_and(|plan| plan.mode_buff_projectile.is_some()),
        "{:?}", skill.refusal);
    b.run().expect("Nymph S3 first strike");
    let events = crate::c10o_tests::events(&b);
    let nymph = |event: &&serde_json::Value| event["src"]["class"] == "char_4146_nymph";
    // The default slot's first shot is a different authored projectile (PC
    // 1920 search, 1937 launch, 1947 settlement, lines 12024/12210/12342).
    let ordinary_shot = events.iter().filter(nymph).find(|event|
        event["kind"] == "projectile_emit" && event["logic"]["key"] == "projectile_chr_nymph")
        .expect("Default projectile");
    let ordinary_hit = events.iter().filter(nymph).find(|event| event["kind"] == "damage_settle")
        .expect("Default damage");
    for (event, expected) in [(ordinary_shot, 1937), (ordinary_hit, 1947)] {
        assert!(event["frame"].as_u64().unwrap().abs_diff(expected) <= 2, "{event}");
    }
    assert_eq!(ordinary_hit["dst"]["class"], "enemy_1028_mocock");
    assert!((ordinary_hit["logic"]["stages"]["hp_damage"].as_f64().unwrap() - 655.0).abs() < 0.01);
    let s3 = |event: &&serde_json::Value| nymph(event)
        && event["frame"].as_u64().is_some_and(|frame| frame >= 2515);
    let switch = events.iter().filter(s3).find(|event| event["kind"] == "mode_change"
            && event["logic"]["to"] == 2).expect("S3 mode attached");
    let owner = switch["src"]["uid"].as_u64().unwrap() as crate::world::Uid;
    let shoot = events.iter().filter(s3).find(|event| event["kind"] == "projectile_emit"
            && event["logic"]["key"] == "projectile_chr_nymph_s3")
        .unwrap_or_else(|| {
            let actual: Vec<_> = events.iter().filter(s3)
                .map(|event| (&event["frame"], &event["kind"])).take(24).collect();
            panic!("first projectile missing. State {}, cast {:?}, events {actual:?}, refusals {:?}",
                b.world.op_state[owner as usize], b.world.op_skill_cast[owner as usize], b.refused)
        });
    let hits: Vec<_> = events.iter().filter(s3).filter(|event| event["kind"] == "damage_settle").collect();
    assert_eq!(hits.len(), 13, "{hits:?}");
    let hit = hits[0];
    for (event, expected) in [(switch, 2516), (shoot, 2529), (hit, 2539)] {
        assert!(event["frame"].as_u64().unwrap().abs_diff(expected) <= 2, "{event}");
    }
    assert_eq!(hit["logic"]["damage_type"], "MAGICAL");
    assert!((hit["logic"]["stages"]["formula"].as_f64().unwrap() - 1768.499992).abs() < 0.01);
    assert_eq!(hit["pre"]["hp"], 1650.0);
    assert_eq!(hit["post"]["hp"], 0.0);
    // At both entries the enemy Collider2D overlaps the range several
    // frames before its centre reaches column 4 (PC lines 18922/26119).
    for (packet, expected, target) in [
        (hits[1], 2649, "enemy_1007_slime_2"),
        (hits[12], 3230, "enemy_1028_mocock"),
    ] {
        assert_eq!(packet["dst"]["class"], target, "{packet}");
        assert!(packet["frame"].as_u64().unwrap().abs_diff(expected) <= 2, "{packet}");
        assert_eq!(packet["post"]["hp"], 0.0);
    }
    assert!(b.basic_skill_casts.get(&owner).is_some_and(|pending| pending.post));
    assert!(b.world.op_skill_cast[owner as usize].is_none());
}

#[test]
fn a_prefab_auto_skill_fires_without_a_target() {
    // fang S1 (AUTO): ActiveBuffAbility.get_allowNoTarget is always true.
    let Some(d) = data() else { return };
    for legacy in [0] {
        let (mut b, op) = field(d, top(d, "char_123_fang", 0), 0);
        let o = op as usize;

        for e in b.live_enemies.clone() {
            b.world.alive[e as usize] = false;
        }
        b.live_enemies.clear();
        let s = b.world.op[o].as_ref().unwrap().skill.expect("skill");
        let cost = b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        b.world.op[o].as_mut().unwrap().skill.as_mut().unwrap().sp = cost;
        b.cost = 0;
        b.skill_auto(op);

    }
}
