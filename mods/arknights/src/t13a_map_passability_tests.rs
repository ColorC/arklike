use crate::map_passability::{self as native,Maps};
use crate::data::Cell;

fn cell(row:i32,col:i32)->Cell{Cell{row,col}}
fn maps()->Maps{let mut m=Maps::uninitialized(3,2);m.initialize(|c|Ok([3,0,1,2,7,-1][(c.row*3+c.col)as usize])).unwrap();m}

#[test]
fn tile_passability_preserves_native_signed_test_and_masked_shift_count() {
    for mask in [0,1,2,3,4,7,-1,i32::MIN,i32::MAX] {for motion in -34i32..66 {
        let native_bit=1u32<<((motion as u32)&31);
        assert_eq!(native::is_passable(mask,motion),((mask as u32&native_bit)as i32)>0);
    }}
    assert!(!native::is_passable(-1,31));assert!(native::is_passable(-1,32));
}

#[test]
fn initialize_publishes_motion_major_row_major_fields_independent_of_route_data() {
    let mut m=Maps::uninitialized(3,2);let mut reads=vec![];
    m.initialize(|c|{reads.push(c);Ok(if c.col==0{1}else{2})}).unwrap();
    let row_major=vec![cell(0,0),cell(0,1),cell(0,2),cell(1,0),cell(1,1),cell(1,2)];
    assert_eq!(reads,[row_major.clone(),row_major].concat());
    assert_eq!(m.plane(0).unwrap().values,vec![true,false,false,true,false,false]);
    assert_eq!(m.plane(1).unwrap().values,vec![false,true,true,false,true,true]);
    assert!(m.get(2).unwrap_err().contains("motion index"));
}

#[test]
fn initialization_failure_keeps_the_already_published_plane_and_never_fills_unknown() {
    let mut m=Maps::uninitialized(2,1);let mut count=0;
    assert!(m.initialize(|_|{count+=1;if count==3{Err("Tile input missing".into())}else{Ok(1)}}).is_err());
    assert_eq!(m.plane(0).unwrap().values,vec![true,true]);assert!(m.get(1).unwrap().is_none());
    let mut m=Maps::uninitialized(1,1);m.planes.as_mut().unwrap().truncate(1);
    assert!(m.initialize(|_|Ok(3)).unwrap_err().contains("motion index"));
    assert_eq!(m.plane(0).unwrap().values,vec![true]);
    let mut m=Maps::uninitialized(-1,2);assert!(m.initialize(|_|panic!("no Tile read")).is_err());
}

#[test]
fn getter_preserves_null_and_bounds_while_invalid_grid_short_circuits_every_array_read() {
    let mut m=maps();assert_eq!(m.get(0).unwrap().unwrap().values.len(),6);
    for mode in [-1,2,31,i32::MAX] {assert!(m.get(mode).is_err());}
    m.planes.as_mut().unwrap()[0]=None;
    assert!(m.get(0).unwrap().is_none());assert!(m.check(0,cell(0,0)).unwrap_err().contains("inner array null"));
    m.planes=None;
    for c in [cell(-1,0),cell(0,-1),cell(2,0),cell(0,3)] {
        assert_eq!(m.check(i32::MIN,c),Ok(false));
    }
    assert!(m.get(0).unwrap_err().contains("outer array null"));
    assert!(m.check(0,cell(0,0)).is_err());
}

#[test]
fn update_writes_both_real_planes_and_preserves_walk_prefix_if_fly_is_unavailable() {
    let mut m=maps();let before=m.clone();m.update(cell(1,0),1).unwrap();
    assert_eq!(m.check(0,cell(1,0)),Ok(true));assert_eq!(m.check(1,cell(1,0)),Ok(false));
    for mode in 0..2 {for c in [cell(0,0),cell(0,1),cell(0,2),cell(1,1),cell(1,2)] {
        assert_eq!(m.check(mode,c),before.check(mode,c));
    }}
    m.planes.as_mut().unwrap()[1]=None;
    assert!(m.update(cell(0,0),0).unwrap_err().contains("inner array null"));
    assert_eq!(m.check(0,cell(0,0)),Ok(false));
    let mut m=maps();let mut small=Maps::uninitialized(1,1);small.initialize(|_|Ok(3)).unwrap();
    m.planes.as_mut().unwrap()[1]=small.planes.unwrap().remove(1);
    assert!(m.update(cell(1,2),0).unwrap_err().contains("row/col index"));
    assert_eq!(m.check(0,cell(1,2)),Ok(false));
    assert_eq!(m.plane(1).unwrap().values,vec![true]);
}

fn actor()->(crate::battle::Battle<crate::event::NullSink>,u32){
    let(mut b,u)=crate::c21_tests::battle_with_enemy().expect("gamedata/live enemy");
    // These branch tests explicitly exercise the isolated candidate.

    b.native_passability=Some(native::from_level(&b.level).unwrap());(b,u)
}

#[test]
fn actual_level_builder_uses_current_tile_values_without_hole_obstacle_or_build_filters() {
    let (mut b,_)=actor();let c=cell(0,0);
    b.level.tiles[0].key="unknown_source_class".into();b.level.tiles[0].kind=crate::data::TileKind::Hole;
    b.level.tiles[0].native_options=None;b.level.tiles[0].passable_mask=3;b.level.tiles[0].buildable=0;
    let m=native::from_level(&b.level).unwrap();assert_eq!(m.check(0,c),Ok(true));assert_eq!(m.check(1,c),Ok(true));
    b.level.tiles[0].passable_mask=1i64<<32;assert!(native::from_level(&b.level).unwrap_err().contains("int32"));
    b.level.tiles.pop();assert!(native::from_level(&b.level).unwrap_err().contains("Tiles2D shape"));
}

#[test]
fn battle_owns_cached_arrays_and_only_explicit_map_update_changes_them() {
    let(mut b,u)=actor();let c=cell(0,0);let old=b.native_check_passable(0,c).unwrap();
    b.level.tiles[0].passable_mask=if old{2}else{3};
    assert_eq!(b.native_check_passable(0,c),Ok(old),"getter must not rebuild the cache from Tile");
    b.update_native_passability(0).unwrap();assert_eq!(b.native_check_passable(0,c),Ok(!old));
    b.world.motion[u as usize].path_mode=0;b.world.motion[u as usize].mode=1;
    assert_eq!(b.movement_passability(u).unwrap().unwrap(),b.native_passable_values(0).unwrap());
    b.world.motion[u as usize].path_mode=1;b.world.motion[u as usize].mode=0;
    assert_eq!(b.movement_passability(u).unwrap().unwrap(),b.native_passable_values(1).unwrap());
    b.world.motion[u as usize].path_mode=2;
    assert!(b.movement_passability(u).unwrap_err().contains("motion index"));
}

#[test]
fn missing_or_malformed_map_never_becomes_an_all_false_plane_or_a_live_tile_fallback() {
    let(mut b,u)=actor();b.native_passability=None;
    assert!(b.native_passable_values(0).is_err());assert!(b.movement_passability(u).is_err());
    assert_eq!(b.native_check_passable(2,cell(-1,0)),Ok(false));
    let mut m=native::from_level(&b.level).unwrap();m.planes.as_mut().unwrap()[0].as_mut().unwrap().values.pop();
    b.native_passability=Some(m);assert!(b.native_passable_values(0).unwrap_err().contains("shape mismatch"));
}

fn patch()->crate::tile_build_options::BuildPatch {
    crate::tile_build_options::BuildPatch{owner_root:false,kill_unbuildable:false,buildable:Some(2),advanced:Some(2),height:None,
        passable:None,obstacle_like:None,restore:false}
}

#[test]
fn real_rewrite_node_refreshes_the_actual_cache_even_when_dirty_is_zero() {
    use crate::nodes::Op;use crate::systems::nodes::Ctx;
    let(mut b,_)=actor();let i=b.level.tiles.iter().position(|t|crate::tile_options::current(t).is_ok()).unwrap();
    let c=cell(i as i32/b.level.width,i as i32%b.level.width);let before=b.level.tiles[i].clone();
    let mask=before.passable_mask as i32;
    for mode in 0..2 {b.native_passability.as_mut().unwrap().planes.as_mut().unwrap()[mode].as_mut().unwrap().values[i]=!native::is_passable(mask,mode as i32);}
    let op=Op::RewriteTileBuildOptions(patch());
    assert!(b.run_list(&Ctx{tile:Some(c),..Default::default()},&[op]),"{:?}",b.refused);
    for mode in 0..2 {assert_eq!(b.native_check_passable(mode,c),Ok(native::is_passable(mask,mode)));}
    assert_eq!(b.level.tiles[i].native_options,before.native_options);
    assert_eq!((b.level.tiles[i].buildable,b.level.tiles[i].advanced_buildable_mask),(2,2));
}

#[test]
fn malformed_map_transaction_is_atomic_and_stays_refused_until_repaired() {
    use crate::nodes::Op;use crate::systems::nodes::Ctx;
    let(mut b,_)=actor();let i=b.level.tiles.iter().position(|t|crate::tile_options::current(t).is_ok()).unwrap();
    let c=cell(i as i32/b.level.width,i as i32%b.level.width);let before=b.level.tiles[i].clone();
    let original_maps=b.native_passability.clone();
    b.native_passability.as_mut().unwrap().planes.as_mut().unwrap()[1]=None;
    let action=Op::RewriteTileBuildOptions(patch());let cx=Ctx{tile:Some(c),..Default::default()};
    assert!(!b.run_list(&cx,&[action.clone()]));assert_eq!(b.level.tiles[i].buildable,before.buildable);
    assert_eq!(b.level.tiles[i].native_options,before.native_options);

    assert!(!b.run_list(&cx,&[action.clone()]));
    b.native_passability=original_maps;
    assert!(b.run_list(&cx,&[action.clone()]));

    b.native_passability=None;
    assert!(!b.run_list(&cx,&[action.clone(),Op::IfNot,Op::AlwaysNext]));
    assert!(!b.run_list(&cx,&[Op::IfElse{cond:Box::new(action),then:vec![],els:vec![Op::AlwaysNext]}]));
}

#[test]
fn default_construction_and_both_motion_queries_consume_the_native_map() {
    use crate::battle::{Battle,BattleOpts};
    let d=crate::c10o_tests::data().expect("gamedata");let s=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1","rogue_1");
    let b=Battle::new_with(d,&s,crate::event::NullSink,false,BattleOpts{..Default::default()}).unwrap();
    assert!(b.native_passability.is_some());
    let(mut b,u)=actor();let native=b.native_passability.clone();
    for mode in 0..2 {b.world.motion[u as usize].path_mode=mode;
        assert_eq!(b.movement_passability(u),Ok(Some(native.as_ref().unwrap().plane(mode as i32).unwrap().values.clone())));}
    assert_eq!(b.native_passability,native);
}

#[test]
fn actual_movement_refusal_keeps_the_taken_cursor_and_does_not_use_a_fallback_map() {
    let(mut b,e)=actor();let u=e as usize;let mv=b.world.mover[u].as_mut().unwrap();mv.step=0;mv.wait_until=None;
    let index=mv.plan as usize;let route=b.level.routes[index].as_ref().unwrap().clone();let start=route.start;
    let opts=crate::route::CompileOpts{native_route:true,native_flying:true,native_no_grid:true,
        native_checkpoint:true,teleport:true,hole_route:true,native_appear_turns:true,native_final_distance:true,
        native_tile_cost:false,native_tile_obstacle:false};
    b.plans[index]=Some(crate::route::compile_with(&b.level,&route,opts).unwrap());

    let pos=crate::steering::V2{x:start.col as f32,y:start.row as f32};
    b.world.pos[u]=(crate::fp::Fp::from_f32(pos.x),crate::fp::Fp::from_f32(pos.y));
    b.world.steer[u].as_mut().unwrap().pos=pos;
    b.world.native_cursor[u]=Some(crate::route::CursorState::new(b.level.width,b.level.height,pos));
    b.native_passability=None;let before=b.world.pos[u];
    assert!(!b.move_enemy(e));assert_eq!(b.world.pos[u],before);assert!(b.world.native_cursor[u].is_some());
    assert!(b.refused.iter().any(|(_,s)|s.contains("Map passability Host not installed")),"{:?}",b.refused);
}

#[test]
fn actual_conveyor_reads_the_cache_before_the_still_required_tile_type_mask() {
    use crate::controller_tick::{TileListener,UnitConveyorFlags};
    use crate::controller_tick::source::ConveyorSourceState;
    use crate::steering::V2;use crate::fp::Fp;
    let(mut b,e)=actor();let u=e as usize;
    let i=(0..b.level.tiles.len()).find(|&i|i as i32%b.level.width>0&&i as i32%b.level.width+1<b.level.width&&b.pass_ground[i]&&b.pass_ground[i+1]).unwrap();
    let row=i as i32/b.level.width;let col=i as i32%b.level.width;
    let pos=V2{x:col as f32,y:row as f32};b.world.pos[u]=(Fp::from_f32(pos.x),Fp::from_f32(pos.y));
    b.world.steer[u].as_mut().unwrap().pos=pos;b.world.motion[u].current_tile=Some(cell(row,col));b.world.blocked_by[u]=None;
    b.controller.tiles[i].listeners.push(TileListener::Conveyor{id:717,class:"ConveyorEnemyTileListener".into()});
    b.controller.sources.insert(717,ConveyorSourceState{has_locked_velocity:true,velocity_per_second:V2{x:0.3,y:0.0},
        applied_tiles:[i].into_iter().collect(),target_validator:None});
    b.controller.unit_flags.insert(e,UnitConveyorFlags{levitate:false,unbalanced:false,conveyor_immune:false});
    b.world.motion[u].path_mode=0;b.world.motion[u].mode=1;
    assert!(b.enemy_controller_tick_result(e).unwrap());
    let before=b.world.pos[u];
    b.native_passability.as_mut().unwrap().planes.as_mut().unwrap()[0].as_mut().unwrap().values.fill(false);
    b.controller.tile_type_masks.fill(None);
    assert!(b.enemy_controller_tick_result(e).unwrap_err().contains("TileTypesMask"));
    assert_eq!(b.world.pos[u],before,"live Tile bits and the FLY plane cannot bypass the cached WALK query");
}
