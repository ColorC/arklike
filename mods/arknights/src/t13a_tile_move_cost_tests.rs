//! Virtual Tile move-cost branches and actual SPFA/route consumption.
use crate::battle::{Battle,BattleOpts};
use crate::data::{Cell,Level,Route,Tile,TileKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::route::{self,CompileOpts};
use crate::tile_options::{Options,State};
use crate::tile_path_cost::move_cost;

fn tile(key:&str,obstacle:bool)->Tile {
    let options=Options{buildable:1,passable:3,obstacle_like:obstacle,advanced:1,height:0,force_height:true};
    Tile{key:key.into(),kind:TileKind::Plain,height_type:0,buildable:1,advanced_buildable_mask:1,
        passable_mask:3,player_side_mask:0,blackboard:vec![],
        native_options:Some(State{origin:options,physical_height:crate::tile_options::PhysicalHeight{base:Some(0.0f32.to_bits()),dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()},obstacle_like:obstacle,force_height:true,initialized:true})}
}
fn catalog()->serde_json::Value {serde_json::from_str(crate::rule_data_str!("tile_move_cost.json")).unwrap()}
fn opts(native:bool)->CompileOpts {
    CompileOpts{teleport:true,hole_route:true,native_route:true,native_flying:true,native_no_grid:true,
        native_checkpoint:true,native_appear_turns:true,native_final_distance:true,native_tile_cost:native,native_tile_obstacle:false}
}
fn fixture()->(Battle<NullSink>,u32,Route) {
    let(mut b,uid)=crate::c21_tests::battle_with_enemy().expect("real game data");
    b.level.width=3;b.level.height=2;b.level.blocked_edges.clear();
    b.level.tiles=(0..6).map(|_|tile("tile_road",false)).collect();
    let route=Route{motion_mode:0,start:Cell{row:0,col:0},end:Cell{row:0,col:2},checkpoints:vec![],allow_diagonal:false,
        visit_every_tile_center:false,visit_every_node_center:false,visit_every_check_point:true,
        spawn_offset:(Fp::ZERO,Fp::ZERO),spawn_random_range:(Fp::ZERO,Fp::ZERO)};
    (b,uid,route)
}
fn start_distance(l:&Level,r:&Route,native:bool)->Result<i32,String> {
    let p=route::compile_with(l,r,opts(native))?;
    Ok(p.native.unwrap().segments[0].as_ref().unwrap().map.nodes[0].distance)
}

#[test]
fn every_resolved_base_asset_uses_current_flag_independent_of_kind_and_other_options() {
    let mut count=0;
    for input in catalog()["instances"].as_array().unwrap(){
        if input["getter"]!="0x0601141c"{continue;}
        let mut t=tile(input["key"].as_str().unwrap(),false);
        assert_eq!(move_cost(&t),Ok(1));
        t.native_options.as_mut().unwrap().obstacle_like=true;
        t.kind=TileKind::Hole;t.passable_mask=0;t.height_type=91;t.buildable=0;t.advanced_buildable_mask=0;
        assert_eq!(move_cost(&t),Ok(1000),"class dispatch and current flag, not TileKind or origin");
        t.native_options.as_mut().unwrap().initialized=false;
        assert_eq!(move_cost(&t),Ok(1000),"getter does not read snapshot finalization flag");
        count+=1;
    }
    assert_eq!(count,110);
}

#[test]
fn hole_override_is_constant_and_does_not_require_base_options() {
    let mut t=tile("tile_hole",false);t.native_options=None;
    assert_eq!(t.kind,TileKind::Plain);
    assert_eq!(move_cost(&t),Ok(1_000_000));
}

#[test]
fn word_controller_and_unknown_class_or_instance_state_are_explicit_errors() {
    for key in ["tile_character","tile_characterf"] {
        for obstacle in [false,true] {
            assert!(move_cost(&tile(key,obstacle)).unwrap_err().contains("controller+130"));
        }
    }
    let mut t=tile("tile_road",false);t.native_options=None;
    assert!(move_cost(&t).unwrap_err().contains("Options.obstacleLike unknown"));
    assert!(move_cost(&tile("not_an_asset",false)).unwrap_err().contains("asset/class"));
    for input in catalog()["unknown"].as_array().unwrap(){
        assert!(move_cost(&tile(input["key"].as_str().unwrap(),false)).unwrap_err().contains("inheritance missing"));
    }
}

#[test]
fn spfa_uses_neighbor_flag_cost_and_consumer_sees_detour_without_changing_fly_cost() {
    let(mut b,uid,mut r)=fixture();b.level.tiles[1].native_options.as_mut().unwrap().obstacle_like=true;
    assert_eq!(start_distance(&b.level,&r,false),Ok(2));
    assert_eq!(start_distance(&b.level,&r,true),Ok(4));
    let p=route::compile_with(&b.level,&r,opts(true)).unwrap();
    let n=&p.native.as_ref().unwrap().segments[0].as_ref().unwrap().map.nodes[0];
    assert_eq!(n.next,crate::native_path_source::Cell{row:1,col:0});
    b.plans=vec![Some(p)];let u=uid as usize;
    b.world.mover[u].as_mut().unwrap().plan=0;b.world.mover[u].as_mut().unwrap().step=0;
    b.world.pos[u]=(Fp::ZERO,Fp::ZERO);b.world.native_cursor[u]=None;
    assert_eq!(b.remaining_distance(uid),Fp::from_int(4));
    r.motion_mode=1;
    assert_eq!(start_distance(&b.level,&r,true),Ok(2),"060112c3 FLY uses1 without Tile.moveCost");
}

#[test]
fn route_query_propagates_unknown_cost_instead_of_using_legacy_one() {
    let(mut b,_,mut r)=fixture();b.level.tiles[1].native_options=None;
    assert!(start_distance(&b.level,&r,true).unwrap_err().contains("Options.obstacleLike unknown"));
    assert_eq!(start_distance(&b.level,&r,false),Ok(2));
    b.level.tiles[1]=tile("tile_character",false);
    assert!(start_distance(&b.level,&r,true).unwrap_err().contains("controller+130"));
    r.motion_mode=1;assert_eq!(start_distance(&b.level,&r,true),Ok(2),"no invented controller query on FLY");
}

#[test]
fn runtime_route_producer_uses_ds4_bit_and_reports_unavailable_cost() {
    let(mut b,uid,r)=fixture();
    let template=b.world.enemy[uid as usize].unwrap().template as usize;
    b.level.summon_index.push(("move_cost_probe".into(),template));
    b.level.tiles[1].native_options.as_mut().unwrap().obstacle_like=true;
    let s=crate::nodes::RuntimeSummonSpec{snapshot_tile:false,source:crate::nodes::Role::Source,target:crate::nodes::Role::Target,
        host:None,key:"move_cost_probe".into(),motion:0,unharmful:true,always_count_as_killed:false,wait:Fp::ZERO,
        bound:crate::nodes::BbRef::Lit(Some(0.0)),bound_default:0.0,source_grid:None,target_grid:None,
        source_end:false,no_end:false,certain_offset:(0,0),avoid_highland:false,buffs:vec![],buffs_source:crate::nodes::Role::Source};
    for(legacy,want)in [(0,4)] {

        let old=b.plans.len();
        let _=b.summon_runtime_route(uid,r.start,r.end,&s,(Fp::ZERO,Fp::ZERO));
        assert_eq!(b.plans.len(),old+1,"actual runtime route creation");
        assert_eq!(b.plans[old].as_ref().unwrap().native.as_ref().unwrap().segments[0].as_ref().unwrap().map.nodes[0].distance,want);
    }
    b.level.tiles[1].native_options=None;
    let before=b.plans.len();
    assert!(b.summon_runtime_route(uid,r.start,r.end,&s,(Fp::ZERO,Fp::ZERO)).is_none());
    assert_eq!(b.plans.len(),before,"failed cost Host must not create a fallback route");
}

#[test]
fn real_battle_seed_produces_known_base_flags_without_changing_ordinary_distances() {
    let d=crate::c10o_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_t-4","rogue_2");
    let n=Battle::new(d,&snap,NullSink,false).unwrap();
    let old=Battle::new_with(d,&snap,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(n.level.tiles.iter().any(|t|move_cost(t)==Ok(1)));
    for(a,b)in n.plans.iter().zip(&old.plans){
        if let(Some(a),Some(b))=(a,b){
            for(a,b)in a.native.as_ref().unwrap().segments.iter().flatten().zip(b.native.as_ref().unwrap().segments.iter().flatten()){
                assert_eq!(a.map.nodes.iter().map(|n|n.distance).collect::<Vec<_>>(),b.map.nodes.iter().map(|n|n.distance).collect::<Vec<_>>());
            }
        }
    }
}
