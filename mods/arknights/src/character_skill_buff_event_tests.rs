use crate::{
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::NullSink,
    fp::Fp,
    nodes::{Ev, Op},
};
use serde_json::{json, Value};
use std::sync::Arc;

fn compile(body: &Value) -> Result<crate::nodes::Graph, String> {
    crate::nodes::with_owner_side(false, || {
        crate::nodes::compile("character_skill_event_probe", body, &|_| None, &|_| None)
    })
}

#[test]
fn original_xdice_passive_skill_finish_keeps_actual_avalanche_action() {
    let source = &crate::predefined_assets::doc()["entities"]["trap_265_xdice1"];
    let raw = source["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["class"] == "PassiveBuffAbility")
        .flat_map(|c| c["fields"]["_buffs"].as_array().into_iter().flatten())
        .find(|b| b["templateKey"] == "trap_xdice1_p")
        .expect("original passive BuffData");
    let raw = crate::prefab::buff_of(raw);
    let bound = crate::component::bind_buff(&raw, &|_| None, false, true)
        .unwrap()
        .unwrap();
    let graph = bound.graph.as_ref().expect("original passive graph");
    let Some([Op::Act46(action)]) = graph.ops(Ev::SkillFinish) else {
        panic!("original ON_SKILL_FINISH action was not compiled");
    };
    assert_eq!(action.target_type, "BUFF_OWNER");
    assert!(matches!(
        action.kind,
        crate::act46_environment::ActionKind::Trigger
    ));
}

fn modify_sp(value: i64) -> Value {
    json!({
        "$type":"Torappu.Battle.Action.Nodes+ModifySp, Assembly-CSharp",
        "_targetType":"BUFF_OWNER", "_modifyByRatio":false,
        "_modifyRatio":0.0, "_modifyByRatioBasedOnCurSP":false,
        "_modifyBySpCost":false, "_dontCheckSpType":true, "_spMask":"ALL",
        "_forceFlag":true, "_dontShowSpUI":false, "_modifyValue":value,
        "_spString":"", "_isMinis":false, "_customModifierKey":""
    })
}

#[test]
fn shared_character_skill_callbacks_run_non_environment_nodes_and_flush_finished_buff() {
    let mut snapshot = crate::c13_tests::basic();
    let order = snapshot
        .deploy_script
        .iter()
        .find(|o| o.char_id == "char_123_fang")
        .unwrap()
        .clone();
    snapshot.squad.retain(|c| c.char_id == "char_123_fang");
    snapshot.deploy_script.clear();
    let mut battle = Battle::new(
        crate::c10e_tests::data().unwrap(),
        &snapshot,
        NullSink,
        true,
    )
    .unwrap();
    let cost = battle.card_cost(0);
    let uid = battle
        .try_deploy_squad_unit(
            0,
            crate::data::Cell {
                row: order.row,
                col: order.col,
            },
            order.direction,
            cost,
        )
        .unwrap();
    assert!(battle.refused.is_empty(), "{:?}", battle.refused);
    let graph = Arc::new(compile(&json!({"eventToActions": {
        "ON_SKILL_START":[modify_sp(1)],
        "ON_SKILL_FINISH":[modify_sp(2), {"$type":"Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack":false}]
    }})).unwrap());
    battle.graph_ev_mask |= graph.ev_mask();
    let mut spec = BuffSpec::simple(
        "shared_character_skill_events",
        SourceKind::Talent,
        None,
        vec![],
    );
    spec.native_ability_events_empty = true;
    spec.trigger_actions_known_empty = true;
    spec.graph = Some(graph);
    let spec = battle.buffs.register(spec);
    let buff = battle.add_buff(spec, uid, Some(uid)).unwrap();
    let initial = battle.skill_state(uid).unwrap().sp;
    battle.env_skill_event(uid, true);
    assert_eq!(battle.skill_state(uid).unwrap().sp, initial + Fp::ONE);
    assert!(!battle.buffs.insts[buff as usize].finished);
    battle.env_skill_event(uid, false);
    assert_eq!(
        battle.skill_state(uid).unwrap().sp,
        initial + Fp::from_int(3)
    );
    assert!(battle.buffs.insts[buff as usize].finished);
    assert!(!battle.buffs.by_owner[uid as usize].contains(&buff));
    assert!(!battle.buffs.pending_finishes.contains_key(&buff));
    assert!(battle.refused.is_empty(), "{:?}", battle.refused);
}

#[test]
fn unhosted_ability_readers_refuse_at_the_node_in_nested_skill_actions_only() {
    let family = json!({"$type":"Torappu.Battle.Action.Nodes+FilterAbilityFamily, Assembly-CSharp", "_familyGroupMask":"SKILL"});
    for node in [
        family.clone(),
        json!({"$type":"Torappu.Battle.Action.Nodes+FilterByAbilityFinishReason, Assembly-CSharp", "_finishReason":"NORMAL_EXIT", "_useBuffAbility":false}),
    ] {
        let body = json!({"eventToActions":{"ON_SKILL_FINISH":[{
            "$type":"Torappu.Battle.Action.Nodes+IfElse, Assembly-CSharp",
            "_conditionNode":{"$type":"Torappu.Battle.Action.Nodes+AlwaysNext, Assembly-CSharp"},
            "_succeedNodes":[node], "_failNodes":null
        }]}});
        let error = compile(&body).unwrap_err();
        assert!(error.contains("Character skill callback"), "{error}");
        assert!(error.contains("snapshot Host not installed"), "{error}");
    }
    // An actual SkillData getter remains a concrete unsupported node; relaxing
    // the event gate must not manufacture SkillData or return fake success.
    let error = compile(&json!({"eventToActions":{"ON_SKILL_START":[{
        "$type":"Torappu.Battle.Action.Nodes+CheckCharacterSkillType, Assembly-CSharp",
        "_targetType":"BUFF_OWNER", "_skillType":"MANUAL"
    }]}}))
    .unwrap_err();
    assert!(error.contains("CheckCharacterSkillType"), "{error}");
    // A failed skill callback bind cannot poison an ordinary Buff Ability
    // event or its pre-existing runtime context contract.
    assert!(compile(&json!({"eventToActions":{"ON_BUFF_START":[family]}})).is_ok());
    let ordinary_finish = json!({"eventToActions":{"ON_ABILITY_FINISH":[{
        "$type":"Torappu.Battle.Action.Nodes+FilterByAbilityFinishReason, Assembly-CSharp",
        "_finishReason":"NORMAL_EXIT", "_useBuffAbility":false
    }]}});
    assert!(crate::nodes::with_owner_side(true, || {
        crate::nodes::compile(
            "ordinary_ability_finish_probe",
            &ordinary_finish,
            &|_| None,
            &|_| None,
        )
    })
    .is_ok());
    assert!(!crate::nodes::current_cx().character_skill_callback);
}
