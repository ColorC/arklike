//! Shared cached root and exact Snapshot.tile inputs for native tile nodes.
use crate::battle::{Battle};
use crate::buff::{BuffSpec,BuffUid,SourceKind};
use crate::c10o_tests::{data,events,B};
use crate::data::Cell;
use crate::event::JsonlSink;
use crate::nodes::Op;
use crate::systems::nodes::Ctx;
use crate::world::Uid;
use serde_json::json;

fn fixture()->(B,Cell,Cell) {
    let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-4-b","rogue_5");
    let mut b=Battle::new(data().unwrap(),&s,JsonlSink::new(Vec::new()),false).unwrap();
    let cells:Vec<_>=b.level.tiles.iter().enumerate().filter(|(i,t)|t.key=="tile_yinyang_road"
        && b.tile_plans[*i].as_ref().and_then(|p|p.dynamic.as_ref()).is_some())
        .map(|(i,_)|Cell{row:i as i32/b.level.width,col:i as i32%b.level.width}).take(2).collect();
    assert_eq!(cells.len(),2);
    for &c in &cells {b.switch_tile_mode(c,0).unwrap();}
    (b,cells[0],cells[1])
}
fn index(b:&B,c:Cell)->usize {(c.row*b.level.width+c.col)as usize}
fn mode(b:&B,c:Cell)->i32 {b.tile_plans[index(b,c)].as_ref().unwrap().dynamic.as_ref().unwrap().mode}
fn attach(b:&mut B,u:Uid)->BuffUid {
    let s=b.buffs.register(BuffSpec::simple("tile_context",SourceKind::Tile,None,vec![]));
    b.add_buff(s,u,Some(u)).unwrap()
}
fn switch(owner_root:bool)->Op {
    Op::SwitchTileMode{operation:1,index:1,decrement:1,owner_root,use_result:true,reed_only:false}
}
fn enemy(b:&mut B)->Uid {
    while b.live_enemies.is_empty() && b.frame<2400 {b.tick();}
    *b.live_enemies.first().expect("original level must provide an enemy")
}

#[test]
fn original_owner_event_graph_uses_character_cache_even_when_snapshot_and_position_differ() {
    for legacy in [0] {
        let(mut b,a,z)=fixture();
        let u=b.live_ops[0];b.world.op[u as usize].as_mut().unwrap().tile=a;
        b.world.pos[u as usize]=crate::route::centre(z);
        let body=crate::prefab::template_info("enemy_muftic_passive[ice_tile]").unwrap().body.as_ref().unwrap();
        let g=crate::nodes::compile("owner_tile",body,&|_|None,&|_|None).unwrap();
        b.graph_ev_mask|=g.ev_mask();
        let mut spec=BuffSpec::simple("actual_tile_graph",SourceKind::Tile,None,vec![]);
        spec.graph=Some(std::sync::Arc::new(g));let spec=b.buffs.register(spec);
        b.add_buff(spec,u,Some(u)).unwrap();
        b.root_tile_changed_event(u);

    }
}

#[test]
fn enemy_cache_overrides_position_and_explicit_snapshot_but_null_cache_stays_null() {
    let(mut b,a,z)=fixture();let u=enemy(&mut b);
    b.switch_tile_mode(a,0).unwrap();b.switch_tile_mode(z,0).unwrap();
    b.world.motion[u as usize].current_tile=Some(a);b.world.pos[u as usize]=crate::route::centre(z);
    let id=attach(&mut b,u);let cx=Ctx{buff:Some(id),tile:Some(z),..Default::default()};
    assert!(b.run_list(&cx,&[switch(true)]));assert_eq!((mode(&b,a),mode(&b,z)),(1,0));
    b.switch_tile_mode(a,0).unwrap();b.world.motion[u as usize].current_tile=None;
    b.sink.out.clear();assert!(!b.run_list(&cx,&[switch(true)]));
    assert_eq!((mode(&b,a),mode(&b,z)),(0,0));
    assert!(!events(&b).iter().any(|e|e["kind"]=="refuse"),"native null tile is an ordinary false");

    assert!(b.run_list(&cx,&[switch(true)]));assert_eq!((mode(&b,a),mode(&b,z)),(0,1));
}

#[test]
fn absent_snapshot_never_uses_the_outer_tile_but_explicit_snapshot_wins() {
    for legacy in [0] {
        let(mut b,a,z)=fixture();b.node_tile=Some(z);

        b.switch_tile_mode(z,0).unwrap();
        assert!(b.run_list(&Ctx{tile:Some(a),..Default::default()},&[switch(false)]));
        assert_eq!((mode(&b,a),mode(&b,z)),(1,0));assert_eq!(b.node_tile,Some(z));
    }
}

#[test]
fn missing_owner_and_disabled_or_unknown_root_producers_refuse_before_switching() {
    let(mut b,a,z)=fixture();b.sink.out.clear();
    assert!(!b.run_list(&Ctx{tile:Some(a),..Default::default()},&[switch(true)]));
    assert!(events(&b).iter().any(|e|e["kind"]=="refuse"));
    let u=enemy(&mut b);b.switch_tile_mode(a,0).unwrap();b.switch_tile_mode(z,0).unwrap();
    b.world.motion[u as usize].current_tile=Some(a);let id=attach(&mut b,u);
    b.sink.out.clear();
    assert!(!b.run_list(&Ctx{buff:Some(id),..Default::default()},&[switch(true)]));
    assert!(events(&b).iter().any(|e|e["kind"]=="refuse"));

    // An allocated entity without either represented concrete root producer.
    let char_uid=b.live_ops[0];let unknown=attach(&mut b,char_uid);
    let cached=b.world.op[char_uid as usize].take();b.sink.out.clear();
    assert!(!b.run_list(&Ctx{buff:Some(unknown),tile:Some(z),..Default::default()},&[switch(true)]));
    b.world.op[char_uid as usize]=cached;
    assert!(events(&b).iter().any(|e|e["kind"]=="refuse"));
    assert_eq!((mode(&b,a),mode(&b,z)),(0,0));
}

#[test]
fn rewrite_keeps_its_already_native_root_contract_when_the_switch_fix_is_rolled_back() {
    for legacy in [0] {
        let(mut b,a,z)=fixture();
        let u=b.live_ops[0];b.world.op[u as usize].as_mut().unwrap().tile=a;
        b.world.pos[u as usize]=crate::route::centre(z);let id=attach(&mut b,u);
        let body=json!({"eventToActions":{"ON_BUFF_START":[{
            "$type":"Torappu.Battle.Action.Nodes+RewriteTileOptions, Assembly-CSharp",
            "_keepCurrentAdvancedBuildableMask":false,"_advancedBuildableMask":"DEEP_SEA",
            "_keepCurrentBuildableType":true,"_keepCurrentPassableMask":true,
            "_keepCurrentObstacleLike":true,"_keepCurrentHeightType":true,"_keepCurrentOverlapHeight":true,
            "_restoreTileOptions":false,"_killLocatedIfNotBuildable":false,
            "_useOwnerRootTile":true,"_useTargetOldTile":false}]}});
        let g=crate::nodes::compile("rewrite",&body,&|_|None,&|_|None).unwrap();
        let before=b.level.tiles[index(&b,z)].advanced_buildable_mask;
        assert!(b.run_list(&Ctx{buff:Some(id),tile:Some(z),..Default::default()},&g.events[0].1));
        assert_eq!(b.level.tiles[index(&b,a)].advanced_buildable_mask,2);
        assert_eq!(b.level.tiles[index(&b,z)].advanced_buildable_mask,before);
    }
}

#[test]
fn result_and_reed_checks_keep_native_order_after_context_selection() {
    let(mut b,a,z)=fixture();let cx=Ctx{tile:Some(a),..Default::default()};
    let same=Op::SwitchTileMode{operation:1,index:0,decrement:1,owner_root:false,use_result:true,reed_only:false};
    assert!(!b.run_list(&cx,&[same]));
    let ignore=Op::SwitchTileMode{operation:1,index:0,decrement:1,owner_root:false,use_result:false,reed_only:false};
    assert!(b.run_list(&cx,&[ignore.clone()]));
    b.node_tile=Some(z);assert!(!b.run_list(&Ctx::default(),&[ignore]));
    let reed=Op::SwitchTileMode{operation:1,index:1,decrement:1,owner_root:false,use_result:false,reed_only:true};
    assert!(!b.run_list(&cx,&[reed]));assert_eq!((mode(&b,a),mode(&b,z)),(0,0));
}
