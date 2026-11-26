//! T07a block 3: Nodes.CreateBuffToUnitInCurrentMapLayer.Execute
//! makes it not an interpreter kind again.

use crate::component::TargetFilter;
use crate::nodes::{Ev, Op, Role};
use crate::systems::nodes::Ctx;
use serde_json::json;

fn buff_json(key: &str) -> serde_json::Value {
    json!({"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [],
                          "abnormalComboImmunes": [], "attributeModifiers": []},
           "buffKey": key, "loadFromDB": false, "templateKey": "empty", "disableOverride": false,
           "overrideKey": null, "overrideType": "DEFAULT", "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false,
           "clearAllStackCntWhenTimeUp": false, "maxValidStackCnt": -1, "independentCharacterSource": false,
           "lifeTimeType": "INFINITY", "durationKey": null, "lifeTime": 0.0, "triggerLifeType": "IMMEDIATELY",
           "triggerCnt": 0, "triggerInterval": -1.0, "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0,
           "priority": -1, "blackboard": [], "enableInitDirectionFromSource": false})
}

fn body(target_side: &str) -> serde_json::Value {
    json!({"eventToActions": {"ON_BUFF_START": [{
        "$type": "Torappu.Battle.Action.Nodes+CreateBuffToUnitInCurrentMapLayer, Assembly-CSharp",
        "_source": "BUFF_OWNER",
        "_targetOptions": {"targetSide": target_side, "targetMotion": "ALL", "targetCategory": "DEFAULT",
            "enableAdvancedOptions": false, "ignoreTargetFree": false, "ignoreAllyTargetFree": false,
            "ignoreHealFree": false, "ignoreMotionMode": false, "ignoreTargetSide": false,
            "excludeSomeAbnormalFlags": false, "containSomeAbnormalFlags": false,
            "excludeAbnormalFlag": "STUNNED", "containAbnormalFlag": "STUNNED", "purposeMask": "NONE",
            "professionMask": "NONE", "checkUnitType": false, "unitTypeMask": "NONE",
            "onlyIgnoreSomeOfTargetFreeCase": false, "abnormalFlag": "STUNNED", "abnormalCombo": "SLEEPING"},
        "_buff": buff_json("t07a_layer_marker")}]}})
}

fn compile(acts: &serde_json::Value) -> Result<crate::nodes::Graph, String> {
    crate::nodes::with_owner_side(true, || crate::nodes::compile("t07a_layer", acts, &|_| None, &|_| None))
}

#[test]
fn the_node_compiles_behind_its_bit() {
    let g = compile(&body("ALLY")).expect("compile");
    assert!(matches!(&g.ops(Ev::BuffStart).unwrap()[0], Op::CreateBuffLayer { source: Role::BuffOwner, .. }));
    // A side mask other than ALLY / ENEMY keeps refusing.
    assert!(compile(&body("SELF")).unwrap_err().contains("targetSide"));
    {
        }
    assert!(compile(&body("ALLY")).is_ok(), "the guard restores the switch");

}

fn child() -> crate::nodes::ChildBuff {
    let cb = crate::component::bind_buff(
        &crate::prefab::PrefabBuff { key: "t07a_layer_marker".into(), life_type: 2, max_stack: 1, max_valid_stack: -1,
            override_on_event_priority: Some(true), on_event_priority: Some(json!(0)), ..Default::default() },
        &|_| None, true, true).expect("bind").expect("not IMMEDIATELY");
    crate::nodes::ChildBuff(std::sync::Arc::new(cb))
}

fn filter(same_side: bool) -> TargetFilter {
    TargetFilter { same_side, side_any: false, motion: 3, category: 1, tf: false, atf: false, selective: None }
}

#[test]
fn it_buffs_every_unit_on_the_sources_layer_with_the_action_target_as_source() {
    let Some((mut b, e)) = crate::c21_tests::battle_with_enemy() else { return };
    let parent_spec = b.buffs.register(crate::buff::BuffSpec::simple(
        "t07a_layer_parent", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    let parent = b.add_buff(parent_spec, e, Some(e)).expect("parent buff");
    let child = child();
    let begin = b.buffs.insts.len();
    let cx = Ctx { buff: Some(parent), source: Some(e), target: Some(e), ..Default::default() };
    assert!(b.run_list(&cx, &[Op::CreateBuffLayer {
        source: Role::BuffOwner, buffs: [Ok(child.clone()), Ok(child)], filter: filter(true) }]),
        "refused: {:?}", b.refused);
    let added: Vec<_> = b.buffs.insts[begin..].iter().map(|i| (i.owner, i.source)).collect();
    let mut expect: Vec<_> = b.live_enemies.clone();
    expect.sort_unstable();
    assert_eq!(added.iter().map(|x| x.0).collect::<Vec<_>>(), expect,
        "every same-side (ALLY relative to the enemy source) unit on the layer");
    assert!(added.iter().all(|x| x.1 == Some(e)), "source = the node's action target");
}

#[test]
fn a_missing_snapshot_source_is_false_and_an_empty_selection_returns_true() {
    let Some((mut b, e)) = crate::c21_tests::battle_with_enemy() else { return };
    let parent_spec = b.buffs.register(crate::buff::BuffSpec::simple(
        "t07a_layer_parent2", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    let parent = b.add_buff(parent_spec, e, Some(e)).expect("parent buff");
    let child = child();
    let begin = b.buffs.insts.len();
    // Execute bails when the snapshot's source (param_4+0x10) is null.
    let cx = Ctx { buff: Some(parent), source: None, target: Some(e), ..Default::default() };
    assert!(!b.run_list(&cx, &[Op::CreateBuffLayer {
        source: Role::BuffOwner, buffs: [Ok(child.clone()), Ok(child.clone())], filter: filter(true) }]));
    assert_eq!(b.buffs.insts.len(), begin, "no buff on a null snapshot source");
    // An ENEMY-relative selection from the enemy sees no unit: the loop ends
    // and the node still returns true (the enumeration's own return).
    let cx = Ctx { buff: Some(parent), source: Some(e), target: Some(e), ..Default::default() };
    assert!(b.run_list(&cx, &[Op::CreateBuffLayer {
        source: Role::BuffOwner, buffs: [Ok(child.clone()), Ok(child)], filter: filter(false) }]));
}
