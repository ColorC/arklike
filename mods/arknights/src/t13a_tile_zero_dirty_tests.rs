//! Native dirty-mask branches; nonzero routes never enter an unhosted transaction.

use crate::c10o_tests::{data,field,top,B};
use crate::data::{Cell,Tile,TileKind};
use crate::nodes::Op;
use crate::systems::nodes::Ctx;
use crate::tile_options::{self,Options,State};
use serde_json::{json,Value};

fn node()->Value {json!({"$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
    "_keepCurrentAdvancedBuildableMask":true,"_advancedBuildableMask":"UNREAD",
    "_keepCurrentBuildableType":true,"_buildableType":"UNREAD",
    "_keepCurrentPassableMask":false,"_passableMask":"ALL",
    "_keepCurrentObstacleLike":false,"_isObstacleLike":false,
    "_keepCurrentHeightType":true,"_heightType":"UNREAD",
    "_keepCurrentOverlapHeight":true,"_overlapHeight":null,
    "_restoreTileOptions":false,"_killLocatedIfNotBuildable":false,
    "_useOwnerRootTile":false,"_useTargetOldTile":false})}
fn compile(n:Value)->Result<Op,String> {
    let g=crate::nodes::compile("zero_dirty",&json!({"eventToActions":{"ON_BUFF_START":[n]}}),&|_|None,&|_|None)?;
    Ok(g.events[0].1[0].clone())
}
fn tile(key:&str)->Tile {
    let o=Options{buildable:1,passable:3,obstacle_like:false,advanced:1,height:0,force_height:true};
    Tile{key:key.into(),kind:TileKind::Plain,height_type:0,buildable:1,advanced_buildable_mask:1,passable_mask:3,
        player_side_mask:7,blackboard:vec![],native_options:Some(State{origin:o,physical_height:crate::tile_options::PhysicalHeight{base:Some(0.0f32.to_bits()),dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()},obstacle_like:false,force_height:true,initialized:true})}
}
fn actors()->(B,Cell,usize) {
    let d=data().expect("gamedata");let(b,u)=field(d,top(d,"char_102_texas",0),1);
    let c=b.world.op[u as usize].as_ref().unwrap().tile;let i=(c.row*b.level.width+c.col)as usize;(b,c,i)
}
fn matching_node(t:&Tile)->Value {
    let o=tile_options::current(t).unwrap();let mut n=node();n["_passableMask"]=json!(o.passable);n["_isObstacleLike"]=json!(o.obstacle_like);n
}
fn assert_same(a:&Tile,b:&Tile) {
    assert_eq!((a.buildable,a.advanced_buildable_mask,a.passable_mask,a.height_type,a.player_side_mask),
        (b.buildable,b.advanced_buildable_mask,b.passable_mask,b.height_type,b.player_side_mask));
    assert_eq!(a.native_options,b.native_options);assert_eq!(a.blackboard,b.blackboard);
}

#[test]
fn motion_mask_and_zero_batch_effect_have_native_input_proofs() {
    let d:Value=serde_json::from_str(crate::rule_data_str!("motion_mask.json")).unwrap();
    let e=&d["enums"]["MotionMask"]["members"];
    for(name,value)in [("NONE",0),("WALK_ONLY",1),("FLY_ONLY",2),("ALL",3)]{assert_eq!(e[name]["value"],value);}
    let asm=d["batch_helpers"]["0x06011179"]["asm"].as_array().unwrap();
    let or=asm.iter().find(|i|i["va"]=="0x2806ad8").unwrap();
    assert_eq!(or["mnemonic"],"orr");assert_eq!(or["operands"],"w8, w8, w19");
    let asm=d["batch_helpers"]["0x06011176"]["asm"].as_array().unwrap();
    assert_eq!(asm.iter().find(|i|i["va"]=="0x2806450").unwrap()["operands"],"w0, [x19, #0x108]");
}

#[test]
fn binder_keeps_unread_values_and_restore_independent_and_derives_ignore_flag_exactly() {
    let mut n=node();n["_keepCurrentPassableMask"]=json!(true);n["_keepCurrentObstacleLike"]=json!(true);
    n["_passableMask"]=json!("INVALID_BUT_UNREAD");n["_isObstacleLike"]=Value::Null;
    let Op::RewriteTileBuildOptions(p)=compile(n.clone()).unwrap()else{panic!("wrong node")};
    assert!(p.passable.is_none()&&p.obstacle_like.is_none());assert!(!p.ignore_block_any_routes());
    n["_keepCurrentObstacleLike"]=json!(false);n["_isObstacleLike"]=json!(true);
    let Op::RewriteTileBuildOptions(p)=compile(n).unwrap()else{panic!("wrong node")};assert!(p.ignore_block_any_routes());
    let restore=json!({"$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
        "_restoreTileOptions":true,"_killLocatedIfNotBuildable":false,"_useOwnerRootTile":false,"_useTargetOldTile":false,
        "_keepCurrentPassableMask":false,"_passableMask":"INVALID_BUT_UNREAD","_isObstacleLike":"INVALID_BUT_UNREAD"});
    assert!(compile(restore).is_ok());
    let mut p=crate::tile_build_options::compile(&node(),true).unwrap();
    p.restore=true;p.passable=Some(0);p.obstacle_like=Some(true);
    let mut t=tile("tile_road");let before=t.clone();
    crate::tile_build_options::apply(&mut t,&p,true,false).unwrap();assert_same(&t,&before);
    for value in [Value::Null,json!("WALK"),json!(i64::MAX)] {
        let mut n=node();n["_passableMask"]=value;assert!(compile(n).is_err());
    }
    let mut n=node();n["_isObstacleLike"]=json!(1);assert!(compile(n).is_err(),"bool field is explicit");
}

#[test]
fn real_node_writes_all_requested_fields_with_zero_dirty_and_keeps_origin() {
    let(mut b,c,i)=actors();let before=b.level.tiles[i].clone();let old=tile_options::current(&before).unwrap();
    let mut n=matching_node(&before);
    n["_passableMask"]=json!(old.passable|4);
    n["_keepCurrentBuildableType"]=json!(false);n["_buildableType"]=json!("RANGED");
    n["_keepCurrentAdvancedBuildableMask"]=json!(false);n["_advancedBuildableMask"]=json!("DEEP_SEA");
    n["_keepCurrentHeightType"]=json!(false);n["_heightType"]=json!("HIGHLAND");
    assert!(b.run_list(&Ctx{tile:Some(c),..Default::default()},&[compile(n).unwrap()]));
    let new=tile_options::current(&b.level.tiles[i]).unwrap();
    assert_eq!((new.passable,new.buildable,new.advanced,new.height,new.force_height),(old.passable|4,2,2,1,true));
    assert_eq!(new.obstacle_like,old.obstacle_like);
    assert_eq!(new.passable&3,old.passable&3,"both Map motion entries stay equal");
    assert_eq!(b.level.tiles[i].native_options.unwrap().origin,before.native_options.unwrap().origin);
    assert_eq!(b.level.tiles[i].player_side_mask,before.player_side_mask);
}

#[test]
fn nonzero_dirty_refuses_before_any_field_write_and_does_not_restore_origin() {
    let(mut b,c,i)=actors();b.level.tiles[i].buildable=3;
    for cost_change in [false,true] {
        let before=b.level.tiles[i].clone();let o=tile_options::current(&before).unwrap();let mut n=matching_node(&before);
        if cost_change {n["_isObstacleLike"]=json!(!o.obstacle_like);}
        else {n["_passableMask"]=json!(o.passable^2);}
        n["_keepCurrentBuildableType"]=json!(false);n["_buildableType"]=json!("NONE");
        n["_keepCurrentHeightType"]=json!(false);n["_heightType"]=json!("HIGHLAND");
        assert!(!b.run_list(&Ctx{tile:Some(c),..Default::default()},&[compile(n).unwrap()]));
        assert_same(&b.level.tiles[i],&before);
        assert!(b.refused.iter().any(|(_,s)|s.contains("dirty=")&&s.contains("Map.UpdateRoutes")));
    }
}

#[test]
fn hole_override_admits_changed_obstacle_flag_but_base_cost_change_is_refused() {
    let mut t=tile("tile_hole");let origin=t.native_options.unwrap().origin;
    let mut n=node();n["_isObstacleLike"]=json!(true);
    let p=crate::tile_build_options::compile(&n,true).unwrap();
    assert!(p.ignore_block_any_routes());
    crate::tile_build_options::apply(&mut t,&p,true,true).unwrap();
    assert!(tile_options::current(&t).unwrap().obstacle_like);
    assert_eq!(crate::tile_path_cost::move_cost(&t),Ok(1_000_000));
    assert_eq!(t.native_options.unwrap().origin,origin);
    let mut t=tile("tile_road");let before=t.clone();
    let error=crate::tile_build_options::apply(&mut t,&p,true,true).unwrap_err();
    assert!(error.contains("dirty=1")&&error.contains("ignoreBlockAnyRoutes=true"));
    assert_same(&t,&before);
}

#[test]
fn native_dirty_bits_and_unforced_height_preserve_the_source_value_rules() {
    assert_eq!(tile_options::route_dirty(3,7,1,1),0);
    assert_eq!(tile_options::route_dirty(3,-1,1000,1000),0);
    assert_eq!(tile_options::route_dirty(1,2,1,1),3);
    assert_eq!(tile_options::route_dirty(3,3,1,1000),1,"cost only dirties WALK");
    assert_eq!(tile_options::route_dirty(3,1,1,1000),3,"cost plus FLY mask bit");
    let mut t=tile("tile_road");let mut next=tile_options::current(&t).unwrap();
    next.height=9;next.force_height=false;next.passable=7;
    tile_options::rewrite_zero_dirty_routes(&mut t,next,false).unwrap();
    assert_eq!(tile_options::current(&t).unwrap().height,0);
    assert!(!tile_options::current(&t).unwrap().force_height);
}

#[test]
fn unknown_cost_or_options_and_unsupported_context_are_atomic_refusals() {
    let p=crate::tile_build_options::compile(&node(),true).unwrap();
    for key in ["tile_character","tile_reed","missing_asset"] {
        let mut t=tile(key);let before=t.clone();assert!(crate::tile_build_options::apply(&mut t,&p,true,true).is_err());assert_same(&t,&before);
    }
    let mut t=tile("tile_road");t.native_options=None;let before=t.clone();
    assert!(crate::tile_build_options::apply(&mut t,&p,true,true).is_err());assert_same(&t,&before);
    let(mut b,c,i)=actors();let before=b.level.tiles[i].clone();b.node_tile=Some(c);
    assert!(!b.run_list(&Ctx::default(),&[compile(matching_node(&before)).unwrap()]));assert_same(&b.level.tiles[i],&before);
}

#[test]
fn compile_runtime_rollback_and_isolated_refusal_epoch_cannot_turn_missing_routes_into_success() {
    let action=compile(node()).unwrap();
    {}
    {}
    let(mut b,c,i)=actors();let before=b.level.tiles[i].clone();

    assert!(!b.run_list(&Ctx{tile:Some(c),..Default::default()},&[action]));assert_same(&b.level.tiles[i],&before);

    let mut n=matching_node(&before);n["_passableMask"]=json!(tile_options::current(&before).unwrap().passable^1);
    let bad=compile(n).unwrap();let cx=Ctx{tile:Some(c),..Default::default()};
    assert!(!b.run_list(&cx,&[bad.clone(),Op::IfNot,Op::AlwaysNext]));
    assert!(!b.run_list(&cx,&[Op::IfElse{cond:Box::new(bad),then:vec![],els:vec![Op::AlwaysNext]}]));
    assert_same(&b.level.tiles[i],&before);
}

#[test]
fn all_known_native_cost_classes_share_the_zero_dirty_preflight() {
    let d:Value=serde_json::from_str(crate::rule_data_str!("tile_move_cost.json")).unwrap();let mut done=0;
    for r in d["instances"].as_array().unwrap() {
        let mut t=tile(r["key"].as_str().unwrap());let before=t.clone();let mut next=tile_options::current(&t).unwrap();next.passable=7;
        let result=tile_options::rewrite_zero_dirty_routes(&mut t,next,false);
        if r["getter"]=="0x0601141c"||r["getter"]=="0x060113ba" {
            result.unwrap();assert_eq!(t.passable_mask,7);done+=1;
        }else{assert!(result.is_err());assert_same(&t,&before);}
    }
    assert_eq!(done,111,"standalone cost preflight; layer/other node branches remain separate");
}

#[test]
fn original_shruin_finish_fragment_runs_while_the_full_template_keeps_other_refusals() {
    let catalog:Value=serde_json::from_str(crate::rule_data_str!("predefined_prefabs.json")).unwrap();
    let body=&catalog["templates"]["trap_326_shruin_delay_set"]["body"];
    let n=body["eventToActions"]["ON_BUFF_FINISH"][0].clone();
    let graph=crate::nodes::compile("shruin_fragment",&json!({"eventToActions":{"ON_BUFF_FINISH":[n]}}),&|_|None,&|_|None).unwrap();
    let(mut b,_,i)=actors();let owner=b.live_ops[0];
    assert!(!tile_options::current(&b.level.tiles[i]).unwrap().obstacle_like);
    let mut spec=crate::buff::BuffSpec::simple("shruin_fragment",crate::buff::SourceKind::Talent,None,vec![]);
    b.graph_ev_mask|=graph.ev_mask();spec.graph=Some(std::sync::Arc::new(graph));
    let spec=b.buffs.register(spec);let id=b.add_buff(spec,owner,Some(owner)).unwrap();
    let epoch=b.node_refusal_epoch;
    b.world.pos[owner as usize]=(crate::fp::Fp::from_int(-50),crate::fp::Fp::from_int(-50));
    b.remove_buff(id,"original_zero_dirty_fragment");b.flush_finished_buffs_native(owner);
    assert_eq!(b.node_refusal_epoch,epoch,"cached owner tile plus unchanged false obstacle is admitted");
    assert!(!tile_options::current(&b.level.tiles[i]).unwrap().obstacle_like);
    assert!(crate::nodes::compile("trap_326_shruin_delay_set",body,&|_|None,&|_|None).is_err(),"other original branches are still unhosted");
}
