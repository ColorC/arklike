
use crate::branch_runtime::{BranchOp, BranchRuntime};

use crate::level_branch_trigger::{catalog, Controller, Input, Plan, Settings};
use serde_json::json;

fn input(id: Option<&str>, is_loop: bool) -> Input {
    Input { prefab: "fixture".into(), path: "fixture/Trigger".into(), path_id: 7, component_ordinal: 1,
        settings: Settings { enabled: 1, is_loop: i32::from(is_loop), branch_id: id.map(str::to_owned) } }
}
fn plan(id: &str, is_loop: bool) -> Plan {
    let mut plan = Plan::new(&input(Some(id), is_loop)).unwrap();
    plan.set_data(Some(&json!([]))).unwrap(); plan
}

#[test]
fn original_inputs_keep_zero_false_explicit_string_and_component_identity() {
    let c = catalog();
    assert_eq!(c.schema, "ak_game.level-branch-triggers.v1");
    assert_eq!(c.records.len(), 16);
    let consumers = c.source["consumers"].as_array().unwrap();
    assert_eq!(consumers.len(), 16);
    assert_eq!(consumers.iter().filter(|c| c["class"] == "EnemySkill").count(), 15);
    assert_eq!(consumers.iter().filter(|c| c["class"] == "GroupTrigger").count(), 1);
    assert_eq!(c.records.iter().filter(|r| r.settings.is_loop == 1).count(), 4);
    assert_eq!(c.records.iter().filter(|r| r.settings.branch_id.as_deref().is_some_and(|s| !s.is_empty())).count(), 1);
    let named = c.records.iter().find(|r| r.settings.branch_id.as_deref() == Some("branch_snflwr")).unwrap();
    assert!(named.path_id > 0);
    assert!(c.records.iter().all(|r| r.settings.enabled == 1));
    let mut raw = json!({"m_Enabled":1,"_isLoop":0,"_branchId":null});
    assert!(serde_json::from_value::<Settings>(raw.clone()).unwrap().branch_id.is_none());
    raw.as_object_mut().unwrap().remove("_branchId");
    assert!(serde_json::from_value::<Settings>(raw).is_err(), "missing source is not explicit native null");
    let mut bad = input(Some("x"), false); bad.settings.is_loop = 2;
    assert!(Plan::new(&bad).is_err());
}

#[test]
fn set_data_uses_first_nonempty_string_then_serialized_default_and_preserves_errors() {
    let mut p = Plan::new(&input(Some("authored"), false)).unwrap();
    assert_eq!(p.branch_id, None);
    p.set_data(Some(&json!([
        {"key":"branch_id","valueStr":null}, {"key":"branch_id","valueStr":""},
        {"key":"branch_id","valueStr":"first"}, {"key":"branch_id","valueStr":"last"}
    ]))).unwrap();
    assert_eq!(p.branch_id.as_deref(), Some("first"));
    assert!(p.set_data(None).is_err());
    assert_eq!(p.branch_id.as_deref(), Some("first"), "failed SetData does not write m_branchId");
    assert!(p.set_data(Some(&json!(null))).is_err());
    assert_eq!(p.branch_id.as_deref(), Some("first"));
    assert!(p.set_data(Some(&json!([{"key":"branch_id"}]))).is_err());
    assert!(p.set_data(Some(&json!([{"key":"BRANCH_ID","valueStr":"x"}]))).is_err(), "culture-dependent comparison is not guessed");
    p.set_data(Some(&json!([{"key":"branch_id","valueStr":""}]))).unwrap();
    assert_eq!(p.branch_id.as_deref(), Some("authored"));
    p.set_data(Some(&json!([]))).unwrap();
    assert_eq!(p.branch_id.as_deref(), Some("authored"));
}

#[test]
fn controller_absence_scheduler_null_and_null_dictionary_key_are_distinct() {
    let p = Plan::new(&input(None, false)).unwrap();
    assert_eq!(p.ready(Controller::Absent), Ok(false));
    assert!(p.ready(Controller::Present(None)).unwrap_err().contains("scheduler missing"));
    assert!(p.ready(Controller::Present(Some(&BranchRuntime::default()))).unwrap_err().contains("null branch"));
    assert_eq!(p.target(), None);
    assert_eq!(p.search(Controller::Absent, true), Ok(false));
    assert_eq!(p.check_target_in(Controller::Absent, Some(99)), Ok(false));
}

#[test]
fn branch_queries_ignore_summon_permission_and_do_not_wait_for_phase_jobs_or_advance() {
    let (mut b, _) = crate::c21_tests::battle_with_enemy().unwrap();
    b.branch_runtime = BranchRuntime::new(&json!({"x":{"phases":[{"preDelay":10.0,"actions":[]}]}}), &json!([]), &[]).unwrap();
    let once = plan("x", false); let looping = plan("x", true);
    b.branch_runtime.set_allow_summon_spawn_enemy(false);
    for force in [false,true] {
        assert_eq!(once.search(Controller::Present(Some(&b.branch_runtime)), force), Ok(true));
        assert_eq!(once.check_target_in(Controller::Present(Some(&b.branch_runtime)), None), Ok(true));
        assert!(b.branch_runtime.has_next("x"), "readiness does not move the cursor");
    }
    b.branch_runtime.set_allow_summon_spawn_enemy(true);
    assert!(b.move_next_level_branch(&BranchOp { id:"x".into(), is_loop:false, max_valid_enemy_count:-1 }));
    assert!(b.branch_runtime.has_pending(), "ordinary existing Scheduler job is still pending");
    assert_eq!(once.ready(Controller::Present(Some(&b.branch_runtime))), Ok(false));
    assert_eq!(looping.ready(Controller::Present(Some(&b.branch_runtime))), Ok(true));
    assert!(b.branch_runtime.has_pending(), "loop readiness is not phase-job completion");
}

#[test]
fn missing_empty_and_empty_name_branches_follow_the_original_dictionary_query() {
    let r = BranchRuntime::new(&json!({"empty":{"phases":[]}, "":{"phases":[{}]}}), &json!([]), &[]).unwrap();
    for looped in [false,true] {
        assert_eq!(plan("missing", looped).ready(Controller::Present(Some(&r))), Ok(false));
        assert_eq!(plan("empty", looped).ready(Controller::Present(Some(&r))), Ok(false));
        assert_eq!(plan("", looped).ready(Controller::Present(Some(&r))), Ok(true));
    }
    let mut disabled = input(Some(""), false); disabled.settings.enabled = 0;
    let mut p = Plan::new(&disabled).unwrap(); p.set_data(Some(&json!([]))).unwrap();
    assert_eq!(p.ready(Controller::Present(Some(&r))), Ok(true), "getter does not read m_Enabled");
}

#[test]
fn actual_enemy_skill_binding_retains_original_branch_plan_without_inventing_casts() {
    let mut count = 0;
    for objects in crate::enemy_skill_objects::catalog().enemies.values() {
        for object in objects {
            let Some(reference) = object.settings.trigger.as_ref().filter(|r| r.reference.ends_with("#LevelBranchTrigger")) else { continue };
            let rows = [json!({"prefabKey":object.skill_key,"initCooldown":0.0,
                "blackboard":[{"key":"branch_id","valueStr":"bound_branch"}]})];
            let bound = crate::enemy_skill_objects::bind(std::slice::from_ref(object), &rows).unwrap();
            let plan = bound[0].branch_trigger.as_ref().unwrap().as_ref().unwrap();
            let input = catalog().records.iter().find(|r| format!("{}#LevelBranchTrigger",r.path) == reference.reference).unwrap();
            assert_eq!(plan.path_id, input.path_id);
            assert_eq!(plan.branch_id.as_deref(), Some("bound_branch"));
            assert!(bound[0].implementation_index.is_none());
            count += 1;
        }
    }
    assert_eq!(count, 15, "all direct EnemySkill references; GroupTrigger child remains a separate host");
    }

#[test]
fn null_trigger_unbound_rows_and_missing_original_references_do_not_become_always() {
    let mut object = crate::enemy_skill_objects::catalog().enemies.values().flatten()
        .find(|o| o.settings.trigger.as_ref().is_some_and(|r| r.reference.ends_with("#LevelBranchTrigger"))).unwrap().clone();
    assert!(crate::enemy_skill_objects::bind(&[object.clone()], &[]).unwrap()[0].branch_trigger.is_none());
    let rows = [json!({"prefabKey":object.skill_key,"initCooldown":0.0,"blackboard":[]})];
    object.settings.trigger = Some(crate::enemy_skill_objects::ObjectRef { reference:"missing#LevelBranchTrigger".into() });
    assert!(crate::enemy_skill_objects::bind(&[object.clone()], &rows).unwrap()[0].branch_trigger.as_ref().unwrap().is_err());
    object.settings.trigger = None;
    assert!(crate::enemy_skill_objects::bind(&[object], &rows).unwrap()[0].branch_trigger.is_none());
}

#[test]
fn assign_data_skips_explicit_null_blackboard_but_missing_input_is_not_null() {
    // EnemySkill.AssignData L104-117 is the caller's null guard;
    // LevelBranchTrigger.SetData L40-48 itself requires nonnull.
    let original = catalog().records.iter().find(|r| r.settings.branch_id.as_deref() == Some("branch_snflwr")).unwrap();
    let reference = format!("{}#LevelBranchTrigger", original.path);
    let null = crate::level_branch_trigger::bind_reference(&reference, Some(&json!(null))).unwrap();
    assert_eq!(null.branch_id, None, "skipped SetData must not install serialized _branchId");
    let empty = crate::level_branch_trigger::bind_reference(&reference, Some(&json!([]))).unwrap();
    assert_eq!(empty.branch_id.as_deref(), Some("branch_snflwr"));
    assert!(crate::level_branch_trigger::bind_reference(&reference, None).unwrap_err().contains("blackboard missing"));
    let runtime = BranchRuntime::new(&json!({"branch_snflwr":{"phases":[{}]}}), &json!([]), &[]).unwrap();
    assert!(null.ready(Controller::Present(Some(&runtime))).is_err());
    assert_eq!(empty.ready(Controller::Present(Some(&runtime))), Ok(true));

    let object = crate::enemy_skill_objects::catalog().enemies.values().flatten()
        .find(|o| o.settings.trigger.as_ref().is_some_and(|r| r.reference == reference)).unwrap();
    for (board, expected) in [(json!(null), None), (json!([]), Some("branch_snflwr"))] {
        let rows = [json!({"prefabKey":object.skill_key,"initCooldown":0.0,"blackboard":board})];
        let bound = crate::enemy_skill_objects::bind(std::slice::from_ref(object), &rows).unwrap();
        assert_eq!(bound[0].branch_trigger.as_ref().unwrap().as_ref().unwrap().branch_id.as_deref(), expected);
        assert!(bound[0].implementation_index.is_none());
    }
    let rows = [json!({"prefabKey":object.skill_key,"initCooldown":0.0})];
    let bound = crate::enemy_skill_objects::bind(std::slice::from_ref(object), &rows).unwrap();
    assert!(bound[0].branch_trigger.as_ref().unwrap().as_ref().unwrap_err().contains("blackboard missing"));
}

#[test]
fn production_level_preserves_unbound_branch_objects_and_active_hosts_remain_refused() {
    let data = crate::c10e_tests::data().expect("production gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_b-8", "rogue_2");
    let battle = crate::battle::Battle::new_with(data, &snap, crate::event::NullSink, false, Default::default()).unwrap();
    let flsnip = battle.level.enemies.iter().find(|e| e.prefab == "enemy_2006_flsnip").unwrap();
    let summon = flsnip.skill_objects.iter().find(|o| o.object.skill_key == "SummonBallis").unwrap();
    assert!(summon.row_index.is_none() && summon.branch_trigger.is_none() && summon.implementation_index.is_none(),
        "this level supplies CriticalHit only; do not invent SummonBallis data to consume the trigger");
    assert!(catalog().records.iter().any(|r| format!("{}#LevelBranchTrigger",r.path) == summon.object.settings.trigger.as_ref().unwrap().reference));
    // Find an actual current roguelike ESkillData consumer, not a fabricated row.
    let active = crate::c10e_tests::template(|e| e.skill_objects.iter().any(|o| o.branch_trigger.is_some())).expect("bound branch-trigger consumer");
    for object in active.skill_objects.iter().filter(|o| o.branch_trigger.is_some()) {
        let p = object.branch_trigger.as_ref().unwrap().as_ref().expect("native branch input");
        assert!(p.branch_id.is_some());
        assert!(object.implementation_index.is_none());
        assert!(object.refusal.as_ref().unwrap().contains("LevelBranchTrigger_cast_host"));
        assert!(active.skill_refused.iter().any(|e| e.contains("LevelBranchTrigger_cast_host")));
    }
}
