use crate::battle::{Battle,BattleOpts};
use crate::c10o_tests::{data,field,top,B};
use crate::data::{Cell,Tile,TileKind};
use crate::nodes::Op;
use crate::systems::nodes::Ctx;
use crate::tile_options::{self,State};
use crate::world::Uid;
use serde_json::{json,Value};

fn raw()->Value {json!({"buildableType":1,"passableMask":3,"advancedBuildableMask":1,"heightType":0})}
fn tile(key:&str)->Tile {
    Tile { key:key.into(),kind:TileKind::Plain,height_type:0,buildable:1,
        passable_mask:3,advanced_buildable_mask:1,player_side_mask:1,blackboard:vec![],
        native_options:State::seed(&raw()) }
}
fn node()->Value {json!({"$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
    "_keepCurrentAdvancedBuildableMask":true,"_advancedBuildableMask":"UNREAD",
    "_keepCurrentBuildableType":true,"_buildableType":"UNREAD",
    "_keepCurrentPassableMask":true,"_keepCurrentObstacleLike":true,
    "_keepCurrentOverlapHeight":true,"_keepCurrentHeightType":false,"_heightType":"HIGHLAND",
    "_restoreTileOptions":false,"_killLocatedIfNotBuildable":false,
    "_useOwnerRootTile":false,"_useTargetOldTile":false})}
fn restore()->Value {json!({"$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
    "_restoreTileOptions":true,"_killLocatedIfNotBuildable":false,
    "_useOwnerRootTile":false,"_useTargetOldTile":false})}
fn compile(n:Value)->Result<Op,String> {
    let g=crate::nodes::compile("options",&json!({"eventToActions":{"ON_BUFF_START":[n]}}),&|_|None,&|_|None)?;
    Ok(g.events[0].1[0].clone())
}
fn actors()->(B,Uid,Cell,usize) {
    let d=data().expect("gamedata");let(b,u)=field(d,top(d,"char_102_texas",0),1);
    let cell=b.world.op[u as usize].as_ref().unwrap().tile;
    let i=(cell.row*b.level.width+cell.col)as usize;(b,u,cell,i)
}

#[test]
fn height_node_updates_shared_consumer_and_preserves_original_snapshot() {
    let(mut b,u,cell,i)=actors();let before=tile_options::current(&b.level.tiles[i]).unwrap();
    let origin=b.level.tiles[i].native_options.unwrap().origin;
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[compile(node()).unwrap()]));
    assert!(b.g3d_character_root_height(Some(u),1,false).unwrap());
    let after=tile_options::current(&b.level.tiles[i]).unwrap();
    assert_eq!(after.height,1);assert!(after.force_height);
    assert_eq!((after.passable,after.obstacle_like,after.buildable,after.advanced),
        (before.passable,before.obstacle_like,before.buildable,before.advanced));
    assert_eq!(b.level.tiles[i].native_options.unwrap().origin,origin);
    let mut n=node();n["_heightType"]=json!("LOWLAND");n["_keepCurrentBuildableType"]=json!(false);n["_buildableType"]=json!("RANGED");
    assert!(b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[compile(n).unwrap()]));
    assert!(b.g3d_character_root_height(Some(u),0,false).unwrap());assert_eq!(b.level.tiles[i].buildable,2);
    assert_eq!(b.level.tiles[i].native_options.unwrap().origin,origin,"not the previous current snapshot");
}

#[test]
fn native_force_height_and_restore_equality_include_all_six_fields() {
    let mut t=tile("tile_road");tile_options::initialize(&mut t);
    let original=tile_options::current(&t).unwrap();
    let mut replacement=original;replacement.height=1;replacement.force_height=false;
    tile_options::rewrite_unchanged_routes(&mut t,replacement).unwrap();
    assert_eq!(t.height_type,0);assert!(!tile_options::current(&t).unwrap().force_height);
    assert!(tile_options::restore_unchanged(&t).unwrap_err().contains("GetTopToken06011440"),"force flag alone changes value equality");
    tile_options::rewrite_unchanged_routes(&mut t,original).unwrap();
    assert!(tile_options::restore_unchanged(&t).is_ok());
    replacement.force_height=true;tile_options::rewrite_unchanged_routes(&mut t,replacement).unwrap();
    assert_eq!(t.height_type,1);assert_eq!(t.native_options.unwrap().origin,original);
}

#[test]
fn restore_build_masks_preserves_origin_and_rejects_route_or_height_changes() {
    let(mut b,_,cell,i)=actors();let origin=tile_options::current(&b.level.tiles[i]).unwrap();
    let action=compile(restore()).unwrap();let cx=Ctx{tile:Some(cell),..Default::default()};
    assert!(b.run_list(&cx,&[action.clone()]));
    b.level.tiles[i].buildable=origin.buildable.wrapping_add(1)as i64;
    assert!(b.run_list(&cx,&[action.clone()]));assert_eq!(tile_options::current(&b.level.tiles[i]).unwrap(),origin);
    assert!(b.run_list(&cx,&[compile(node()).unwrap()]));let changed=tile_options::current(&b.level.tiles[i]).unwrap();
    assert!(!b.run_list(&cx,&[action]));assert_eq!(tile_options::current(&b.level.tiles[i]).unwrap(),changed);
    for key in ["_useTargetOldTile"] {let mut n=restore();n[key]=json!(true);assert!(compile(n).is_err());}
}

#[test]
fn default_snapshot_options_are_enabled_and_missing_origin_is_rejected() {
    let height=compile(node()).unwrap();let restore_action=compile(restore()).unwrap();
    let(mut b,_,cell,i)=actors();let cx=Ctx{tile:Some(cell),..Default::default()};
    assert!(b.run_list(&cx,&[height]));assert_eq!(b.level.tiles[i].height_type,1);
    assert!(!b.run_list(&cx,&[restore_action]));assert_eq!(b.level.tiles[i].height_type,1);
    let mut n=node();n["_keepCurrentHeightType"]=json!(true);n["_keepCurrentBuildableType"]=json!(false);n["_buildableType"]=json!("ALL");
    let before=b.level.tiles[i].buildable;b.level.tiles[i].native_options=None;
    assert!(!b.run_list(&cx,&[compile(n).unwrap()]));assert_eq!(b.level.tiles[i].buildable,before);
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-1","rogue_2");
    let current=Battle::new_with(data().unwrap(),&s,crate::event::NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(current.level.tiles.iter().any(|t|tile_options::current(t).is_ok()));
}

#[test]
fn initialization_requires_inputs_and_captures_postprocess_mask_for_both_extra_classes() {
    let catalog:Value=serde_json::from_str(crate::rule_data_str!("tile_prefabs.json")).unwrap();
    for class in ["DynamicBuffTileWithExtraOptions","DynamicBuffTileFixedWithExtraOptions"] {
        let(key,a)=catalog["assets"].as_object().unwrap().iter().find(|(_,a)|a["class"]==class&&a["map_layer"]==0).unwrap();
        let mask=a["extra_options"]["_advancedBuildableMask"].as_i64().unwrap();
        let mut t=tile(key);t.advanced_buildable_mask=mask;tile_options::initialize(&mut t);
        let state=t.native_options.expect("represented PreprocessTileOptions");
        assert_eq!(i64::from(state.origin.advanced),mask);assert_eq!(tile_options::current(&t).unwrap(),state.origin);
        let mut t=tile(key);t.advanced_buildable_mask=mask^1;tile_options::initialize(&mut t);
        assert!(tile_options::current(&t).is_err(),"missing preprocessor cannot expose an origin");
        assert_eq!(crate::tile_path_cost::move_cost(&t),Ok(1),"Tile.Init already wrote this scalar before preprocessing");
    }
    for key in ["buildableType","passableMask","advancedBuildableMask","heightType"] {
        let mut r=raw();r.as_object_mut().unwrap().remove(key);
        if key=="heightType" {assert!(State::seed(&r).is_none());}
        else {
            let options=State::seed(&r).unwrap().origin;
            let value=match key{"buildableType"=>options.buildable,"passableMask"=>options.passable,_=>options.advanced};
            assert_eq!(value,if key=="advancedBuildableMask"{1}else{3});
        }
        r[key]=json!(i64::MAX);assert!(State::seed(&r).is_none());
    }
    let mut t=tile("tile_missing_asset");tile_options::initialize(&mut t);assert!(tile_options::current(&t).is_err());
    assert!(crate::tile_path_cost::move_cost(&t).is_err(),"retaining input cannot invent a getter/class identity");
}

#[test]
fn route_changing_unknown_and_uninitialized_requests_are_rejected_before_writes() {
    let mut t=tile("tile_road");assert!(tile_options::current(&t).is_err());tile_options::initialize(&mut t);
    let before=tile_options::current(&t).unwrap();
    for obstacle in [false,true] {
        let mut next=before;next.height=1;
        if obstacle{next.obstacle_like=true;}else{next.passable=0;}
        assert!(tile_options::rewrite_unchanged_routes(&mut t,next).is_err());
        assert_eq!(tile_options::current(&t).unwrap(),before);
    }
    t.key="tile_character".into();let mut next=before;next.height=1;
    assert!(tile_options::rewrite_unchanged_routes(&mut t,next).unwrap_err().contains("WordTile060114c8"));
    assert_eq!(tile_options::current(&t).unwrap(),before);
    let(mut b,_,cell,i)=actors();b.level.tiles[i].native_options=None;
    assert!(!b.run_list(&Ctx{tile:Some(cell),..Default::default()},&[compile(node()).unwrap()]));
}

#[test]
fn height_enum_is_exact_and_kept_height_is_unread() {
    for value in [json!("UNRESOLVED"),json!(2147483648i64),Value::Null] {
        let mut n=node();n["_heightType"]=value;assert!(compile(n.clone()).is_err());
        n["_keepCurrentHeightType"]=json!(true);assert!(compile(n).is_ok());
    }
    for (name,number) in [("LOWLAND",0),("HIGHLAND",1),("E_NUM",2)] {
        let mut n=node();n["_heightType"]=json!(name);
        let Op::RewriteTileBuildOptions(p)=compile(n).unwrap() else{panic!("wrong node")};
        assert_eq!(p.height,Some(number));
    }
}
