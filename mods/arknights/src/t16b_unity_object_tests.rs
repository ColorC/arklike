//! Original ARM branch expectations. Scripted Host traces are not a CLR oracle.
use crate::{unity_object::{self as n,Host,Key},buff_binding::Handle};
use std::collections::{BTreeMap,VecDeque};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
struct H{log:Vec<String>,flags:BTreeMap<u32,u8>,ptrs:BTreeMap<Handle,u64>,fail:usize,classes:VecDeque<(Handle,u64)>}
impl H{
 fn new()->Self{Self{log:vec![],flags:BTreeMap::from([(n::EQUAL,1),(n::NOT_EQUAL,1),(n::IMPLICIT,1),(n::COMPARE,1)]),ptrs:BTreeMap::from([(id(1),0),(id(2),u64::MAX)]),fail:0,classes:VecDeque::new()}}
 fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("child failure".into())}else{Ok(())}}
}
impl Host for H{
 fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;Ok(self.flags[&t])}
 fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("metadata:{s:x}"))}
 fn publish_once(&mut self,t:u32)->Result<(),String>{self.step(format!("publish:{t:x}"))?;self.flags.insert(t,1);Ok(())}
 fn class(&mut self)->Result<(),String>{self.step("class")?;if let Some((o,p))=self.classes.pop_front(){self.ptrs.insert(o,p);}Ok(())}
 fn cached_ptr(&mut self,o:Handle)->Result<u64,String>{self.step(format!("ptr:{o}"))?;self.ptrs.get(&o).copied().ok_or("unproduced ptr".into())}
}
#[test]fn every_operator_and_compare_have_independent_bit0_metadata(){
 for t in [n::EQUAL,n::NOT_EQUAL,n::IMPLICIT,n::COMPARE]{for raw in [0,2,254]{let mut h=H::new();h.flags.insert(t,raw);n::entry(t,&mut h).unwrap();assert_eq!(h.log,[format!("once:{t:x}"),"metadata:c6a0560".into(),format!("publish:{t:x}")]);assert_eq!(h.flags[&t],1);}
  for raw in [1,3,255]{let mut h=H::new();h.flags.insert(t,raw);n::entry(t,&mut h).unwrap();assert_eq!(h.log,[format!("once:{t:x}")]);assert_eq!(h.flags[&t],raw);}}
}
#[test]fn compare_both_null_still_enters_but_never_initializes_class(){
 let mut h=H::new();h.flags.insert(n::COMPARE,0);assert_eq!(n::compare(None,None,&mut h).unwrap(),1);assert_eq!(h.log,["once:6000a4e","metadata:c6a0560","publish:6000a4e"]);
}
#[test]fn compare_two_nonnull_uses_reference_identity_without_native_fields(){
 for(a,b,expected)in[(id(10),id(10),1),(id(10),id(11),0)]{let mut h=H::new();assert_eq!(n::compare(Some(a),Some(b),&mut h).unwrap(),expected);assert_eq!(h.log,["once:6000a4e"]);}
}
#[test]fn one_null_checks_class_and_then_live_cached_pointer_in_either_order(){
 for reverse in [false,true]{for(p,want)in[(0,1),(1,0),(u64::MAX,0),(1<<63,0)]{let mut h=H::new();h.ptrs.insert(id(1),p);let(a,b)=if reverse{(None,Some(id(1)))}else{(Some(id(1)),None)};assert_eq!(n::compare(a,b,&mut h).unwrap(),want);assert_eq!(h.log,["once:6000a4e","class","ptr:1"]);}}
 let mut h=H::new();h.classes.push_back((id(1),9));assert_eq!(n::compare(Some(id(1)),None,&mut h).unwrap(),0);
}
#[test]fn wrappers_keep_own_class_before_independent_compare_entry(){
 let mut h=H::new();assert_eq!(n::equal(None,None,&mut h).unwrap(),1);assert_eq!(h.log,["once:6000a80","class","once:6000a4e"]);
 let mut h=H::new();assert_eq!(n::not_equal(None,None,&mut h).unwrap(),0);assert_eq!(h.log,["once:6000a81","class","once:6000a4e"]);
 let mut h=H::new();assert_eq!(n::exists(Some(id(2)),&mut h).unwrap(),1);assert_eq!(h.log,["once:6000a4d","class","once:6000a4e","class","ptr:2"]);
}
#[test]fn raw_alive_and_cached_getter_have_no_operator_entry_or_class(){
 let mut h=H::new();assert_eq!(n::alive(Some(id(2)),&mut h).unwrap(),1);assert_eq!(n::cached(Some(id(2)),&mut h).unwrap(),u64::MAX);assert_eq!(h.log,["ptr:2","ptr:2"]);assert!(n::alive(None,&mut h).unwrap_err().contains("helper23ca97c"));assert!(n::cached(None,&mut h).unwrap_err().contains("raw load+10"));assert_eq!(n::intptr_not_equal(1<<63,0),1);assert_eq!(n::intptr_not_equal(u64::MAX,u64::MAX),0);
}
#[test]fn each_child_failure_preserves_exact_prefix_and_does_not_publish_after_metadata_error(){
 for method in [n::EQUAL,n::NOT_EQUAL,n::IMPLICIT,n::COMPARE]{let call=|h:&mut H|match method{n::EQUAL=>n::equal(Some(id(2)),None,h),n::NOT_EQUAL=>n::not_equal(Some(id(2)),None,h),n::IMPLICIT=>n::exists(Some(id(2)),h),_=>n::compare(Some(id(2)),None,h)};let mut base=H::new();base.flags.values_mut().for_each(|v|*v=0);call(&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=H::new();h.flags.values_mut().for_each(|v|*v=0);h.fail=fail;assert_eq!(call(&mut h).unwrap_err(),"child failure");assert_eq!(h.log,base.log[..fail]);for t in [method,n::COMPARE]{let published=h.log[..fail-1].contains(&format!("publish:{t:x}"));assert_eq!(h.flags[&t],u8::from(published));}}}
}
use crate::{battle::{Battle},event::NullSink,ability_context::Reference,controller_globals::Global};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){let u=&mut b.controller_life.unity;u.class.write(Some(id(500)));for t in [n::EQUAL,n::NOT_EQUAL,n::IMPLICIT,n::COMPARE]{u.once.entry(t).or_default().write(1);}b.controller_life.dictionaries.class(id(500)).initialized.write(1);}
#[test]fn actual_compare_null_or_identity_needs_own_entry_but_no_object_or_class(){
 let mut b=battle();assert!(b.native_unity_compare(None,None).unwrap_err().contains("raw once byte"));b.controller_life.unity.once.entry(n::COMPARE).or_default().write(1);assert_eq!(b.native_unity_compare(None,None).unwrap(),1);assert_eq!(b.native_unity_compare(Some(id(8)),Some(id(8))).unwrap(),1);assert_eq!(b.native_unity_compare(Some(id(8)),Some(id(9))).unwrap(),0);assert!(b.controller_life.unity.class.read().is_none());assert!(b.native_unity_equal(None,None).unwrap_err().contains("method06000a80"));
}
#[test]fn actual_unknown_metadata_class_cold_clr_and_fields_are_independent(){
 let mut b=battle();b.controller_life.unity.once.entry(n::EQUAL).or_default().write(0);assert!(b.native_unity_equal(None,None).unwrap_err().contains("metadata GOTc6a0560"));assert_eq!(b.controller_life.unity.once[&n::EQUAL].read(),Some(0));b.controller_life.unity.once[&n::EQUAL].write(1);assert!(b.native_unity_equal(None,None).unwrap_err().contains("Object class"));profile(&mut b);b.controller_life.dictionaries.class(id(500)).initialized.write(0);assert!(b.native_unity_equal(None,None).unwrap_err().contains("cold lock/cctor"));b.controller_life.dictionaries.class(id(500)).initialized.write(1);assert!(b.native_unity_equal(Some(id(2)),None).unwrap_err().contains("object field record"));let f=b.controller_life.unity.fields(id(2));assert!(b.native_unity_equal(Some(id(2)),None).unwrap_err().contains("m_CachedPtr+10"));f.cached_ptr.write(0);assert_eq!(b.native_unity_equal(Some(id(2)),None).unwrap(),1);f.cached_ptr.write(u64::MAX);assert_eq!(b.native_unity_exists(Some(id(2))).unwrap(),1);assert_eq!(b.native_unity_cached_ptr(Some(id(2))).unwrap(),u64::MAX);
}
#[test]fn actual_game_references_and_global_aliases_require_original_binding(){
 let mut b=battle();profile(&mut b);let r=Reference::Entity{owner:7};assert!(b.native_unity_ref_null(Some(r)).unwrap_err().contains("identity binding"));let g=Global(id(7));assert!(b.native_unity_global_null(Some(g)).unwrap_err().contains("identity binding"));b.controller_life.unity.binding(Key::Reference(r)).write(id(900));b.controller_life.unity.binding(Key::Global(g)).write(id(900));let ptr=b.controller_life.unity.fields(id(900)).cached_ptr;ptr.write(0);assert_eq!(b.native_unity_ref_null(Some(r)).unwrap(),1);assert!(b.native_unity_global_null(Some(g)).unwrap());ptr.write(1<<63);assert_eq!(b.native_unity_ref_nonnull(Some(r)).unwrap(),1);assert!(!b.native_unity_global_null(Some(g)).unwrap());
}
#[test]fn actual_parent_class_does_not_supply_operator_or_compare_entry_and_rollback_preserves_fields(){
 let mut b=battle();profile(&mut b);b.native_unity_class().unwrap();b.controller_life.unity.once[&n::COMPARE].write(0);assert!(b.native_unity_equal(None,None).unwrap_err().contains("metadata GOT"));b.controller_life.unity.once[&n::COMPARE].write(1);let p=b.controller_life.unity.fields(id(2)).cached_ptr;p.write(123);assert_eq!(p.read(),Some(123));
}
#[test]fn actual_reset_modify_null_owner_advances_only_after_parent_class_and_both_child_entries(){
 use crate::{blackboard_query as q,buff_entry as e,buff_reset_header::{Args,Config},buff_reset_blackboard::Keys};
 let mut b=battle();let f=b.buff_bindings.reset_fields(77);f.reset.blackboard.write(Some(id(10)));f.container.write(Some(id(3)));b.buff_bindings.container_owner(id(3)).write(None);
 let d=b.buff_reset_inputs.data_fields(id(1));d.timing.life_time.write(9.0);d.timing.life_type.write(1);b.buff_timing.fp_ready.write(true);b.buff_timing.buff_ready.write(true);b.buff_timing.infinity.write(i64::MIN);
 b.buff_blackboards.query.blackboard_class.write(Some(id(501)));b.controller_life.dictionaries.class(id(501)).static_fields.write(Some(id(601)));for t in [q::TRY_FP,q::NUMBER]{b.buff_blackboards.query.once.entry(t).or_default().write(1);}for o in [0xb0,0x160]{b.buff_blackboards.query.patches.entry((id(601),o)).or_default().write(None);}b.buff_modifier.fp_class.write(Some(id(502)));b.controller_life.dictionaries.class(id(502)).initialized.write(1);
 b.buff_modifier.buff_class.write(Some(id(503)));b.buff_modifier.container_class.write(Some(id(504)));b.controller_life.dictionaries.class(id(503)).initialized.write(1);b.controller_life.dictionaries.class(id(503)).static_fields.write(Some(id(603)));b.controller_life.dictionaries.class(id(504)).static_fields.write(Some(id(604)));for t in [e::MODIFY,e::OWNER,e::CONTAINER_OWNER]{b.buff_modifier.once.entry(t).or_default().write(1);}for(s,o)in[(id(603),0x678),(id(603),0x70),(id(604),0)]{b.buff_modifier.patches.entry((s,o)).or_default().write(None);}
 let args=Args{config:Config{template:None,data:Some(id(1))},container:Some(id(3)),source:None,ability:None,projectile:None,extra_blackboard:None,extra_blackboard2:None};let keys=Keys{duration:None,remaining:None};
 assert!(b.native_buff_reset_timing(77,args,keys).unwrap_err().contains("Object class"));assert_eq!(f.reset.life_time.read(),Some(9i64<<32));assert!(f.reset.timing.remaining.read().is_none());b.controller_life.unity.class.write(Some(id(500)));b.controller_life.dictionaries.class(id(500)).initialized.write(1);
 assert!(b.native_buff_reset_timing(77,args,keys).unwrap_err().contains("method06000a80"));b.controller_life.unity.once.entry(n::EQUAL).or_default().write(1);assert!(b.native_buff_reset_timing(77,args,keys).unwrap_err().contains("method06000a4e"));b.controller_life.unity.once.entry(n::COMPARE).or_default().write(1);
 assert!(b.native_buff_reset_timing(77,args,keys).unwrap_err().contains("triggerCnt+98"));assert_eq!(f.reset.timing.remaining.read(),Some(9i64<<32));assert_eq!(f.reset.timing.existing.read(),Some(0));assert!(f.reset.timing.count.read().is_none());
}
