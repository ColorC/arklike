//!  signed virtual-cost predicate and its real smoothing consumer.
use crate::battle::{Battle,BattleOpts};
use crate::data::{Cell,Route,Tile,TileKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::native_path_source::{self as source,Host,Map,Node,Request};
use crate::route::{self,CompileOpts,CursorState,RoutePlan};
use crate::steering::V2;
use crate::tile_options::{Options,State};
use crate::tile_path_obstacle::{from_move_cost,is_obstacle_like};

fn catalog()->serde_json::Value{serde_json::from_str(crate::rule_data_str!("tile_obstacle.json")).unwrap()}
fn tile(key:&str,obstacle:bool)->Tile {
    let origin=Options{buildable:1,passable:3,obstacle_like:obstacle,advanced:1,height:0,force_height:true};
    Tile{key:key.into(),kind:TileKind::Plain,height_type:0,buildable:1,advanced_buildable_mask:1,passable_mask:3,
        player_side_mask:0,blackboard:vec![],native_options:Some(State{origin,physical_height:crate::tile_options::PhysicalHeight{base:Some(0.0f32.to_bits()),dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()},obstacle_like:obstacle,force_height:true,initialized:true})}
}
fn opts(native:bool)->CompileOpts {
    CompileOpts{teleport:true,hole_route:true,native_route:true,native_flying:true,native_no_grid:true,
        native_checkpoint:true,native_appear_turns:true,native_final_distance:true,native_tile_cost:true,native_tile_obstacle:native}
}
fn fixture()->(Battle<NullSink>,u32,Route) {
    let(mut b,uid)=crate::c21_tests::battle_with_enemy().expect("real game data");
    b.level.width=5;b.level.height=3;b.level.blocked_edges.clear();
    b.level.tiles=(0..15).map(|_|tile("tile_road",false)).collect();
    b.level.tiles[7].native_options.as_mut().unwrap().obstacle_like=true;
    let r=Route{motion_mode:0,start:Cell{row:1,col:0},end:Cell{row:1,col:4},checkpoints:vec![],allow_diagonal:true,
        visit_every_tile_center:false,visit_every_node_center:false,visit_every_check_point:true,
        spawn_offset:(Fp::ZERO,Fp::ZERO),spawn_random_range:(Fp::ZERO,Fp::ZERO)};
    (b,uid,r)
}
fn node(p:&RoutePlan)->&Node<usize>{&p.native.as_ref().unwrap().segments[0].as_ref().unwrap().map.nodes[5]}

#[test]
fn static_body_boundaries_and_signed_virtual_cost_comparison_are_locked() {
    let c=catalog();let m=&c["method"];
    assert_eq!(m["va"],"0x282ad14");assert_eq!(m["end"],"0x282adac");assert_eq!(m["size"],152);
    assert_eq!(m["asm"].as_array().unwrap().len(),38);
    let instruction=|va:&str|m["asm"].as_array().unwrap().iter().find(|i|i["va"]==va).unwrap();
    assert_eq!(instruction("0x282ad8c")["operands"],"x9, [x8, #0x240]");
    assert_eq!(instruction("0x282ad94")["mnemonic"],"blr");
    assert_eq!(instruction("0x282ad9c")["operands"],"w0, #0x3e7");
    assert_eq!(instruction("0x282ada0")["operands"],"w0, gt");
    assert_eq!(instruction("0x282ada8")["mnemonic"],"ret");
    assert_eq!(m["ordinary"]["comparison"],"signed_gt");
}

#[test]
fn virtual_cost_is_read_once_with_signed_threshold_and_error_propagation() {
    for(value,want)in [(i32::MIN,false),(-1,false),(0,false),(1,false),(999,false),(1000,true),(1_000_000,true),(i32::MAX,true)] {
        let mut calls=0;
        assert_eq!(from_move_cost::<&str>(||{calls+=1;Ok(value)}),Ok(want));assert_eq!(calls,1);
    }
    assert_eq!(from_move_cost(||Err::<i32,_>("cost Host missing")),Err("cost Host missing"));
}

#[test]
fn all_resolved_assets_use_their_virtual_override_without_passability_or_kind_guesses() {
    let mut base=0;let mut word=0;let mut hole=0;
    for input in catalog()["instances"].as_array().unwrap(){
        let key=input["key"].as_str().unwrap();
        if input["getter"]=="0x060113bc" {
            let mut t=tile(key,false);t.native_options=None;
            assert_eq!(is_obstacle_like(&t),Ok(true));hole+=1;
        }else if input["getter"]=="0x0601141d" {
            let mut t=tile(key,false);t.passable_mask=0;t.kind=TileKind::Hole;
            if crate::tiles::asset(key).unwrap().class=="WordTile" {
                assert!(is_obstacle_like(&t).unwrap_err().contains("controller+130"));word+=1;
            }else{
                assert_eq!(is_obstacle_like(&t),Ok(false),"passable0/kind Hole are not this virtual getter");
                t.native_options.as_mut().unwrap().obstacle_like=true;
                assert_eq!(is_obstacle_like(&t),Ok(true));base+=1;
            }
        }else{
            assert!(is_obstacle_like(&tile(key,false)).unwrap_err().contains("inheritance missing"));
        }
    }
    assert_eq!((base,word,hole),(110,2,1));
    let mut t=tile("tile_road",false);t.native_options=None;
    assert!(is_obstacle_like(&t).unwrap_err().contains("obstacleLike unknown"));
}

struct RayHost {tiles:Vec<Tile>,calls:usize}
impl Host<usize> for RayHost {
    type Error=String;
    fn tile_valid(&mut self,t:Option<usize>)->Result<bool,String>{Ok(t.is_some_and(|i|i<self.tiles.len()))}
    fn obstacle_like(&mut self,t:usize)->Result<bool,String>{self.calls+=1;is_obstacle_like(&self.tiles[t])}
    fn tile_at(&mut self,_:source::Cell)->Result<Option<usize>,String>{panic!("unexpected tile lookup")}
    fn passable(&mut self,_:usize,_:i32)->Result<bool,String>{panic!("unexpected mask lookup")}
    fn goto(&mut self,_:usize,_:Request,_:i32)->Result<bool,String>{panic!("unexpected goto")}
    fn move_cost(&mut self,_:usize)->Result<i32,String>{panic!("SPFA cost is not the virtual getter wrapper")}
    fn node_goto_direction(&mut self,_:usize,_:i32,_:i32)->Result<bool,String>{panic!("unexpected direction")}
    fn node_goto_delta(&mut self,_:usize,_:i32,_:source::Cell)->Result<bool,String>{panic!("unexpected delta")}
}

#[test]
fn node_validity_and_motion_gate_the_getter_before_missing_host_can_fail() {
    let mut h=RayHost{tiles:vec![tile("tile_road",false),tile("tile_character",false)],calls:0};
    let mut m=Map::new(2,1).unwrap();
    for(i,n)in m.nodes.iter_mut().enumerate(){n.tile=Some(i);n.distance=0;}
    let a=source::Cell{row:0,col:0};let z=source::Cell{row:0,col:1};
    h.tiles[0].passable_mask=0;
    assert!(source::rectangle(&mut h,&m,a,a,0).unwrap(),"Node validity and virtual cost, not !walkable");
    assert!(matches!(source::rectangle(&mut h,&m,a,z,0),Err(source::Error::Host(e)) if e.contains("controller+130")));
    h.calls=0;assert!(source::rectangle(&mut h,&m,a,z,1).unwrap());assert_eq!(h.calls,0);
    m.nodes[0].distance=-1;assert!(!source::rectangle(&mut h,&m,a,z,0).unwrap());assert_eq!(h.calls,0);
}

#[test]
fn native_smoothing_respects_cost_barrier_while_preserving_spfa_distances() {
    let(b,_,r)=fixture();let p=route::compile_with(&b.level,&r,opts(true)).unwrap();
    let old=route::compile_with(&b.level,&r,opts(false)).unwrap();
    assert_eq!((node(&p).distance,node(&old).distance),(6,6));
    assert_eq!(node(&old).next,source::Cell{row:1,col:4});
    assert_ne!(node(&p).next,node(&old).next,"old smoothing cut through cost1000 tile");
    let pos=V2{x:0.0,y:1.0};
    let mut a=CursorState::new(5,3,pos);let mut c=a.clone();
    // Both cursors may select the same final checkpoint; GetNextDirection
    // then reads that checkpoint's Node map for the actual movement vector.
    let direction=p.native.as_ref().unwrap().direction(0,pos,&mut a);
    let old_direction=old.native.as_ref().unwrap().direction(0,pos,&mut c);
    assert_ne!(direction,old_direction,"actual cursor consumes restored next map");
    assert_eq!(old_direction,V2{x:1.0,y:0.0});
    for(a,b)in p.native.unwrap().segments[0].as_ref().unwrap().map.nodes.iter()
        .zip(&old.native.unwrap().segments[0].as_ref().unwrap().map.nodes){
        assert_eq!((a.distance,a.dist_to_final,a.has_next),(b.distance,b.dist_to_final,b.has_next));
    }
}

#[test]
fn smoothing_propagates_unknown_cost_even_with_cost_generation_rolled_back_and_fly_skips_it() {
    let(mut b,_,mut r)=fixture();b.level.tiles[7]=tile("tile_character",false);
    let native=CompileOpts{native_tile_cost:false,..opts(true)};
    assert!(route::compile_with(&b.level,&r,native).unwrap_err().contains("controller+130"));
    assert!(route::compile_with(&b.level,&r,CompileOpts{native_tile_obstacle:false,..native}).is_ok());
    r.motion_mode=1;
    assert!(route::compile_with(&b.level,&r,native).is_ok(),"non-WALK does not call obstacle getter");
}

#[test]
fn runtime_route_creation_receives_the_obstacle_bit_independently_of_cost_generation() {
    let(mut b,uid,r)=fixture();let t=b.world.enemy[uid as usize].unwrap().template as usize;
    b.level.summon_index.push(("obstacle_probe".into(),t));
    let s=crate::nodes::RuntimeSummonSpec{snapshot_tile:false,source:crate::nodes::Role::Source,target:crate::nodes::Role::Target,
        host:None,key:"obstacle_probe".into(),motion:0,unharmful:true,always_count_as_killed:false,wait:Fp::ZERO,
        bound:crate::nodes::BbRef::Lit(Some(0.0)),bound_default:0.0,source_grid:None,target_grid:None,
        source_end:false,no_end:false,certain_offset:(0,0),avoid_highland:false,buffs:vec![],buffs_source:crate::nodes::Role::Source};
    let mut first=vec![];
    for mask in [0] {
        let n=b.plans.len();
        let _=b.summon_runtime_route(uid,r.start,r.end,&s,(Fp::ZERO,Fp::ZERO));
        assert_eq!(b.plans.len(),n+1);first.push(node(b.plans[n].as_ref().unwrap()).next);
    }
    assert_eq!(first.len(),1);assert_ne!(first[0],source::Cell{row:1,col:4});
}

#[test]
fn snapshot_seed_is_retained_when_only_obstacle_getter_still_needs_it() {
    let d=crate::c10o_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-1","rogue_2");
    let opts=BattleOpts{..Default::default()};
    let n=Battle::new_with(d,&snap,NullSink,false,opts).unwrap();
    assert!(n.level.tiles.iter().all(|t|crate::tile_options::current(t).is_err()));
    assert!(n.level.tiles.iter().any(|t|is_obstacle_like(t)==Ok(false)));
    let old=Battle::new_with(d,&snap,NullSink,false,BattleOpts{..opts}).unwrap();
    assert!(old.level.tiles.iter().all(|t|t.native_options.is_none()));
}
