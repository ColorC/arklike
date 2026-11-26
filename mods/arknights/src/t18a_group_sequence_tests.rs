use crate::{attack_group as group, enemy_sm, fp::Fp};
use serde_json::json;

#[test]
fn cached_range_controls_sequence_instead_of_array_length() {
    // /619: four children, cached range two, Reset index zero.
    let mut index = 0;
    let picks: Vec<_> = (0..6).map(|_| group::sequential_next(&mut index, 2, 4).unwrap()).collect();
    assert_eq!(picks, [1, 0, 1, 0, 1, 0]);
    assert_eq!(group::sequential_next(&mut index, 1, 4), Ok(0));
    assert_eq!(group::reset_range_num(Some(2.9), 4), Ok(2));
    assert_eq!(group::reset_range_num(Some(100.0), 4), Ok(4));
    assert_eq!(group::reset_range_num(None, 4), Ok(4));
}

#[test]
fn signed_sequence_keeps_native_negative_zero_and_overflow_branches() {
    // ARM SDIV/MSUB, not a positive-only RNG interval rule.
    let mut index = 0;
    assert_eq!(group::reset_range_num(Some(-1.5), 4), Ok(-1));
    assert_eq!(group::sequential_next(&mut index, -2, 4), Ok(1));
    assert_eq!(group::sequential_next(&mut index, -2, 4), Ok(0));
    index = i32::MAX;
    assert_eq!(group::sequential_next(&mut index, 2, 4), Ok(0));
    index = i32::MAX;
    assert!(group::sequential_next(&mut index, 3, 4).is_err());
    assert_eq!(index, -2, "store occurs before unsigned array bounds check");
    index = i32::MAX;
    assert_eq!(group::sequential_next(&mut index, -1, 4), Ok(0));
    index = 0;
    assert_eq!(group::sequential_next(&mut index, 0, 3), Ok(1));
    assert_eq!(group::sequential_next(&mut index, 0, 3), Ok(2));
    assert!(group::sequential_next(&mut index, 0, 3).is_err());
    assert_eq!(index, 3);
    assert!(group::sequential_next(&mut index, 2, 0).is_err());
    assert_eq!(index, 3, "empty array exits before updating loop state");
}

#[test]
fn explicit_or_unknown_operator_range_inputs_never_certify_the_default() {
    let character = json!({"skills":[{"skillId":"example"}],"talents":[]});
    let mut skills = json!({"example":{"levels":[{"blackboard":[]}]}});
    assert!(group::default_range_input_known(&character, &skills, None));
    skills["example"]["levels"][0]["blackboard"] = json!([{"key":"attack@random_range_num","value":1}]);
    assert!(!group::default_range_input_known(&character, &skills, None));
    assert!(!group::default_range_input_known(&character, &json!({}), None));
    assert!(!group::default_range_input_known(&character, &json!({"example":{}}), None));
    assert!(!group::default_range_input_known(&json!({}), &skills, None));
    let talent = json!({"skills":[],"talents":[{"candidates":[{"blackboard":[{"key":"attack@RANDOM_RANGE_NUM","value":-2}]}]}]});
    assert!(!group::default_range_input_known(&talent, &json!({}), None));
    let data = crate::c10o_tests::data().expect("task gamedata");
    let mut selected = data.operator(&crate::c10o_tests::top(data,"char_102_texas",0)).unwrap().skill.unwrap();
    let empty = json!({"skills":[]});
    assert!(group::default_range_input_known(&empty, &json!({}), Some(&selected)));
    selected.original_blackboard.insert("attack@random_range_num".into(), 1.0);
    assert!(!group::default_range_input_known(&empty, &json!({}), Some(&selected)), "rune-modified compiled keys are also actual inputs");
}

#[test]
fn sequential_dispatch_precedes_all_random_only_options() {
    let raw = enemy_sm::data()["enemy_6010_boxing"][1].as_ref().unwrap().combat.as_ref().unwrap();
    assert_eq!(enemy_sm::group_of(raw).unwrap().selection, enemy_sm::GroupSelection::Sequential);
    let mut raw = raw.clone();
    let options = &mut raw.group.as_mut().unwrap().options;
    for name in ["_isConfigurableProb", "_diffFromLastOneIfNotFirst", "_selectAllAtLeastOnce"] {
        options.insert(name.into(), json!(1));
    }
    assert_eq!(enemy_sm::group_of(Box::leak(Box::new(raw.clone()))).unwrap().selection, enemy_sm::GroupSelection::Sequential);
    raw.group.as_mut().unwrap().options.insert("_selectMethod".into(), json!(0));
    assert!(enemy_sm::group_of(Box::leak(Box::new(raw.clone()))).unwrap_err().contains("_isConfigurableProb"));
    raw.group.as_mut().unwrap().options.insert("_selectMethod".into(), json!(2));
    assert!(enemy_sm::group_of(Box::leak(Box::new(raw))).unwrap_err().contains("_selectMethod"));
}

fn boxing_field() -> (crate::c10o_tests::B, u32, u32) {
    let data = crate::c10o_tests::data().expect("task gamedata");
    let (mut b, op) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_102_texas", 0), 1);
    let e = b.live_enemies[0]; let u = e as usize;
    let ti = b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[ti].prefab = "enemy_6010_boxing".into();
    b.sm_modes[ti] = enemy_sm::modes_of("enemy_6010_boxing");
    // Explicit native ShowTime mode input; the fixture does not pretend to
    // execute the unrelated boss transformation/talents.
    let mode = b.world.comp[u].as_mut().expect("mode source");
    mode.mode = 1; mode.mode_present = true; mode.mode_known = true;
    b.world.esm[u] = enemy_sm::EnemySm::default();
    b.world.blocked_by[u] = Some(op);
    b.world.attack[u].as_mut().unwrap().timer.period = Fp::from_int(3);
    b.sink.out.clear();
    (b, op, e)
}

fn finish(b: &mut crate::c10o_tests::B, e: u32) {
    for _ in 0..200 {
        b.enemy_fsm_update(e);
        b.phase_native_coroutines(); // P3 D14: the strike resumes in the coroutine phase
        if b.world.esm[e as usize].casting == 0 { return; }
    }
    panic!("selected child did not finish");
}

#[test]
fn default_enemy_sequence_casts_real_children_without_rng_and_preserves_callback() {
    let (mut b, op, e) = boxing_field(); let u = e as usize;
    let rolls = b.rng_rolls; let hp = b.world.hp[op as usize];
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert_eq!(b.world.esm[u].groups[1].loop_index, 1);
    assert_eq!(b.world.esm[u].groups[1].current, Some(1));
    assert_eq!(b.world.esm[u].casting, enemy_sm::COMBAT);
    assert_eq!(b.rng_rolls, rolls);
    finish(&mut b, e);
    assert!(b.world.hp[op as usize] < hp, "actual selected child delivers damage");
    assert_eq!(b.world.esm[u].groups[1].loop_index, 1, "finish does not reset the sequence");
    assert_eq!(b.world.esm[u].groups[1].cooldowns, [Fp::ZERO; enemy_sm::MAX_GROUP_CHILDREN]);
    b.world.esm[u].combat_cd = Fp::ZERO;
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert_eq!(b.world.esm[u].groups[1].current, Some(0));
    assert_eq!(b.world.esm[u].groups[1].loop_index, 0);
    assert_eq!(b.rng_rolls, rolls);
}

#[test]
fn failed_child_readiness_advances_once_without_trying_a_ready_sibling() {
    let (mut b, op, e) = boxing_field(); let u = e as usize;
    b.enemy_fsm_update(e); finish(&mut b, e);
    let hp = b.world.hp[op as usize]; let rolls = b.rng_rolls;
    b.world.esm[u].groups[1].cooldowns[0] = Fp::from_int(10);
    b.world.esm[u].combat_cd = Fp::ZERO;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].loop_index, 0);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.esm[u].combat_cd, Fp::ZERO);
    assert_eq!(b.world.hp[op as usize], hp);
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].current, Some(1));
    assert_eq!(b.rng_rolls, rolls);
}

#[test]
fn cached_negative_sequence_range_and_reattachment_use_native_reset() {
    let (mut b, _, e) = boxing_field(); let u = e as usize;
    b.enemy_fsm_update(e); finish(&mut b, e);
    b.world.esm[u].groups[1].random_range_num = Some(-2);
    b.world.esm[u].combat_cd = Fp::ZERO;
    let rolls = b.rng_rolls;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].current, Some(0));
    assert_eq!(b.rng_rolls, rolls);
    b.enemy_group_detach(e);
    assert_eq!(b.world.esm[u].groups[1].loop_index, 0);
    b.world.esm[u].state = enemy_sm::MOVE;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].random_range_num, Some(2));
    assert_eq!(b.world.esm[u].groups[1].current, Some(1));
    assert_eq!(b.rng_rolls, rolls);
}

#[test]
fn operator_sequence_uses_the_shared_method_and_resets_on_mode_reattach() {
    let data = crate::c10o_tests::data().expect("task gamedata");
    let (mut b, op) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_2024_chyue", 0), 1);
    let u = op as usize; let enemy = b.live_enemies[0];
    b.world.blocked_by[enemy as usize] = Some(op);
    b.world.op_state[u] = crate::systems::combat::OP_ATTACK;
    b.world.op_cast[u] = None;
    b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::ZERO;
    let rolls = b.rng_rolls;
    // A fresh find-target window (SelectorTrigger ticker, P3 D2/D7).
    b.op_search_next.clear();
    b.operator_update(op);
    assert_eq!(b.attack_group_pick[&(op, "Default/Attack".into())].1, 1);
    assert!(b.world.op_cast[u].is_some(), "ordinary chosen child really starts");
    assert_eq!(b.rng_rolls, rolls);
    b.comp_switch_mode(op, u8::MAX, "source_group_reset_invalid_mode_test");
    assert_eq!(b.attack_group_pick[&(op, "Default/Attack".into())].1, 1, "ignored invalid mode does not reattach/reset");
    b.comp_switch_mode(op, 1, "source_group_reset_test");
    assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 1);
    assert!(!b.attack_group_pick.keys().any(|(owner, _)| *owner == op));
    b.comp_switch_mode(op, 0, "source_group_reset_test");
    b.world.op_state[u] = crate::systems::combat::OP_ATTACK;
    b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::ZERO;
    b.op_search_next.clear();
    b.operator_update(op);
    assert_eq!(b.attack_group_pick[&(op, "Default/Attack".into())].1, 1);
    assert_eq!(b.rng_rolls, rolls);
}
