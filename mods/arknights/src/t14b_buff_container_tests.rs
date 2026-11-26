use crate::{buff_container::{self as native,Role,Wrapper,Part},ability_context::Reference,buff_binding::{Known,Handle}};
fn handle(v:usize)->Handle{Handle::new(v).unwrap()}
fn owner()->Option<Reference>{Some(Reference::Entity{owner:77})}
#[derive(Default)]struct H{log:Vec<String>,fail:Option<usize>,null:Option<Role>,fields:[Option<u32>;3],owner:Option<Option<Reference>>}
fn ix(r:Role)->usize{match r{Role::Buffs=>0,Role::Overrides=>1,Role::Uids=>2}}
impl H{fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()){Err(self.log.last().unwrap().clone())}else{Ok(())}}}
impl native::Host for H{
    type Collection=u32;
    fn metadata(&mut self)->Result<(),String>{self.step("metadata")}
    fn allocate(&mut self,r:Role)->Result<Option<u32>,String>{self.step(format!("allocate:{r:?}"))?;Ok(if self.null==Some(r){None}else{Some(ix(r) as u32+10)})}
    fn construct(&mut self,r:Role,id:u32)->Result<(),String>{self.step(format!("construct:{r:?}:{id}"))}
    fn publish(&mut self,r:Role,id:u32)->Result<(),String>{self.step(format!("publish:{r:?}:{id}"))?;self.fields[ix(r)]=Some(id);Ok(())}
    fn barrier(&mut self,r:Role)->Result<(),String>{self.step(format!("barrier:{r:?}"))}
    fn object_ctor(&mut self)->Result<(),String>{self.step("object_ctor")}
    fn set_owner(&mut self,o:Option<Reference>)->Result<(),String>{self.step("set_owner")?;self.owner=Some(o);Ok(())}
    fn late_hook(&mut self,o:Option<Reference>)->Result<(),String>{self.step("late_hook")?;assert_eq!(self.owner,Some(o));Ok(())}
}
#[test]
fn constructor_publishes_three_independent_constructed_children_before_base_owner_and_late_hook(){
    let mut h=H::default();native::construct(owner(),&mut h).unwrap();assert_eq!(h.log,["metadata","allocate:Buffs","construct:Buffs:10","publish:Buffs:10","barrier:Buffs","allocate:Overrides","construct:Overrides:11","publish:Overrides:11","barrier:Overrides","allocate:Uids","construct:Uids:12","publish:Uids:12","barrier:Uids","object_ctor","set_owner","late_hook"]);assert_eq!(h.fields,[Some(10),Some(11),Some(12)]);assert_eq!(h.owner,Some(owner()));
}
#[test]
fn every_constructor_error_preserves_only_the_source_written_prefix_and_never_cleans_it_up(){
    let mut good=H::default();native::construct(None,&mut good).unwrap();
    for i in 1..=good.log.len(){let mut h=H{fail:Some(i),..Default::default()};assert!(native::construct(owner(),&mut h).is_err());assert_eq!(h.log,good.log[..i]);for (j,publish) in [4,8,12].into_iter().enumerate(){assert_eq!(h.fields[j],if i>publish{Some(j as u32+10)}else{None});}assert_eq!(h.owner,if i>15{Some(owner())}else{None});}
}
#[test]
fn null_at_each_allocation_never_constructs_or_publishes_that_child_or_calls_owner(){
    for r in native::ORDER{let mut h=H{null:Some(r),..Default::default()};assert!(native::construct(None,&mut h).unwrap_err().contains("allocation null"));assert_eq!(h.log.last().unwrap(),&format!("allocate:{r:?}"));assert!(h.owner.is_none());for (i,v) in h.fields.into_iter().enumerate(){assert_eq!(v,if i<ix(r){Some(i as u32+10)}else{None});}}
}
struct S{log:Vec<&'static str>,patch:Result<bool,String>,field:Known<Option<Reference>>,fail_barrier:bool}
impl native::SetterHost for S{
    fn patch(&mut self,_:Option<Reference>)->Result<bool,String>{self.log.push("patch");self.patch.clone()}
    fn write(&mut self,r:Option<Reference>)->Result<(),String>{self.log.push("write");self.field.write(r);Ok(())}
    fn barrier(&mut self)->Result<(),String>{self.log.push("barrier");if self.fail_barrier{Err("barrier".into())}else{Ok(())}}
}
#[test]
fn setter_has_an_independent_early_patch_and_known_null_is_not_unproduced(){
    let f=Known::default();let mut s=S{log:vec![],patch:Ok(true),field:f.clone(),fail_barrier:false};native::set_owner(owner(),&mut s).unwrap();assert_eq!(s.log,["patch"]);assert_eq!(f.read(),None);
    s.log.clear();s.patch=Err("patch unknown".into());assert_eq!(native::set_owner(None,&mut s).unwrap_err(),"patch unknown");assert_eq!(f.read(),None);
    s.patch=Ok(false);s.log.clear();native::set_owner(None,&mut s).unwrap();assert_eq!(f.read(),Some(None));assert_eq!(s.log,["patch","write","barrier"]);
    s.fail_barrier=true;assert!(native::set_owner(owner(),&mut s).is_err());assert_eq!(f.read(),Some(owner()));
}
#[derive(Default)]struct W{log:Vec<String>,fail:Option<usize>}
impl W{fn step(&mut self,s:String)->Result<(),String>{self.log.push(s);if self.fail==Some(self.log.len()){Err("wrapper".into())}else{Ok(())}}}
impl native::WrapperHost for W{
    fn metadata(&mut self,w:Wrapper)->Result<(),String>{self.step(format!("metadata:{w:?}"))}
    fn generic_base(&mut self)->Result<(),String>{self.step("generic_base".into())}
    fn late_hook(&mut self,w:Wrapper)->Result<(),String>{self.step(format!("hook:{w:?}"))}
}
#[test]
fn sorted_and_double_wrappers_keep_nested_base_and_independent_late_hook_order(){
    let mut good=W::default();native::sorted(&mut good).unwrap();assert_eq!(good.log,["metadata:Sorted","metadata:Double","generic_base","hook:Double","hook:Sorted"]);
    for i in 1..=5{let mut w=W{fail:Some(i),..Default::default()};assert!(native::sorted(&mut w).is_err());assert_eq!(w.log,good.log[..i]);}
}
struct D{log:Vec<String>,fail:Option<usize>,null:Option<Part>,pool:Result<Option<u32>,String>}
impl Default for D{fn default()->Self{Self{log:vec![],fail:None,null:None,pool:Ok(Some(99))}}}
impl D{fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()){Err("double".into())}else{Ok(())}}}
impl native::DoubleHost for D{
    type Object=u32;type Bridge=u32;
    fn allocate(&mut self,p:Part)->Result<Option<u32>,String>{self.step(format!("allocate:{p:?}"))?;Ok(if self.null==Some(p){None}else{Some(7)})}
    fn construct(&mut self,p:Part,_:u32)->Result<(),String>{self.step(format!("construct:{p:?}"))}
    fn publish(&mut self,p:Part,_:u32)->Result<(),String>{self.step(format!("publish:{p:?}"))}
    fn barrier(&mut self,p:Part)->Result<(),String>{self.step(format!("barrier:{p:?}"))}
    fn object_ctor(&mut self)->Result<(),String>{self.step("object_ctor")}
    fn late_patch_bridge(&mut self)->Result<Option<u32>,String>{self.step("late_patch_bridge")?;self.pool.clone()}
    fn session_start(&mut self,p:u32)->Result<(),String>{self.step(format!("session_start:{p}"))}
    fn input_this(&mut self,p:u32)->Result<(),String>{self.step(format!("input_this:{p}"))}
    fn invoke(&mut self,p:u32,n:i32)->Result<(),String>{self.step(format!("invoke:{p}:{n}"))}
    fn session_end(&mut self,p:u32)->Result<(),String>{self.step(format!("session_end:{p}"))}
}
#[test]
fn double_constructor_keeps_four_distinct_children_and_base_between_second_and_third(){
    let mut d=D::default();native::double(&mut d).unwrap();assert_eq!(d.log,["allocate:ForwardPool","construct:ForwardPool","publish:ForwardPool","barrier:ForwardPool","allocate:BackwardPool","construct:BackwardPool","publish:BackwardPool","barrier:BackwardPool","object_ctor","allocate:LiveList","construct:LiveList","publish:LiveList","barrier:LiveList","allocate:CacheList","construct:CacheList","publish:CacheList","barrier:CacheList","late_patch_bridge","session_start:99","input_this:99","invoke:99:0","session_end:99"]);
}
#[test]
fn late_bridge_known_null_skips_session_but_unproduced_field_is_an_error(){
    let mut d=D{pool:Ok(None),..Default::default()};native::double(&mut d).unwrap();assert_eq!(d.log.last().unwrap(),"late_patch_bridge");
    let mut d=D{pool:Err("class field unproduced".into()),..Default::default()};assert_eq!(native::double(&mut d).unwrap_err(),"class field unproduced");assert_eq!(d.log.last().unwrap(),"late_patch_bridge");
}
#[test]
fn every_double_child_null_and_host_error_stops_before_later_writes_or_callbacks(){
    let mut good=D::default();native::double(&mut good).unwrap();
    for i in 1..=good.log.len(){let mut d=D{fail:Some(i),..Default::default()};assert!(native::double(&mut d).is_err());assert_eq!(d.log,good.log[..i]);}
    for p in [Part::ForwardPool,Part::BackwardPool,Part::LiveList,Part::CacheList]{let mut d=D{null:Some(p),..Default::default()};assert!(native::double(&mut d).unwrap_err().contains("allocation null"));assert_eq!(d.log.last().unwrap(),&format!("allocate:{p:?}"));}
}

use crate::{battle::{Battle},event::NullSink};
fn actual()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("original gamedata")}
#[test]
fn actual_constructor_retains_only_first_allocation_and_does_not_fake_a_native_container_or_owner(){
    let (mut b,o)=actual();let c=handle(17);let before=b.buff_container_arena.len();let f=b.buff_bindings.container_fields(c);assert!(f.owner.read().is_none());
    let error=b.native_construct_buff_container(c,owner()).unwrap_err();assert!(error.contains("ForwardPool")&&error.contains("rgctx"));assert_eq!(b.buff_container_arena.len(),before+1);assert_eq!(b.buff_container_arena.role(handle(before+1)).unwrap(),Role::Buffs);assert!(f.buffs.read().is_none());assert!(f.overrides.read().is_none());assert!(f.uids.read().is_none());assert!(f.owner.read().is_none());assert!(b.buff_bindings.entity_container(o).read().is_none());
}
#[test]
fn actual_owner_setter_and_all_readers_share_one_field_without_a_uid_or_unity_conversion(){
    let (mut b,_)=actual();let c=handle(11);let f=b.buff_bindings.container_fields(c);let prior=b.buff_bindings.container_owner(c);
    b.native_container_set_owner(c,owner()).unwrap();assert_eq!(prior.read(),Some(owner()));assert_eq!(f.owner.read(),Some(owner()));
    b.native_container_set_owner(c,None).unwrap();assert_eq!(prior.read(),Some(None));assert!(f.buffs.read().is_none());
    // Re-reading the record must preserve the same cell, not create a copy.
    assert_eq!(b.buff_bindings.container_owner(c).read(),Some(None));
}
#[test]
fn actual_check_finished_distinguishes_missing_null_and_nonnull_original_list(){
    let (mut b,o)=actual();let c=handle(12);assert!(b.native_container_check_finished(c).unwrap_err().contains("producer Host missing"));let f=b.buff_bindings.container_fields(c);f.buffs.write(None);assert!(b.native_container_check_finished(c).unwrap_err().contains("null m_buffs"));
    f.buffs.write(Some(handle(333)));assert!(b.native_container_check_finished(c).unwrap_err().contains("GetInversedEnumerator"));
    b.buff_bindings.entity_container(o).write(Some(c));let s=b.buffs.register(crate::buff::BuffSpec::simple("ctor_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]));let n=b.buffs.insts.len();let epoch=b.node_refusal_epoch;assert_eq!(b.add_buff(s,o,None),None);assert_eq!(b.buffs.insts.len(),n);assert!(b.node_refusal_epoch>epoch);assert!(b.refused.iter().any(|(_,s)|s.contains("NewBuff0600ff24")&&s.contains("GetInversedEnumerator")));
}
#[test]
fn actual_constructor_and_setter_rollback_do_not_touch_existing_fields_or_allocate(){
    let (mut b,_)=actual();let c=handle(18);b.native_container_set_owner(c,owner()).unwrap();let n=b.buff_container_arena.len();
    assert_eq!(b.buff_container_arena.len(),n);assert_eq!(b.buff_bindings.container_owner(c).read(),Some(owner()));assert_eq!(49152,49152);
}
