//! Transaction control flow, including failures after actual native writes.
//! Test Map callbacks are explicit; they do not claim production route Hosts.
use crate::tile_options::Options;
use crate::tile_transaction::{self as tx,Batching,Host};
use std::collections::VecDeque;

fn options()->Options {Options{buildable:1,passable:3,obstacle_like:false,advanced:1,height:2,force_height:true}}
struct MapHost {
    cur:Options,origin:Options,planes:i32,dirty:i32,batches:VecDeque<Batching>,
    log:Vec<String>,costs:VecDeque<Result<i32,String>>,reachable:Result<bool,String>,
    fail:Option<String>,first_cost_mutation:Option<Options>,route_states:Vec<(i32,Options,i32)>,
}
impl MapHost {
    fn new(batches:&[Batching])->Self {let o=options();Self{cur:o,origin:o,planes:o.passable&3,dirty:0x40,
        batches:batches.iter().copied().collect(),log:vec![],costs:VecDeque::new(),reachable:Ok(true),
        fail:None,first_cost_mutation:None,route_states:vec![]}}
    fn call(&mut self,label:&str)->Result<(),String>{self.log.push(label.into());
        if self.fail.as_deref()==Some(label){Err(format!("missing {label} Host"))}else{Ok(())}}
}
impl Host for MapHost {
    fn passable(&mut self)->Result<i32,String>{self.call("passable")?;Ok(self.cur.passable)}
    fn buildable(&mut self)->Result<i32,String>{self.call("buildable")?;Ok(self.cur.buildable)}
    fn height(&mut self)->Result<i32,String>{self.call("height")?;Ok(self.cur.height)}
    fn move_cost(&mut self)->Result<i32,String>{
        self.call("cost")?;
        if let Some(o)=self.first_cost_mutation.take(){self.cur=o;}
        self.costs.pop_front().unwrap_or_else(||Ok(if self.cur.obstacle_like {1000}else{1}))
    }
    fn write_current(&mut self,o:Options)->Result<(),String>{self.call("write")?;self.cur=o;Ok(())}
    fn origin(&mut self)->Result<Options,String>{self.call("origin")?;Ok(self.origin)}
    fn update_passable_map(&mut self)->Result<(),String>{self.call("planes")?;self.planes=self.cur.passable&3;Ok(())}
    fn batching(&mut self)->Result<Batching,String>{self.call("batch")?;
        Ok(if self.batches.len()>1 {self.batches.pop_front().unwrap()}else{*self.batches.front().unwrap()})}
    fn accumulate_dirty(&mut self,dirty:i32)->Result<(),String>{self.call("accumulate")?;self.dirty|=dirty;Ok(())}
    fn update_routes(&mut self,motion:i32)->Result<(),String>{
        self.route_states.push((motion,self.cur,self.planes));self.call(&format!("route{motion}"))}
    fn check_all_routes_reachable(&mut self,avoid:bool)->Result<bool,String>{assert!(avoid);self.call("reachable")?;self.reachable.clone()}
}

#[test]
fn rewrite_reads_old_mask_before_vcall_but_captures_height_after_it() {
    let mut h=MapHost::new(&[Batching::Known(false)]);let mut callback=options();callback.height=17;callback.passable=0;
    h.first_cost_mutation=Some(callback);
    let mut next=options();next.height=99;next.force_height=false;next.buildable=2;
    assert_eq!(tx::rewrite(&mut h,next),Ok(0));
    assert_eq!(h.cur.height,17);assert!(!h.cur.force_height);assert_eq!(h.cur.passable,3);
    assert_eq!(h.log,vec!["passable","cost","height","write","cost","planes","batch"]);
    assert_eq!(h.origin,options());assert_eq!(h.dirty,0x40);
}

#[test]
fn immediate_rewrite_uses_original_dirty_bits_and_walk_before_fly() {
    for (mask,cost_change,expected) in [(7,false,0),(2,false,1),(1,false,2),(0,false,3),(3,true,1),(1,true,3),(-1,false,0)] {
        let mut h=MapHost::new(&[Batching::Known(false)]);let mut next=options();next.passable=mask;
        next.obstacle_like=cost_change;next.advanced=64;
        assert_eq!(tx::rewrite(&mut h,next),Ok(expected));
        assert_eq!(h.cur,next);assert_eq!(h.planes,mask&3);
        let calls=h.route_states.iter().map(|r|r.0).collect::<Vec<_>>();
        assert_eq!(calls,(0..2).filter(|bit|expected&(1<<bit)!=0).collect::<Vec<_>>());
        assert!(h.route_states.iter().all(|(_,o,p)|*o==next&&*p==mask&3));
        assert_eq!(h.origin,options());assert_eq!(h.dirty,0x40);
    }
}

#[test]
fn batch_accumulates_even_zero_and_try_update_skips_reachability() {
    for mask in [3,0] {
        let mut h=MapHost::new(&[Batching::Known(true)]);let mut next=options();next.passable=mask;
        assert_eq!(tx::try_update(&mut h,next,false,false,false),Ok(true));
        assert_eq!(h.dirty,0x40|((3^mask)&3));assert_eq!(h.cur,next);
        assert_eq!(&h.log[h.log.len()-3..],&["batch","accumulate","batch"]);
        assert!(h.route_states.is_empty());assert!(!h.log.iter().any(|s|s=="reachable"||s=="origin"));
    }
}

#[test]
fn try_update_reads_batching_again_after_rewrite_and_passes_true_to_check() {
    for (first,second,check) in [(false,false,true),(false,true,false),(true,false,true),(true,true,false)] {
        let mut h=MapHost::new(&[Batching::Known(first),Batching::Known(second)]);
        let mut next=options();next.passable=2;
        assert_eq!(tx::try_update(&mut h,next,false,false,false),Ok(true));
        assert_eq!(h.log.iter().filter(|s|s.as_str()=="batch").count(),2);
        assert_eq!(h.log.iter().any(|s|s=="reachable"),check);
        assert_eq!(h.log.iter().any(|s|s=="accumulate"),first);
        assert_eq!(h.route_states.len(),usize::from(!first));
    }
}

#[test]
fn keep_flags_only_replace_the_two_requested_fields_and_input_remains_a_value() {
    let mut h=MapHost::new(&[Batching::Known(false)]);h.cur.buildable=7;
    let mut next=options();next.passable=0;next.buildable=99;next.advanced=32;next.height=8;
    assert_eq!(tx::try_update(&mut h,next,true,false,true),Ok(true));
    assert_eq!((h.cur.passable,h.cur.buildable,h.cur.advanced,h.cur.height),(3,7,32,8));
    assert_eq!((next.passable,next.buildable),(0,99));
    assert_eq!(&h.log[..4],&["passable","buildable","passable","cost"]);
    assert!(!h.log.iter().any(|s|s=="reachable"||s=="origin"));
}

#[test]
fn unreachable_restores_origin_raw_then_original_dirty_routes_then_planes() {
    let mut h=MapHost::new(&[Batching::Known(false)]);
    h.cur.buildable=9;h.cur.advanced=64;
    h.origin=Options{passable:1,height:27,force_height:false,obstacle_like:true,..options()};
    let mut next=options();next.passable=0;next.buildable=2;next.height=11;
    h.reachable=Ok(false);
    assert_eq!(tx::try_update(&mut h,next,false,false,false),Ok(false));
    assert_eq!(h.cur,h.origin,"restore the full origin, including unforced height");
    assert_eq!(h.planes,1);assert_eq!(h.dirty,0x40);
    assert_eq!(h.route_states.iter().map(|r|r.0).collect::<Vec<_>>(),vec![0,1,0,1]);
    assert!(h.route_states[..2].iter().all(|(_,o,p)|*o==next&&*p==0));
    assert!(h.route_states[2..].iter().all(|(_,o,p)|*o==h.origin&&*p==0),"origin planes update is last");
    assert_eq!(&h.log[h.log.len()-5..],&["origin","write","route0","route1","planes"]);
}

#[test]
fn ignore_routes_does_not_skip_rewrite_map_updates_or_the_second_batch_read() {
    let mut h=MapHost::new(&[Batching::Known(false)]);let mut next=options();next.obstacle_like=true;
    h.reachable=Err("must remain unread".into());
    assert_eq!(tx::try_update(&mut h,next,false,true,false),Ok(true));
    assert_eq!(h.route_states.len(),1);assert_eq!(h.route_states[0].0,0);
    assert_eq!(&h.log[h.log.len()-3..],&["batch","route0","batch"]);
    assert!(!h.log.iter().any(|s|s=="reachable"));
}

#[test]
fn host_errors_keep_the_native_mutation_prefix_and_do_not_fake_false_rollback() {
    let mut next=options();next.passable=0;next.buildable=8;
    for (point,written,planes) in [("passable",false,3),("cost",false,3),("height",false,3),
        ("write",false,3),("planes",true,3),("batch",true,0),("route0",true,0),("route1",true,0),("reachable",true,0)] {
        let mut h=MapHost::new(&[Batching::Known(false)]);h.fail=Some(point.into());
        assert!(tx::try_update(&mut h,next,false,false,false).unwrap_err().contains(point));
        assert_eq!(h.cur,if written{next}else{options()},"{point}");assert_eq!(h.planes,planes,"{point}");
        assert!(!h.log.iter().any(|s|s=="origin"),"an unavailable Host is not ordinary unreachability");
    }
    let mut h=MapHost::new(&[Batching::Known(false)]);
    h.costs=VecDeque::from([Ok(1),Err("new virtual cost missing".into())]);
    assert!(tx::try_update(&mut h,next,false,false,false).is_err());assert_eq!(h.cur,next);assert_eq!(h.planes,3);
    let mut h=MapHost::new(&[Batching::Known(false)]);h.reachable=Ok(false);h.fail=Some("origin".into());
    assert!(tx::try_update(&mut h,next,false,false,false).is_err());assert_eq!(h.cur,next);assert_eq!(h.planes,0);
}

#[test]
fn unknown_batch_has_only_the_proven_zero_effect_quotient() {
    let mut h=MapHost::new(&[Batching::Unknown]);let mut next=options();next.passable=7;
    assert_eq!(tx::try_update(&mut h,next,false,false,false),Ok(true));
    assert_eq!(h.cur,next);assert_eq!(h.dirty,0x40);assert!(h.route_states.is_empty());
    let mut h=MapHost::new(&[Batching::Unknown]);next.passable=0;
    assert!(tx::try_update(&mut h,next,false,true,false).unwrap_err().contains("dispatch Host"));
    assert_eq!(h.cur,next);assert_eq!(h.planes,0,"kernel preserves prefix; production preflight is separate");
    assert_eq!(h.log.last().unwrap(),"batch");
    let mut h=MapHost::new(&[Batching::Known(true),Batching::Unknown]);
    assert!(tx::try_update(&mut h,next,false,false,false).unwrap_err().contains("reachability Host"));
    let mut h=MapHost::new(&[Batching::Known(true),Batching::Unknown]);
    assert_eq!(tx::try_update(&mut h,next,false,true,false),Ok(true));
}

#[test]
fn real_node_uses_transaction_and_rollback_preserves_earlier_contract() {

    use crate::c10o_tests::{data,field,top};
    use crate::nodes::Op;
    use crate::systems::nodes::Ctx;
    use serde_json::json;
    let d=data().expect("gamedata");let(mut b,u)=field(d,top(d,"char_102_texas",0),1);
    let cell=b.world.op[u as usize].as_ref().unwrap().tile;let i=(cell.row*b.level.width+cell.col)as usize;
    let body=crate::tiles::template_info("trap_murjet_passive").unwrap().body.as_ref().unwrap();
    let n=body["eventToActions"]["ON_BUFF_FINISH"][1].clone();
    let g=crate::nodes::compile("original_murjet_fragment",&json!({"eventToActions":{"ON_BUFF_FINISH":[n]}}),&|_|None,&|_|None).unwrap();
    let action=g.events[0].1[0].clone();let before=b.level.tiles[i].clone();
    let mut spec=crate::buff::BuffSpec::simple("original_murjet_fragment",crate::buff::SourceKind::Talent,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(g));let spec=b.buffs.register(spec);
    let id=b.add_buff(spec,u,Some(u)).unwrap();let cx=Ctx{buff:Some(id),..Default::default()};
    assert!(b.run_list(&cx,&[action.clone()]),"{:?}",b.refused);
    assert_eq!(b.level.tiles[i].advanced_buildable_mask,2);assert_eq!(b.level.tiles[i].native_options,before.native_options);
    // The earlier build-only path did not require a known full snapshot.
    // Default native execution refuses that missing prerequisite atomically.
    b.level.tiles[i].native_options=None;b.level.tiles[i].advanced_buildable_mask=1;
    assert!(!b.run_list(&cx,&[action.clone()]));
    assert_eq!(b.level.tiles[i].advanced_buildable_mask,1);

    assert!(b.run_list(&cx,&[action.clone()]));
    assert_eq!(b.level.tiles[i].advanced_buildable_mask,2);
    b.level.tiles[i].advanced_buildable_mask=1;

    assert!(!b.run_list(&cx,&[action.clone(),Op::IfNot,Op::AlwaysNext]));
    assert!(!b.run_list(&cx,&[Op::IfElse{cond:Box::new(action),then:vec![],els:vec![Op::AlwaysNext]}]));
    assert_eq!(b.level.tiles[i].advanced_buildable_mask,1);
}

#[test]
fn production_admission_refuses_dirty_and_unknown_cost_before_kernel_writes() {
    use crate::data::{Tile,TileKind};use crate::tile_options::{self,State};
    let make=|key:&str|Tile{key:key.into(),kind:TileKind::Plain,buildable:1,advanced_buildable_mask:1,
        passable_mask:3,height_type:2,player_side_mask:7,blackboard:vec![],
        native_options:Some(State{origin:options(),physical_height:crate::tile_options::PhysicalHeight{base:Some(0.0f32.to_bits()),dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()},obstacle_like:false,force_height:true,initialized:true})};
    let mut next=options();next.passable=0;next.buildable=2;
    for key in ["tile_road","tile_character","tile_reed","unknown"] {
        let mut tile=make(key);let before=tile.clone();
        assert!(tile_options::try_update_zero_dirty(&mut tile,next,false,true,false).is_err());
        assert_eq!(tile_options::current(&tile),tile_options::current(&before));assert_eq!(tile.native_options,before.native_options);
    }
    let mut tile=make("tile_road");next.passable=0;next.buildable=7;next.height=99;next.force_height=false;
    assert_eq!(tile_options::try_update_zero_dirty(&mut tile,next,true,false,true),Ok(true));
    let o=tile_options::current(&tile).unwrap();assert_eq!((o.passable,o.buildable,o.height,o.force_height),(3,1,2,false));
    assert_eq!(tile.native_options.unwrap().origin,options());
}
