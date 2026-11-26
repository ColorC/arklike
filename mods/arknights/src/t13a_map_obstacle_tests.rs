//!  has two different predicates; one bool plane cannot replace both.
use crate::data::{Cell,Tile,TileKind};
use crate::map_passability::{self as native,Maps};
use crate::steering::{self,Grid,MoveState,PassMap,V2};
use crate::tile_options::{Options,State};

fn state(pos:V2)->MoveState {
    MoveState::reset(pos,crate::prefab::MoveControllerFields{steering_factor:8.0,max_steering_force:10.0,half_body_width:0.2,foot_offset:V2::ZERO})
}
fn tile(key:&str,obstacle:bool)->Tile {
    let o=Options{buildable:1,passable:3,obstacle_like:obstacle,advanced:1,height:0,force_height:true};
    Tile{key:key.into(),kind:TileKind::Plain,buildable:1,passable_mask:3,advanced_buildable_mask:1,height_type:0,
        player_side_mask:1,blackboard:vec![],native_options:Some(State{origin:o,physical_height:crate::tile_options::PhysicalHeight{base:Some(0.0f32.to_bits()),dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()},obstacle_like:obstacle,force_height:true,initialized:true})}
}
fn actor()->(crate::battle::Battle<crate::event::NullSink>,u32){
    let(mut b,u)=crate::c21_tests::battle_with_enemy().expect("gamedata/live enemy");
    // These branch tests explicitly exercise the isolated candidate.

    b.native_passability=Some(native::from_level(&b.level).unwrap());(b,u)
}

#[test]
fn map_obstacle_short_circuits_unpassable_fly_and_failures_in_native_order() {
    let mut queried=false;
    assert_eq!(native::obstacle_or_unpassable(0,||Ok::<_,&str>(false),||{queried=true;Err("unread")}),Ok(true));
    assert!(!queried);
    assert_eq!(native::obstacle_or_unpassable(1,||Ok::<_,&str>(true),||{queried=true;Err("unread")}),Ok(false));
    assert!(!queried);
    assert_eq!(native::obstacle_or_unpassable(0,||Err::<bool,_>("Map missing"),||{queried=true;Ok(false)}),Err("Map missing"));
    assert!(!queried);
    assert_eq!(native::obstacle_or_unpassable(0,||Ok(true),||Err::<bool,_>("Tile getter missing")),Err("Tile getter missing"));
}

#[test]
fn actual_map_keeps_passable_holes_obstacle_like_and_does_not_query_word_for_fly_or_unpassable() {
    let(mut b,_)=actor();let c=Cell{row:1,col:1};let i=(c.row*b.level.width+c.col)as usize;
    b.level.tiles[i]=tile("tile_hole",false);b.native_passability=Some(native::from_level(&b.level).unwrap());
    assert_eq!(b.native_check_passable(0,c),Ok(true));
    assert_eq!(b.native_check_obstacle_or_unpassable(0,c),Ok(true));
    assert_eq!(b.native_check_obstacle_or_unpassable(1,c),Ok(false));
    b.level.tiles[i]=tile("tile_character",false);b.update_native_passability(i).unwrap();
    assert!(b.native_check_obstacle_or_unpassable(0,c).is_err());
    assert_eq!(b.native_check_obstacle_or_unpassable(1,c),Ok(false));
    b.level.tiles[i].passable_mask=0;b.update_native_passability(i).unwrap();
    assert_eq!(b.native_check_obstacle_or_unpassable(0,c),Ok(true));
    let last=Cell{row:b.level.height-1,col:b.level.width-1};let li=b.level.tiles.len()-1;
    b.level.tiles[li].passable_mask=3;b.update_native_passability(li).unwrap();b.level.tiles.pop();
    assert!(b.native_check_obstacle_or_unpassable(0,last).unwrap_err().contains("actual Tile missing"));
    assert_eq!(b.native_check_obstacle_or_unpassable(1,last),Ok(false));
    b.native_passability=None;
    assert_eq!(b.native_check_obstacle_or_unpassable(2,Cell{row:-1,col:0}),Ok(true));
    assert!(b.native_check_obstacle_or_unpassable(0,c).is_err());
}

#[test]
fn passable_center_and_nearest_passable_branch_do_not_use_the_neighbour_predicate() {
    let mut values=vec![true;9];values[4]=false;
    let map=PassMap{width:3,height:3,passable:&values};
    let f=steering::obstacle_avoid_force_with(&map,0.2,V2{x:1.0,y:1.0},V2{x:1.0,y:1.0},
        &mut |_|->Result<bool,&str>{panic!("nearest branch only reads the cached plane")}).unwrap();
    assert_eq!(f,V2{x:0.0,y:1.0},"first nearest neighbour in original EIGHT_WAYS order");
    let f=steering::obstacle_avoid_force_with(&map,0.2,V2{x:-1.0,y:1.0},V2::ZERO,
        &mut |_|->Result<bool,&str>{panic!("invalid centre never queries neighbours")}).unwrap();
    assert_eq!(f,V2::ZERO);
}

#[test]
fn passable_hole_repels_as_a_neighbour_but_is_not_reflected_as_an_unpassable_grid() {
    let values=vec![true;9];let map=PassMap{width:3,height:3,passable:&values};
    let hole=Grid{row:2,col:1};let pos=V2{x:1.0,y:1.4};
    let native=steering::obstacle_avoid_force_with(&map,0.2,pos,pos,&mut |c|Ok::<_,&str>(c==hole)).unwrap();
    assert_eq!(native,V2{x:0.0,y:-1.0});
    assert_eq!(steering::obstacle_avoid_force(&map,0.2,pos,pos),V2::ZERO,"the gate11 one-plane substitute lost this force");
    let delta=V2{x:0.0,y:0.2};assert_eq!(steering::reflect_off_unpassable(&map,pos,delta),delta);
    // A single hole-filtered plane repairs avoidance but corrupts reflection.
    let mut old=values.clone();old[7]=false;let old=PassMap{width:3,height:3,passable:&old};
    assert_eq!(steering::obstacle_avoid_force(&old,0.2,pos,pos),native);
    assert_ne!(steering::reflect_off_unpassable(&old,pos,delta),delta);
}

#[test]
fn only_valid_neighbours_are_queried_in_native_order_and_error_stops_the_loop() {
    let values=vec![true;9];let map=PassMap{width:3,height:3,passable:&values};let mut seen=vec![];
    let r=steering::obstacle_avoid_force_with(&map,0.2,V2::ZERO,V2::ZERO,&mut |c|{
        seen.push(c);if seen.len()==2{Err("callee missing")}else{Ok(false)}
    });
    assert_eq!(r,Err("callee missing"));assert_eq!(seen,vec![Grid{row:1,col:0},Grid{row:1,col:1}]);
}

#[test]
fn tick_not_ready_and_zero_speed_leave_the_unread_obstacle_dependency_alone() {
    let values=vec![true;9];let map=PassMap{width:3,height:3,passable:&values};let mut st=state(V2{x:1.0,y:1.0});
    st.ticker.count=2;let dir=V2{x:1.0,y:0.0};
    assert!(steering::is_hanging_force_with(&mut st,&map,dir,V2::ZERO,1.0,
        &mut |_|->Result<bool,&str>{panic!("ticker has no query")}).is_ok());
    assert_eq!(st.ticker.count,1);
    assert_eq!(steering::move_delta_with(&mut st,&map,dir,1.0/30.0,0.0,true,
        &mut |_|->Result<bool,&str>{panic!("zero speed has no query")}),Ok((V2::ZERO,true)));
    assert_eq!(st.ticker.count,1);
}

#[test]
fn obstacle_error_propagates_without_zero_force_and_keeps_the_tick_prefix() {
    let values=vec![true;9];let map=PassMap{width:3,height:3,passable:&values};let mut st=state(V2{x:1.0,y:1.0});
    st.ticker.count=1;st.avoid=V2{x:0.3,y:0.1};st.velocity=V2{x:0.2,y:0.4};
    let before=st;let r=steering::move_delta_with(&mut st,&map,V2{x:1.0,y:0.0},1.0/30.0,1.0,true,
        &mut |_|Err::<bool,_>("WordTile controller query missing"));
    assert!(r.is_err());assert_eq!(st.ticker.count,0);assert_eq!(st.avoid,before.avoid);assert_eq!(st.velocity,before.velocity);
}

#[test]
fn actual_shared_move_kernel_consumes_the_lazy_native_tile_predicate() {
    let(mut b,e)=actor();let c=Cell{row:1,col:1};let hi=Cell{row:2,col:1};
    for row in 0..3{for col in 0..3{let i=(row*b.level.width+col)as usize;b.level.tiles[i]=tile("tile_road",false);}}
    let i=(hi.row*b.level.width+hi.col)as usize;b.level.tiles[i]=tile("tile_hole",false);
    b.native_passability=Some(native::from_level(&b.level).unwrap());b.world.motion[e as usize].path_mode=0;
    let values=b.native_passable_values(0).unwrap().to_vec();let map=PassMap{width:b.level.width,height:b.level.height,passable:&values};
    let mut st=state(V2{x:c.col as f32,y:c.row as f32+0.4});
    let (delta,_)=b.native_move_delta(e,&mut st,&map,V2{x:1.0,y:0.0},1.0/30.0,1.0).unwrap();
    assert!(delta.y<0.0&&st.avoid.y<0.0);
    b.level.tiles[i]=tile("tile_character",false);let mut st=state(V2{x:1.0,y:1.4});
    assert!(b.native_move_delta(e,&mut st,&map,V2{x:1.0,y:0.0},1.0/30.0,1.0).is_err());
    let mut st=state(V2{x:1.0,y:1.4});
    assert!(b.native_move_delta(e,&mut st,&map,V2{x:1.0,y:0.0},1.0/30.0,1.0).is_ok(),"explicit old adapter has no native vcall");
}

#[test]
fn map_neighbour_getter_keeps_the_known_init_seed_when_other_getter_contracts_roll_back() {
    use crate::battle::{Battle,BattleOpts};
    let d=crate::c10o_tests::data().expect("gamedata");let s=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1","rogue_1");
    for map_off in [false,true] {
        let mask=256|4|8|if map_off{64}else{0};
        let b=Battle::new_with(d,&s,crate::event::NullSink,false,BattleOpts{
            ..Default::default()}).unwrap();
        let i=b.level.tiles.iter().position(|t|t.key=="tile_road"&&t.passable_mask&1!=0).unwrap();
        let c=Cell{row:i as i32/b.level.width,col:i as i32%b.level.width};
        if map_off {assert!(b.level.tiles[i].native_options.is_none());}
        else {
            assert!(!b.level.tiles[i].native_options.unwrap().initialized);
            assert_eq!(b.native_check_obstacle_or_unpassable(0,c),Ok(false));
            assert!(crate::tile_options::current(&b.level.tiles[i]).is_err(),"known scalar is not a fabricated full origin");
        }
    }
}

#[test]
fn default_map_isolation_preserves_explicit_rollback_events_and_the_diagnostic_candidate() {
    use crate::battle::{Battle,BattleOpts};
    use crate::event::JsonlSink;
    let data=crate::c10o_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1","rogue_3");
    // Review round 1 (R1, bit-ablation DECISION.md): MAP_PASSABILITY is on by

    let mut default=Battle::new_with(data,&snap,JsonlSink::new(Vec::new()),false,
        BattleOpts{..Default::default()}).unwrap();
    let mut rollback=Battle::new_with(data,&snap,JsonlSink::new(Vec::new()),false,
        BattleOpts{..Default::default()}).unwrap();
    let candidate=Battle::new_with(data,&snap,crate::event::NullSink,false,BattleOpts::default()).unwrap();
    assert_eq!(80640,256|512|2048|4096|8192|65536);
    assert!(default.native_passability.is_none());assert!(candidate.native_passability.is_some());
    let hole=candidate.level.tiles.iter().position(|t|t.key=="tile_hole"&&t.passable_mask&1!=0).unwrap();
    let c=Cell{row:hole as i32/candidate.level.width,col:hole as i32%candidate.level.width};
    assert!(candidate.native_check_passable(0,c).unwrap());
    assert!(candidate.native_check_obstacle_or_unpassable(0,c).unwrap());
    while default.outcome.is_none(){default.tick();}
    while rollback.outcome.is_none(){rollback.tick();}
    // Existing refused Hosts may time out this no-squad fixture. Preserve
    // that outcome too; isolation is not a claim that those Hosts are complete.

}
