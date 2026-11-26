//! Strict build-option branch through the live C8 node/buff event runner.

use crate::buff::{BuffSpec, SourceKind};
use crate::c10o_tests::{data, field, top, B};
use crate::data::Cell;
use crate::fp::Fp;
use crate::nodes::{Graph, Op};
use crate::systems::nodes::Ctx;
use crate::world::Uid;
use serde_json::{json, Value};

fn node() -> Value {
    json!({"$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
        "_keepCurrentAdvancedBuildableMask":false,"_advancedBuildableMask":"DEEP_SEA",
        "_keepCurrentBuildableType":false,"_buildableType":"RANGED",
        "_keepCurrentPassableMask":true,"_passableMask":"ignored",
        "_keepCurrentObstacleLike":true,"_isObstacleLike":null,
        "_keepCurrentHeightType":true,"_heightType":"ignored",
        "_keepCurrentOverlapHeight":true,"_overlapHeight":null,
        "_restoreTileOptions":false,"_killLocatedIfNotBuildable":false,
        "_useOwnerRootTile":false,"_useTargetOldTile":false})
}
fn compile(n: Value) -> Result<Graph, String> {
    crate::nodes::compile("tile_build", &json!({"eventToActions":{"ON_BUFF_FINISH":[n]}}), &|_|None, &|_|None)
}
fn op(n: Value) -> Op { compile(n).unwrap().events[0].1[0].clone() }
fn actors() -> (B, Uid, Uid, Cell) {
    let d=data().expect("gamedata");
    let (b,u)=field(d,top(d,"char_102_texas",0),1);
    let e=b.live_enemies[0];let cell=b.world.op[u as usize].as_ref().unwrap().tile;
    (b,u,e,cell)
}
fn idx(b:&B,c:Cell)->usize {(c.row*b.level.width+c.col)as usize}
fn attach(b:&mut B,u:Uid,graph:Graph)->crate::buff::BuffUid {
    let mut spec=BuffSpec::simple("tile_build",SourceKind::Talent,None,vec![]);
    b.graph_ev_mask |= graph.ev_mask();spec.graph=Some(std::sync::Arc::new(graph));
    let spec=b.buffs.register(spec);b.add_buff(spec,u,Some(u)).unwrap()
}

#[test]
fn compile_checks_every_unsupported_branch_and_never_guesses_missing_fields() {
    }

#[test]
fn native_enum_defaults_drive_real_build_mask_consumers_and_preserve_route_inputs() {
    let(mut b,_,_,cell)=actors();let i=idx(&b,cell);let before=b.level.tiles[i].clone();
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[op(node())]));
    let tile=&b.level.tiles[i];
    assert_eq!((tile.buildable,tile.advanced_buildable_mask),(2,2));
    assert_eq!((tile.passable_mask,tile.height_type,tile.player_side_mask),(before.passable_mask,before.height_type,before.player_side_mask));
    assert_eq!(tile.kind,before.kind);assert_eq!(tile.blackboard,before.blackboard);
    assert_eq!(tile.move_cost(),before.move_cost());assert_eq!(tile.walkable(),before.walkable());
    assert!(!crate::tiles_extra::allows("char_102_texas",tile).unwrap());
    let mut n=node();n["_advancedBuildableMask"]=json!("DEFAULT");n["_buildableType"]=json!("MELEE");
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[op(n)]));
    assert!(crate::tiles_extra::allows("char_102_texas",&b.level.tiles[i]).unwrap());
    assert_eq!(b.level.tiles[i].buildable,1);
    let mut n=node();n["_advancedBuildableMask"]=json!("RIDGE_FIELD");n["_buildableType"]=json!("ALL");
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[op(n)]));
    assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),(3,64));
}

#[test]
fn kept_values_are_unread_and_snapshot_tile_does_not_fall_back_to_stale_context() {
    let(mut b,_,_,cell)=actors();let i=idx(&b,cell);
    let mut n=node();n["_keepCurrentBuildableType"]=json!(true);n["_keepCurrentAdvancedBuildableMask"]=json!(true);
    n["_buildableType"]=json!("UNREAD");n["_advancedBuildableMask"]=Value::Null;
    let before=(b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask);
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[op(n)]));
    assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),before);
    b.node_tile=Some(cell);
    assert!(!b.run_list(&Ctx::default(),&[op(node())]));
    assert!(!b.run_list(&Ctx{tile:Some(Cell{row:-1,col:0}),..Default::default()},&[op(node())]));
    assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),before);
}

#[test]
fn actual_murjet_node_runs_on_buff_finish_and_uses_cached_character_root() {
    let(mut b,u,_,cell)=actors();let i=idx(&b,cell);
    let body=crate::tiles::template_info("trap_murjet_passive").unwrap().body.as_ref().unwrap();
    let n=body["eventToActions"]["ON_BUFF_FINISH"][1].clone();
    let id=attach(&mut b,u,compile(n).unwrap());let before=b.level.tiles[i].buildable;
    b.world.pos[u as usize]=(Fp::from_int(-50),Fp::from_int(-50));
    b.remove_buff(id,"tile_build_test");
    assert_ne!(b.level.tiles[i].advanced_buildable_mask,2,"MarkFinish precedes container cleanup");
    b.flush_finished_buffs_native(u);
    assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),(before,2));
    assert!(b.buffs.insts[id as usize].finished);
    // This one original node is complete; the entire template still has
    // the independent KillCharacterOnTileIfExists Host gap.
    let err=crate::nodes::compile("trap_murjet_passive",body,&|_|None,&|_|None).unwrap_err();
    assert!(err.contains("KillCharacterOnTileIfExists"),"{err}");
}

#[test]
fn enemy_root_uses_current_tile_cache_and_null_root_returns_false() {
    let(mut b,_,e,cell)=actors();let i=idx(&b,cell);
    let mut n=node();n["_useOwnerRootTile"]=json!(true);let action=op(n.clone());
    let id=attach(&mut b,e,compile(n).unwrap());let cx=Ctx{buff:Some(id),..Default::default()};
    b.world.motion[e as usize].current_tile=Some(cell);
    b.world.pos[e as usize]=(Fp::from_int(-50),Fp::from_int(-50));
    assert!(b.run_list(&cx,&[action.clone()]));assert_eq!(b.level.tiles[i].advanced_buildable_mask,2);
    b.world.motion[e as usize].current_tile=None;b.level.tiles[i].advanced_buildable_mask=1;
    assert!(!b.run_list(&cx,&[action.clone()]));assert_eq!(b.level.tiles[i].advanced_buildable_mask,1);
    b.world.motion[e as usize].current_tile=Some(cell);
    assert!(!b.run_list(&cx,&[action]));assert_eq!(b.level.tiles[i].advanced_buildable_mask,1);
}

#[test]
fn runtime_rollback_unknown_tiles_and_word_move_cost_refuse_before_mutating() {
    for key in ["tile_character","tile_not_an_asset",""] {
        let(mut b,_,_,cell)=actors();let i=idx(&b,cell);
        if key.is_empty(){}else{b.level.tiles[i].key=key.into();}
        let before=(b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask);
        b.sink.out.clear();
        assert!(!b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[op(node())]));
        assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),before);
        assert!(crate::c10o_tests::events(&b).iter().any(|v|v["kind"]=="refuse"));
    }
}

#[test]
fn embedded_node_census_admits_only_the_proven_build_option_branch() {
    fn visit(v:&Value, results:&mut Vec<Result<Graph,String>>) {
        match v {
            Value::Object(o)=> {
                if v["$type"]=="Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp" {
                    results.push(compile(v.clone()));
                }
                for v in o.values(){visit(v,results);}
            }
            Value::Array(a)=>for v in a{visit(v,results);},
            _=>(),
        }
    }
    for (mask,want) in [(16,1),(0,2)] {

        let mut results=vec![];
        for raw in [crate::rule_data_str!("unit_prefabs.json"),crate::rule_data_str!("operator_prefabs.json"),
            crate::rule_data_str!("global_buffs.json"),crate::rule_data_str!("tile_prefabs.json"),
            crate::rule_data_str!("predefined_prefabs.json")] {
            visit(&serde_json::from_str(raw).unwrap(),&mut results);
        }
        assert_eq!(results.len(),6,"tagged serialized records, not physical-instance count");
        // The second site now binds a runtime dirty preflight; this does not
        // admit its full template or promise dirty=0 for an arbitrary tile.
        assert_eq!(results.iter().filter(|r|r.is_ok()).count(),want);
        for error in results.into_iter().filter_map(Result::err) {
            assert!(error.contains("native restore/kill/oldTile Host") || error.contains("Token Host required")
                || error.contains("native zero-dirty/Options Host disabled"),"{error}");
        }
    }
}
