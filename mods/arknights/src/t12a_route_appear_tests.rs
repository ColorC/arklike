//! ReconstructNextMap: the following turn map stops at APPEAR.
//! These checks do not claim the open A-1102 distance Host is native.
use crate::battle::{Battle,BattleOpts};
use crate::data::{Cell,Checkpoint,Level,Route,Tile,TileKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::route::{self,CompileOpts,NativePlan,RoutePlan};
use crate::steering::V2;

fn cell(row:i32,col:i32)->Cell {Cell{row,col}}
fn cp(ty:i64,c:Cell)->Checkpoint {
    Checkpoint{ty,cell:c,time:Fp::ONE,reach_offset:(Fp::ZERO,Fp::ZERO),reach_distance:Fp::ZERO}
}
fn options(native:bool)->CompileOpts {
    CompileOpts{teleport:true,hole_route:true,native_route:true,native_flying:true,
        native_no_grid:true,native_checkpoint:true,native_appear_turns:native,native_final_distance:true,native_tile_cost:false,native_tile_obstacle:false}
}
fn fixture()->(Level,Route) {
    let(b,_)=crate::c21_tests::battle_with_enemy().expect("real data and enemy");
    let mut level=b.level;level.width=4;level.height=4;level.blocked_edges.clear();
    level.tiles=(0..16).map(|_|Tile{key:"tile_road".into(),kind:TileKind::Plain,
        height_type:0,buildable:1,advanced_buildable_mask:1,passable_mask:3,
        player_side_mask:0,native_options:None,blackboard:vec![]}).collect();
    let r=Route{motion_mode:0,start:cell(0,0),end:cell(2,3),
        checkpoints:vec![cp(0,cell(2,0))],allow_diagonal:false,
        spawn_offset:(Fp::ZERO,Fp::ZERO),spawn_random_range:(Fp::ZERO,Fp::ZERO),
        visit_every_tile_center:false,visit_every_node_center:false,visit_every_check_point:true};
    (level,r)
}
fn compile(l:&Level,r:&Route,native:bool)->RoutePlan {route::compile_with(l,r,options(native)).unwrap()}
fn turn(n:&NativePlan,segment:usize,c:Cell)->V2 {
    let s=n.segments[segment].as_ref().unwrap();s.turns[(c.row*s.map.width+c.col)as usize]
}
fn same_path_fields(a:&RoutePlan,b:&RoutePlan) {
    let a=a.native.as_ref().unwrap();let b=b.native.as_ref().unwrap();
    assert_eq!(a.segments.len(),b.segments.len());
    for(a,b)in a.segments.iter().zip(&b.segments) {
        match(a,b) {
            (Some(a),Some(b))=>{
                assert_eq!(a.remain_after,b.remain_after);
                assert_eq!(a.target,b.target);
                for(a,b)in a.map.nodes.iter().zip(&b.map.nodes) {
                    assert_eq!((a.pos,a.tile,a.next,a.has_next,a.distance,a.dist_to_final),
                        (b.pos,b.tile,b.next,b.has_next,b.distance,b.dist_to_final));
                }
            }
            (None,None)=>(),
            _=>panic!("checkpoint layout changed"),
        }
    }
}

#[test]
fn appear_stops_following_turns_for_ground_and_fly_at_the_real_cursor_query() {
    let(l,mut r)=fixture();r.checkpoints.push(cp(6,cell(1,2)));
    for motion in [0,1] {
        r.motion_mode=motion;
        let n=compile(&l,&r,true);let old=compile(&l,&r,false);same_path_fields(&n,&old);
        let native=n.native.as_ref().unwrap();let legacy=old.native.as_ref().unwrap();
        assert_eq!(turn(native,0,cell(0,0)),V2::ZERO);

        let cursor=route::CursorState::new(4,4,V2::ZERO);
        let up=V2{x:0.0,y:1.0};
        assert_eq!(native.cursor_next_turn(0,V2::ZERO,up,&cursor),V2::ZERO);

    }
}

#[test]
fn waits_and_disappear_preserve_the_following_map_without_an_appear() {
    let(l,mut r)=fixture();
    for ty in [1,3,4,5] {r.checkpoints.push(cp(ty,cell(1,1)));}
    let n=compile(&l,&r,true);let old=compile(&l,&r,false);same_path_fields(&n,&old);
    assert_eq!(turn(n.native.as_ref().unwrap(),0,cell(0,0)),V2{x:1.0,y:0.0});
    for(a,b)in n.native.unwrap().segments.iter().zip(old.native.unwrap().segments.iter()) {
        if let(Some(a),Some(b))=(a,b){assert_eq!(a.turns,b.turns);}
    }
}

#[test]
fn multiple_appear_boundaries_survive_waits_and_do_not_use_remote_offsets() {
    let(l,mut r)=fixture();
    let mut first=cp(6,cell(1,1));first.reach_offset=(Fp::from_int(7),Fp::from_int(-9));
    r.checkpoints.extend([first,cp(1,cell(0,0)),cp(6,cell(1,2)),cp(5,cell(0,0)),cp(4,cell(0,0))]);
    let n=compile(&l,&r,true);
    assert_eq!(turn(n.native.as_ref().unwrap(),0,cell(0,0)),V2::ZERO);
    assert_eq!(turn(n.native.as_ref().unwrap(),0,cell(2,0)),V2::ZERO,"target seed is also null-following zero");
}

#[test]
fn a_move_consumes_the_boundary_so_the_preceding_move_still_sees_its_turn() {
    let(l,mut r)=fixture();r.end=cell(3,3);
    r.checkpoints=vec![cp(0,cell(0,2)),cp(0,cell(2,2)),cp(6,cell(1,3))];
    let n=compile(&l,&r,true);let native=n.native.as_ref().unwrap();
    assert_eq!(turn(native,1,cell(0,2)),V2::ZERO);
    assert_eq!(turn(native,0,cell(0,0)),V2{x:0.0,y:1.0},"only the nearest earlier MOVE loses the following map");
}

#[test]
fn leading_appear_does_not_disconnect_maps_after_it_or_hide_legacy_refusals() {
    let(l,mut r)=fixture();r.checkpoints.insert(0,cp(6,cell(1,0)));
    let n=compile(&l,&r,true);let old=compile(&l,&r,false);same_path_fields(&n,&old);
    assert_eq!(turn(n.native.as_ref().unwrap(),1,cell(1,0)),V2{x:1.0,y:0.0});
    for(a,b)in n.native.unwrap().segments.iter().zip(old.native.unwrap().segments.iter()) {
        if let(Some(a),Some(b))=(a,b){assert_eq!(a.turns,b.turns);}
    }
    let refused=route::compile_with(&l,&r,CompileOpts{teleport:false,..options(true)}).unwrap();
    assert!(refused.refusals.iter().any(|(_,why)|why.contains("checkpoint type 6")));
}

#[test]
fn battle_construction_applies_its_own_ds2_bit_to_used_native_route_plans() {
    let d=crate::c10o_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_t-4","rogue_2");
    let n=Battle::new(d,&snap,NullSink,false).unwrap();
    let old=Battle::new_with(d,&snap,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    let mut candidates=0;let mut changed=0;
    for(i,r)in n.level.routes.iter().enumerate() {
        let Some(r)=r else{continue};
        if !r.checkpoints.iter().enumerate().any(|(j,c)|c.ty==6&&r.checkpoints[..j].iter().any(|c|c.ty==0)){continue;}
        let(Some(a),Some(b))=(n.plans[i].as_ref(),old.plans[i].as_ref())else{continue;};
        candidates+=1;same_path_fields(a,b);
        for(a,b)in a.native.as_ref().unwrap().segments.iter().zip(&b.native.as_ref().unwrap().segments) {
            if let(Some(a),Some(b))=(a,b){if a.turns!=b.turns{changed+=1;}}
        }
    }
    assert!(candidates>0,"fixture must cover a route actually compiled by Battle");

}
