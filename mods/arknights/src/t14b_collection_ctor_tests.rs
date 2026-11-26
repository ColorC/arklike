use crate::collection_ctor::{self as native,Class,Element,Kind};
use std::collections::BTreeMap;
#[derive(Default)]struct S{log:Vec<String>,fail:Option<usize>,null:bool,owners:Vec<u32>,fields:BTreeMap<u32,Option<u32>>}
impl S{fn normal()->Self{Self{owners:vec![3,4],..Default::default()}}fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()){Err("static host failure".into())}else{Ok(())}}}
impl native::StaticHost for S{
    type Class=u32;type ArrayClass=u64;type Array=u32;
    fn array_class(&mut self)->Result<u64,String>{self.step("array_class")?;Ok(99)}
    fn allocate(&mut self,c:u64,n:usize)->Result<Option<u32>,String>{self.step(format!("allocate:{c}:{n}"))?;Ok(if self.null{None}else{Some(17)})}
    fn field_owner(&mut self)->Result<u32,String>{self.step("field_owner")?;Ok(self.owners.remove(0))}
    fn publish(&mut self,c:u32,a:Option<u32>)->Result<(),String>{self.step(format!("publish:{c}:{a:?}"))?;self.fields.insert(c,a);Ok(())}
    fn barrier(&mut self,c:u32,a:Option<u32>)->Result<(),String>{self.step(format!("barrier:{c}:{a:?}"))}
}
#[test]
fn static_ctor_uses_array_type_and_fresh_field_owners_including_the_barrier_owner(){
    let mut h=S::normal();native::static_constructor(&mut h).unwrap();assert_eq!(h.log,["array_class","allocate:99:0","field_owner","publish:3:Some(17)","field_owner","barrier:4:Some(17)"]);assert_eq!(h.fields.get(&3),Some(&Some(17)));assert!(!h.fields.contains_key(&4));
}
#[test]
fn static_ctor_does_not_insert_a_null_guard_or_an_empty_array_substitute(){
    let mut h=S{null:true,..S::normal()};native::static_constructor(&mut h).unwrap();assert_eq!(h.fields.get(&3),Some(&None));assert_eq!(h.log.last().unwrap(),"barrier:4:None");
}
#[test]
fn each_static_failure_preserves_already_published_fields_without_retry_or_cleanup(){
    let mut good=S::normal();native::static_constructor(&mut good).unwrap();
    for i in 1..=good.log.len(){let mut h=S{fail:Some(i),..S::normal()};assert!(native::static_constructor(&mut h).is_err());assert_eq!(h.log,good.log[..i]);assert_eq!(h.fields.contains_key(&3),i>4);}
}
#[derive(Default)]struct H{log:Vec<String>,fail:Option<usize>,classes:Vec<u32>,null:bool,items:Option<Option<u32>>}
impl H{fn normal()->Self{Self{classes:vec![1,2],..Default::default()}}fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()){Err("instance host failure".into())}else{Ok(())}}}
impl native::Host for H{
    type Class=u32;type Array=u32;
    fn object_ctor(&mut self)->Result<(),String>{self.step("object_ctor")}
    fn class(&mut self)->Result<u32,String>{self.step("class")?;Ok(self.classes.remove(0))}
    fn initialize(&mut self,c:u32)->Result<(),String>{self.step(format!("initialize:{c}"))}
    fn empty(&mut self,c:u32)->Result<Option<u32>,String>{self.step(format!("empty:{c}"))?;Ok(if self.null{None}else{Some(c+20)})}
    fn items(&mut self,a:Option<u32>)->Result<(),String>{self.step(format!("items:{a:?}"))?;self.items=Some(a);Ok(())}
    fn barrier(&mut self,a:Option<u32>)->Result<(),String>{self.step(format!("barrier:{a:?}"))}
}
#[test]
fn instance_ctor_reloads_class_after_initialization_and_never_copies_the_first_static(){
    let mut h=H::normal();native::construct(&mut h).unwrap();assert_eq!(h.log,["object_ctor","class","initialize:1","class","empty:2","items:Some(22)","barrier:Some(22)"]);assert_eq!(h.items,Some(Some(22)));
}
#[test]
fn known_null_static_is_written_while_unavailable_static_stops_the_source_prefix(){
    let mut h=H{null:true,..H::normal()};native::construct(&mut h).unwrap();assert_eq!(h.items,Some(None));assert_eq!(h.log.last().unwrap(),"barrier:None");
    let mut h=H{fail:Some(5),..H::normal()};assert!(native::construct(&mut h).is_err());assert_eq!(h.items,None);assert!(!h.log.iter().any(|s|s.starts_with("barrier")));
}
#[test]
fn every_instance_error_preserves_the_exact_prefix_and_no_completed_write_is_rolled_back(){
    let mut good=H::normal();native::construct(&mut good).unwrap();
    for i in 1..=good.log.len(){let mut h=H{fail:Some(i),..H::normal()};assert!(native::construct(&mut h).is_err());assert_eq!(h.log,good.log[..i]);assert_eq!(h.items.is_some(),i>6);}
}

use crate::{battle::{Battle},buff_container::{Part,Role},buff_binding::Handle,event::NullSink};
fn actual()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("original gamedata")}
fn handle(v:usize)->Handle{Handle::new(v).unwrap()}
#[test]
fn actual_two_owned_lists_share_the_original_static_array_but_keep_distinct_unknown_scalar_fields(){
    let (mut b,_)=actual();let a=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);let c=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);let before=b.collection_ctor_arena.array_count();b.native_construct_collection(a).unwrap();b.native_construct_collection(c).unwrap();
    let x=b.collection_ctor_arena.get(a).unwrap();let y=b.collection_ctor_arena.get(c).unwrap();let arr=x.items.read().unwrap().unwrap();assert_eq!(y.items.read(),Some(Some(arr)));assert_eq!(b.collection_ctor_arena.array_count(),before+1);assert_eq!(b.collection_ctor_arena.array(arr).unwrap(),native::Array{element:Element::BuffPtr,length:0});
    assert!(x.size.read().is_none()&&x.version.read().is_none()&&y.size.read().is_none()&&y.version.read().is_none());
    assert_eq!(b.collection_ctor_arena.statics(Class::EmptyArray(Element::BuffPtr)).empty.read(),None); // List's own field is distinct
}
#[test]
fn actual_instance_reconstruction_reads_the_existing_static_and_does_not_rebuild_or_seed_counts(){
    let (mut b,_)=actual();let id=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);b.native_construct_collection(id).unwrap();let f=b.collection_ctor_arena.get(id).unwrap();let arr=f.items.read();let n=b.collection_ctor_arena.array_count();f.items.write(None);b.native_construct_collection(id).unwrap();assert_eq!(f.items.read(),arr);assert_eq!(b.collection_ctor_arena.array_count(),n);assert!(f.size.read().is_none());
}
#[test]
fn actual_stack_reference_arguments_remain_separate_and_refuse_the_unread_emptyarray_body(){
    let (mut b,_)=actual();for e in [Element::ForwardBuffEnumerator,Element::BackwardBuffEnumerator]{let id=b.collection_ctor_arena.allocate(Kind::Stack,e);let err=b.native_construct_collection(id).unwrap_err();assert!(err.contains("EmptyArray")&&err.contains("rgctx")&&err.contains("need-bodies"));assert!(b.collection_ctor_arena.get(id).unwrap().items.read().is_none());assert!(!b.collection_ctor_arena.statics(Class::EmptyArray(e)).initialized);}
    assert_eq!(b.collection_ctor_arena.array_count(),0);
}
#[test]
fn actual_double_prefix_retains_the_typed_first_stack_but_publishes_neither_parent_field(){
    let (mut b,o)=actual();let objects=b.collection_ctor_arena.object_count();let roots=b.buff_container_arena.len();let c=handle(24);assert!(b.native_construct_buff_container(c,Some(crate::ability_context::Reference::Entity{owner:o})).unwrap_err().contains("EmptyArray"));assert_eq!(b.buff_container_arena.len(),roots+1);assert_eq!(b.collection_ctor_arena.object_count(),objects+1);
    let f=b.buff_container_arena.double_fields(handle(roots+1)).unwrap();for p in [Part::ForwardPool,Part::BackwardPool,Part::LiveList,Part::CacheList]{assert!(f.field(p).read().is_none());}assert!(b.buff_bindings.container_fields(c).buffs.read().is_none());assert!(b.buff_bindings.container_owner(c).read().is_none());
}
#[test]
fn actual_owned_class_scope_and_explicit_rollback_do_not_succeed_or_mutate_items(){
    let (mut b,_)=actual();let id=b.collection_ctor_arena.allocate(Kind::List,Element::ForwardBuffEnumerator);assert!(b.native_construct_collection(id).unwrap_err().contains("closed argument"));assert!(b.collection_ctor_arena.get(id).unwrap().items.read().is_none());
    let id=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);assert!(b.collection_ctor_arena.get(id).unwrap().items.read().is_none());assert_eq!(b.collection_ctor_arena.array_count(),0);assert_eq!(49152,49152);
}
#[test]
fn sorted_child_field_storage_uses_its_own_receiver_and_never_aliases_container_owner(){
    let (mut b,_)=actual();let list=b.buff_container_arena.allocate(Role::Buffs);let f=b.buff_container_arena.double_fields(list).unwrap();let id=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);f.live.write(Some(id));assert_eq!(b.buff_container_arena.double_fields(list).unwrap().live.read(),Some(Some(id)));assert!(f.forward.read().is_none()&&f.cache.read().is_none());assert!(b.buff_bindings.container_owner(list).read().is_none());
    let map=b.buff_container_arena.allocate(Role::Uids);assert!(b.buff_container_arena.double_fields(map).is_err());
}
