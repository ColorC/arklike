//! Source branches of / and the real distance consumer.
//! Fractional Cursor getter remains A-1102, not certified by these tests.
use crate::battle::{Battle,BattleOpts};
use crate::data::{Cell,Checkpoint,Level,Route,Tile,TileKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::native_path_source::{self as source,Error,Host,Map,Node,Request};
use crate::route::{self,CompileOpts,RoutePlan};

#[derive(Default)]
struct Validity { calls:Vec<Option<usize>>, fail:Option<usize>, destroyed:Option<usize> }
impl Host<usize> for Validity {
    type Error=&'static str;
    fn tile_valid(&mut self,t:Option<usize>)->Result<bool,Self::Error> {
        self.calls.push(t);
        if t.is_some()&&t==self.fail {return Err("Unity Host missing");}
        Ok(t.is_some()&&t!=self.destroyed)
    }
    fn tile_at(&mut self,_:source::Cell)->Result<Option<usize>,Self::Error>{panic!("unexpected tile read")}
    fn passable(&mut self,_:usize,_:i32)->Result<bool,Self::Error>{panic!("unexpected passability read")}
    fn goto(&mut self,_:usize,_:Request,_:i32)->Result<bool,Self::Error>{panic!("unexpected goto")}
    fn move_cost(&mut self,_:usize)->Result<i32,Self::Error>{panic!("unexpected cost read")}
    fn obstacle_like(&mut self,_:usize)->Result<bool,Self::Error>{panic!("unexpected obstacle read")}
    fn node_goto_direction(&mut self,_:usize,_:i32,_:i32)->Result<bool,Self::Error>{panic!("unexpected direction")}
    fn node_goto_delta(&mut self,_:usize,_:i32,_:source::Cell)->Result<bool,Self::Error>{panic!("unexpected delta")}
}
fn sc(row:i32,col:i32)->source::Cell {source::Cell{row,col}}
fn map(w:i32,h:i32)->Map<usize> {
    let mut m=Map::new(w,h).unwrap();
    for(i,n)in m.nodes.iter_mut().enumerate(){
        *n=Node{pos:sc(i as i32/w,i as i32%w),tile:Some(i),next:sc(8,9),has_next:true,
            distance:i as i32+2,dist_to_final:90+i as i32,queued:true};
    }
    m
}
fn unchanged_fields(a:&Node<usize>,b:&Node<usize>) {
    assert_eq!((a.pos,a.tile,a.next,a.has_next,a.distance,a.queued),
        (b.pos,b.tile,b.next,b.has_next,b.distance,b.queued));
}

#[test]
fn complement_null_following_ignores_target_and_only_writes_valid_nodes() {
    let mut m=map(3,2);m.nodes[1].distance=-1;m.nodes[2].tile=None;
    let before=m.clone();let mut h=Validity{destroyed:Some(4),..Default::default()};
    source::complement_final_distance(&mut h,&mut m,None,sc(-50,99),3,2).unwrap();
    assert_eq!(m.nodes.iter().map(|n|n.dist_to_final).collect::<Vec<_>>(),vec![2,91,92,5,94,7]);
    assert_eq!(h.calls,vec![Some(0),None,Some(3),Some(4),Some(5)]);
    for(a,b)in m.nodes.iter().zip(&before.nodes){unchanged_fields(a,b);}
}

#[test]
fn complement_reads_unvalidated_following_final_field_and_wraps_add_w() {
    let mut next=map(2,2);next.nodes[3].distance=-1;next.nodes[3].tile=None;next.nodes[3].dist_to_final=-7;
    let mut m=map(2,1);m.nodes[0].distance=9;let mut h=Validity::default();
    source::complement_final_distance(&mut h,&mut m,Some(&next),sc(1,1),2,1).unwrap();
    assert_eq!(m.nodes.iter().map(|n|n.dist_to_final).collect::<Vec<_>>(),vec![2,-4]);
    assert_eq!(h.calls,vec![Some(0),Some(1)],"following Node does not call get_isValid");
    next.nodes[3].dist_to_final=i32::MAX;m.nodes[0].distance=2;
    source::complement_final_distance(&mut h,&mut m,Some(&next),sc(1,1),2,1).unwrap();
    assert_eq!(m.nodes[0].dist_to_final,i32::MIN+1);
}

#[test]
fn complement_reads_following_before_empty_owner_or_current_writes() {
    let next=map(1,1);let mut m=map(2,1);let mut h=Validity::default();
    for(w,ht)in [(2,1),(0,0)] {
        assert_eq!(source::complement_final_distance(&mut h,&mut m,Some(&next),sc(0,1),w,ht),Err(Error::Index));
        assert_eq!(m.nodes[0].dist_to_final,90);assert!(h.calls.is_empty());
    }
    source::complement_final_distance(&mut h,&mut m,None,sc(-1,-1),0,0).unwrap();
    assert!(h.calls.is_empty());
}

#[test]
fn complement_uses_owner_dimensions_and_preserves_prefix_on_array_error() {
    let mut m=map(1,2);let mut h=Validity::default();
    assert_eq!(source::complement_final_distance(&mut h,&mut m,None,sc(0,0),2,2),Err(Error::Index));
    assert_eq!(m.nodes[0].dist_to_final,2);assert_eq!(m.nodes[1].dist_to_final,91);
    let mut m=map(3,2);
    source::complement_final_distance(&mut h,&mut m,None,sc(0,0),2,1).unwrap();
    assert_eq!(m.nodes.iter().map(|n|n.dist_to_final).collect::<Vec<_>>(),vec![2,3,92,93,94,95]);
}

#[test]
fn complement_host_failure_keeps_row_major_writes_and_short_circuits_negative_distance() {
    let mut m=map(3,2);m.nodes[1].distance=-1;
    let mut h=Validity{fail:Some(3),..Default::default()};
    assert_eq!(source::complement_final_distance(&mut h,&mut m,None,sc(0,0),3,2),Err(Error::Host("Unity Host missing")));
    assert_eq!(h.calls,vec![Some(0),Some(2),Some(3)]);
    assert_eq!(m.nodes.iter().map(|n|n.dist_to_final).collect::<Vec<_>>(),vec![2,91,4,93,94,95]);
}

fn cell(row:i32,col:i32)->Cell {Cell{row,col}}
fn cp(ty:i64,row:i32,col:i32)->Checkpoint {
    Checkpoint{ty,cell:cell(row,col),time:Fp::ONE,reach_offset:(Fp::ZERO,Fp::ZERO),reach_distance:Fp::ZERO}
}
fn opts(native:bool)->CompileOpts {
    CompileOpts{teleport:true,hole_route:true,native_route:true,native_flying:true,
        native_no_grid:true,native_checkpoint:true,native_appear_turns:true,native_final_distance:native,native_tile_cost:false,native_tile_obstacle:false}
}
fn fixture()->(Battle<NullSink>,u32,Route) {
    let(mut b,uid)=crate::c21_tests::battle_with_enemy().expect("real data and enemy");
    b.level.width=4;b.level.height=4;b.level.blocked_edges.clear();
    b.level.tiles=(0..16).map(|_|Tile{key:"tile_road".into(),kind:TileKind::Plain,height_type:0,
        buildable:1,advanced_buildable_mask:1,passable_mask:3,player_side_mask:0,native_options:None,blackboard:vec![]}).collect();
    let r=Route{motion_mode:0,start:cell(0,0),end:cell(3,3),checkpoints:vec![cp(0,2,0),cp(0,2,2)],
        allow_diagonal:false,spawn_offset:(Fp::ZERO,Fp::ZERO),spawn_random_range:(Fp::ZERO,Fp::ZERO),
        visit_every_tile_center:false,visit_every_node_center:false,visit_every_check_point:true};
    (b,uid,r)
}
fn compile(l:&Level,r:&Route,native:bool)->RoutePlan{route::compile_with(l,r,opts(native)).unwrap()}
fn node(p:&RoutePlan,segment:usize,row:i32,col:i32)->&Node<usize>{
    let m=&p.native.as_ref().unwrap().segments[segment].as_ref().unwrap().map;
    &m.nodes[m.index::<()>(sc(row,col)).unwrap()]
}
fn same_non_distance_fields(a:&RoutePlan,b:&RoutePlan) {
    assert_eq!(a.refusals,b.refusals);
    for(a,b)in a.native.as_ref().unwrap().segments.iter().zip(&b.native.as_ref().unwrap().segments){
        match(a,b){
            (Some(a),Some(b))=>{
                assert_eq!(a.turns,b.turns);assert_eq!(a.target,b.target);
                for(a,b)in a.map.nodes.iter().zip(&b.map.nodes){unchanged_fields(a,b);}
            }
            (None,None)=>(),_=>panic!("map layout changed"),
        }
    }
}

#[test]
fn reconstruction_completes_each_map_once_and_real_consumer_does_not_double_count() {
    let(mut b,uid,mut r)=fixture();
    for motion in [0,1] {
        r.motion_mode=motion;
        let p=compile(&b.level,&r,true);let old=compile(&b.level,&r,false);
        same_non_distance_fields(&p,&old);
        assert_eq!((node(&p,0,0,0).distance,node(&p,0,0,0).dist_to_final),(2,6));
        assert_eq!(node(&p,1,2,0).dist_to_final,4);
        assert_eq!(node(&p,2,2,2).dist_to_final,2);
        assert_eq!(old.native.as_ref().unwrap().segments[0].as_ref().unwrap().remain_after,4);
        assert!(p.native.as_ref().unwrap().segments.iter().flatten().all(|s|s.remain_after==0));
        b.plans=vec![Some(p)];let u=uid as usize;
        b.world.mover[u].as_mut().unwrap().plan=0;b.world.mover[u].as_mut().unwrap().step=0;
        b.world.pos[u]=(Fp::ZERO,Fp::ZERO);b.world.native_cursor[u]=None;
        assert_eq!(b.remaining_distance(uid),Fp::from_int(6));
        // Existing A-1102 projection stays unchanged; only its integer input is restored.
        b.world.pos[u]=(Fp::ZERO,Fp::from_f32(0.25));
        assert_eq!(b.remaining_distance(uid),Fp::from_f32(5.75));
    }
}

#[test]
fn reconstruction_keeps_raw_first_appear_grid_across_waits_and_independent_turn_rollback() {
    let(b,_,mut r)=fixture();let mut first=cp(6,1,1);
    first.reach_offset=(Fp::from_int(7),Fp::from_int(-9));
    r.checkpoints=vec![cp(0,2,0),first,cp(1,0,0),cp(6,1,2),cp(5,0,0),cp(4,0,0)];
    for motion in [0,1] {
        r.motion_mode=motion;
        let p=compile(&b.level,&r,true);let old=compile(&b.level,&r,false);
        same_non_distance_fields(&p,&old);
        assert_eq!(node(&p,0,0,0).dist_to_final,6,"distance2 + following[first APPEAR].distance4");
        assert_eq!(p.native_remaining_distance(0,(Fp::ZERO,Fp::ZERO)),Some(Fp::from_int(6)));

        let turns_off=route::compile_with(&b.level,&r,CompileOpts{native_appear_turns:false,..opts(true)}).unwrap();
        assert_eq!(node(&turns_off,0,0,0).dist_to_final,6);
    }
}

#[test]
fn reconstruction_consumes_saved_appear_at_move_and_preserves_final_map() {
    let(b,_,mut r)=fixture();r.checkpoints=vec![cp(0,0,2),cp(0,2,2),cp(6,1,3)];
    let p=compile(&b.level,&r,true);
    assert_eq!(node(&p,1,0,2).dist_to_final,4);
    assert_eq!(node(&p,0,0,0).dist_to_final,6,"preceding MOVE reads current checkpoint grid");
    r.checkpoints.clear();
    let p=compile(&b.level,&r,true);let old=compile(&b.level,&r,false);
    same_non_distance_fields(&p,&old);
    for(a,b)in p.native.unwrap().segments[0].as_ref().unwrap().map.nodes.iter()
        .zip(&old.native.unwrap().segments[0].as_ref().unwrap().map.nodes){assert_eq!(a.dist_to_final,b.dist_to_final);}
}

#[test]
fn reconstruction_does_not_turn_negative_tail_into_global_unreachable() {
    let(mut b,_,mut r)=fixture();r.checkpoints=vec![cp(0,2,0),cp(6,1,1)];
    b.level.tiles[5].passable_mask=0;
    let p=compile(&b.level,&r,true);let old=compile(&b.level,&r,false);
    same_non_distance_fields(&p,&old);
    assert_eq!(node(&p,2,1,1).dist_to_final,-1);
    assert_eq!(node(&p,0,0,0).dist_to_final,1,"current distance2 plus raw tail -1");
    assert_eq!(node(&p,0,2,0).dist_to_final,-1,"target distance0 plus raw tail -1");
    assert_eq!(node(&p,0,1,1).dist_to_final,-1,"invalid current Node remains unchanged");
    assert_eq!(p.native_remaining_distance(0,(Fp::ZERO,Fp::ZERO)),Some(Fp::ONE));
    assert_eq!(old.native_remaining_distance(0,(Fp::ZERO,Fp::ZERO)),Some(Fp::from_int(-1)));
}

#[test]
fn battle_route_producer_receives_ds4_mask_for_authored_main_routes() {
    let d=crate::c10o_tests::data().expect("gamedata");
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_t-4","rogue_2");
    let n=Battle::new(d,&snap,NullSink,false).unwrap();
    let old=Battle::new_with(d,&snap,NullSink,false,BattleOpts{..Default::default()}).unwrap();
    let mut changed=0;
    for(a,b)in n.plans.iter().zip(&old.plans){
        let(Some(a),Some(b))=(a,b)else{continue};
        if a.native.is_none(){continue;}
        same_non_distance_fields(a,b);
        for(a,b)in a.native.as_ref().unwrap().segments.iter().flatten().zip(b.native.as_ref().unwrap().segments.iter().flatten()){
            assert_eq!(a.remain_after,0);
            changed+=a.map.nodes.iter().zip(&b.map.nodes).filter(|(a,b)|a.dist_to_final!=b.dist_to_final).count();
        }
    }
    assert!(changed>0,"production Battle compiler must use the bit");
}
