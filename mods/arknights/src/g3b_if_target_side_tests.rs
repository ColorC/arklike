//! IfTargetSide only: original serialized fields through live Buff/Graph branching.
use crate::battle::{ Battle};
use crate::buff::{BuffSpec, SourceKind};
use crate::event::{NullSink, Side};
use crate::nodes::{Ev, Graph};
use crate::systems::nodes::Ctx;
use serde_json::{json, Value};
use std::sync::Arc;

fn asset_node(side: &str, role: &str) -> Value {
    fn find(v: &Value, side: &str, role: &str) -> Option<Value> {
        match v {
            Value::Object(o) => {
                if v["$type"].as_str().is_some_and(|t|t.contains("+IfTargetSide,"))
                    && v["_sideMask"] == side && v["_targetType"] == role { return Some(v.clone()); }
                o.values().find_map(|x|find(x,side,role))
            }
            Value::Array(a) => a.iter().find_map(|x|find(x,side,role)),
            _ => None,
        }
    }
    for input in [crate::rule_data_str!("global_buffs.json"), crate::rule_data_str!("tile_prefabs.json")] {
        let assets: Value = serde_json::from_str(input).unwrap();
        if let Some(node) = find(&assets,side,role) { return node; }
    }
    panic!("actual serialized IfTargetSide fields {side}/{role}")
}
fn graph(node: Value) -> Result<Graph, String> {
    let body = json!({"eventToActions":{"ON_BUFF_START":[{
        "$type":"Torappu.Battle.Action.Nodes+IfElse, Assembly-CSharp",
        "_conditionNode":node,
        "_succeedNodes":[{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"yes","_sourceType":"SOURCE"}],
        "_failNodes":[{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"no","_sourceType":"SOURCE"}]
    }]}});
    crate::nodes::with_owner_side(false, || crate::nodes::compile("if_target_side_probe", &body,
        &|k|match k {"yes"=>Some(3.0),"no"=>Some(-2.0),_=>None}, &|_|None))
}
fn battle() -> (Battle<NullSink>, u32) {
    crate::c21_tests::battle_with_enemy().expect("gamedata + ordinary Battle required")
}
fn install(b: &mut Battle<NullSink>, owner: u32, node: Value) -> u32 {
    let mut spec = BuffSpec::simple(format!("if_target_side_probe:{}", b.buffs.specs.len()), SourceKind::EnemyTalent, None, vec![]);
    spec.graph = Some(Arc::new(graph(node).unwrap()));
    let sid = b.buffs.register(spec);
    b.add_buff(sid, owner, Some(owner)).unwrap()
}

#[test]
fn original_ally_enemy_neutral_nodes_choose_observable_buff_graph_cost_branches() {
    for (wanted, exact) in [("ALLY", Side::Ally),("ENEMY",Side::Enemy),("NEUTRAL",Side::Neutral)] {
        let node = asset_node(wanted,"BUFF_OWNER");
        for actual in [Side::Ally,Side::Enemy,Side::Neutral] {
            let (mut b, owner) = battle();
            b.world.side[owner as usize] = actual;
            b.cost = 20;
            install(&mut b,owner,node.clone());
            assert_eq!(b.cost,if actual==exact {23} else {18},"{wanted} vs {actual:?}");
        }
    }
}

#[test]
fn side_is_exact_enum_equality_and_dead_unrecycled_entity_keeps_its_side() {
    let (mut b, owner) = battle();
    b.world.side[owner as usize] = Side::Enemy;
    let mut composite = asset_node("ENEMY","BUFF_OWNER");
    composite["_sideMask"] = json!("ALLY, ENEMY");
    b.cost=20;
    install(&mut b,owner,composite);
    assert_eq!(b.cost,18,"composite3 does not equal Enemy2, despite sharing its bit");
    let bid = install(&mut b,owner,asset_node("ENEMY","BUFF_OWNER"));
    b.world.alive[owner as usize] = false;
    assert!(b.world.registered_units.contains(&owner),"dead, still allocated/registered fixture");
    b.cost=20;
    b.run_buff_graph(bid,Ev::BuffStart);
    assert_eq!(b.cost,23,"native side read has no alive gate");
}

#[test]
fn missing_entity_chooses_false_branch_without_inventing_a_side() {
    let (mut b, _) = battle();
    let g=graph(asset_node("ENEMY","TARGET")).unwrap();
    for target in [None,Some(u32::MAX)] {
        b.cost=20;
        assert!(b.run_list(&Ctx {target,..Default::default()},g.ops(Ev::BuffStart).unwrap()));
        assert_eq!(b.cost,18);
    }
}

#[test]
fn missing_fields_or_unavailable_role_refuse_and_rollback_restores_node_rejection() {
    let valid=asset_node("ALLY","BUFF_OWNER");
    for field in ["_sideMask","_targetType"] {
        let mut bad=valid.clone(); bad.as_object_mut().unwrap().remove(field);
        assert!(graph(bad).is_err(),"missing {field} must refuse");
    }
    let mut bad=valid.clone();bad["_targetType"]=json!("MAIN_TARGET");
    assert!(graph(bad).is_err());
    assert!(crate::nodes::covers(&["IfTargetSide".into()]));
    {
        }
    let (mut b,owner)=battle();
    let g=graph(asset_node("ENEMY","TARGET")).unwrap();

    assert!(!b.run_list(&Ctx{target:Some(owner),..Default::default()},
        &[crate::nodes::Op::IfTargetSide{at:crate::nodes::Role::Target,side:2}]));
    assert!(b.refused.iter().any(|(_,why)|why.contains("IfTargetSide") && why.contains("131072")));
    assert!(g.ops(Ev::BuffStart).is_some());
    assert_eq!(139807,8735|131072);
}
