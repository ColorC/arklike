//! Expected order follows full native488B and the824B RunActions reader.
//! Scripted Count/Get results test the parent only, not those missing bodies.
use crate::{buff_binding::Handle,buff_load_actions::{self as n,Host,Reader},buff_entry::{self as e,OnceHost,PropertyHost}};
use std::collections::{BTreeMap,VecDeque};
fn id(n:usize)->Handle{Handle::new(n).unwrap()}
struct H{
 log:Vec<String>,array:Option<Handle>,lengths:BTreeMap<Handle,u32>,slots:BTreeMap<(Handle,u32),Option<Handle>>,
 counts:VecDeque<i32>,pairs:VecDeque<(u32,Option<Handle>)>,value:Option<Handle>,compatible:bool,
 swap_at:Option<usize>,barriers:usize,fail:usize,pair_swap:bool,
}
impl H{
 fn new()->Self{Self{log:vec![],array:Some(id(10)),lengths:BTreeMap::from([(id(10),110),(id(11),109)]),slots:BTreeMap::new(),counts:VecDeque::from([0]),pairs:VecDeque::new(),value:None,compatible:true,swap_at:None,barriers:0,fail:0,pair_swap:false}}
 fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}
 fn one()->Self{let mut h=Self::new();h.counts=VecDeque::from([1,1]);h.pairs=VecDeque::from([(7,None),(99,Some(id(21)))]);h.value=Some(id(30));h}
}
impl Reader for H{
 fn array(&mut self)->Result<Option<Handle>,String>{self.step("array")?;Ok(self.array)}
 fn length(&mut self,a:Handle)->Result<u32,String>{self.step(format!("length:{a}"))?;Ok(self.lengths[&a])}
 fn read(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{self.step(format!("read:{a}:{i}"))?;self.slots.get(&(a,i)).copied().ok_or("unproduced slot".into())}
}
impl Host for H{
 fn enter(&mut self)->Result<(),String>{self.step("entry")}
 fn store(&mut self,a:Handle,i:u32,v:Option<Handle>)->Result<(),String>{self.step(format!("store:{a}:{i}:{v:?}"))?;self.slots.insert((a,i),v);Ok(())}
 fn barrier(&mut self,a:Handle,i:u32)->Result<(),String>{self.step(format!("barrier:{a}:{i}"))?;self.barriers+=1;if self.swap_at==Some(self.barriers){self.array=Some(id(11));}Ok(())}
 fn count(&mut self,m:Handle)->Result<i32,String>{self.step(format!("count:{m}"))?;self.counts.pop_front().ok_or("count fact".into())}
 fn pair(&mut self,m:Handle,i:i32)->Result<(u32,Option<Handle>),String>{self.step(format!("pair:{m}:{i}"))?;let pair=self.pairs.pop_front().ok_or("pair fact")?;if self.pair_swap{self.array=Some(id(11));self.pair_swap=false;}Ok(pair)}
 fn action_array(&mut self,w:Handle)->Result<Option<Handle>,String>{self.step(format!("value:{w}"))?;Ok(self.value)}
 fn compatible(&mut self,v:Handle,a:Handle)->Result<bool,String>{self.step(format!("type:{v}:{a}"))?;Ok(self.compatible)}
}
#[test]fn null_map_throws_after_exact109_stores_and_barriers_without_reading_old_slots(){
 let mut h=H::new();h.slots.insert((id(10),109),Some(id(55)));assert!(n::load(None,&mut h).unwrap_err().contains("null map after109"));assert_eq!(h.barriers,109);for i in 0..109{assert_eq!(h.slots[&(id(10),i)],None)}assert_eq!(h.slots[&(id(10),109)],Some(id(55)));assert!(!h.log.iter().any(|s|s.starts_with("read:")||s.starts_with("count:")));
}
#[test]fn every_clear_rereads_array_after_gc_callback_and_does_not_clear_other_slots(){let mut h=H::new();h.swap_at=Some(1);n::load(Some(id(20)),&mut h).unwrap();assert_eq!(h.slots[&(id(10),0)],None);assert!(!h.slots.contains_key(&(id(11),0)));for i in 1..109{assert_eq!(h.slots[&(id(11),i)],None)}assert_eq!(h.slots.len(),109);}
#[test]fn clear_null_bounds_and_gc_failure_keep_completed_store_prefix(){
 let mut h=H::new();h.array=None;assert!(n::load(None,&mut h).unwrap_err().contains("null actions"));assert_eq!(h.log,["entry","array"]);
 for length in [0,1,108]{let mut h=H::new();h.lengths.insert(id(10),length);assert!(n::load(None,&mut h).unwrap_err().contains("clear array bounds"));assert_eq!(h.barriers,length as usize);assert_eq!(h.slots.len(),length as usize);}
 let mut h=H::new();h.fail=5;assert_eq!(n::load(None,&mut h).unwrap_err(),"injected");assert_eq!(h.slots[&(id(10),0)],None);assert_eq!(h.barriers,0);assert_eq!(h.slots.len(),1);
}
#[test]fn map_uses_first_key_second_value_and_counts_fresh_after_the_store_barrier(){
 let mut h=H::one();n::load(Some(id(20)),&mut h).unwrap();assert_eq!(h.slots[&(id(10),7)],Some(id(30)));assert_eq!(h.slots[&(id(10),99)],None);
 assert_eq!(&h.log[437..],["count:20","array","pair:20:0","pair:20:0","value:21","type:30:10","length:10","store:10:7:Some(30)","barrier:10:7","count:20"]);
}
#[test]fn null_value_skips_type_check_but_null_wrapper_and_type_mismatch_precede_bounds(){
 let mut h=H::one();h.value=None;n::load(Some(id(20)),&mut h).unwrap();assert!(!h.log.iter().any(|s|s.starts_with("type:")));
 let mut h=H::one();h.pairs[1].1=None;assert!(n::load(Some(id(20)),&mut h).unwrap_err().contains("null ActionArray"));assert!(!h.log.iter().any(|s|s.starts_with("value:")));
 let mut h=H::one();h.pairs[0].0=u32::MAX;h.compatible=false;assert!(n::load(Some(id(20)),&mut h).unwrap_err().contains("type mismatch"));assert_eq!(h.log.last().unwrap(),"type:30:10");
 let mut h=H::one();h.pairs[0].0=u32::MAX;assert!(n::load(Some(id(20)),&mut h).unwrap_err().contains("map key outside"));assert_eq!(h.slots.len(),109);
}
#[test]fn negative_initial_count_is_empty_and_fresh_count_can_grow_then_shrink(){
 for c in [i32::MIN,-1,0]{let mut h=H::new();h.counts=VecDeque::from([c]);n::load(Some(id(20)),&mut h).unwrap();assert!(h.pairs.is_empty());assert_eq!(h.barriers,109);}
 let mut h=H::one();h.counts=VecDeque::from([1,2,-1]);h.pairs.extend([(8,None),(77,Some(id(22)))]);n::load(Some(id(20)),&mut h).unwrap();assert_eq!(h.barriers,111);assert_eq!(h.slots[&(id(10),8)],Some(id(30)));
}
#[test]fn every_child_failure_retains_exact_completed_store_prefix(){
 let mut full=H::one();n::load(Some(id(20)),&mut full).unwrap();for fail in 1..=full.log.len(){let mut h=H::one();h.fail=fail;assert_eq!(n::load(Some(id(20)),&mut h).unwrap_err(),"injected");assert_eq!(h.log,full.log[..fail]);let previous=&full.log[..fail-1];assert_eq!(h.barriers,previous.iter().filter(|s|s.starts_with("barrier:")).count());assert_eq!(h.slots.get(&(id(10),7)).copied().flatten(),if previous.iter().any(|s|s=="store:10:7:Some(30)"){Some(id(30))}else{None});}
}
struct Entry{log:Vec<String>,once:u8,fail:usize,patch:Option<Handle>}
impl Entry{fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("metadata fail".into())}else{Ok(())}}}
impl OnceHost for Entry{
 fn once(&mut self,_:u32)->Result<u8,String>{self.step("once")?;Ok(self.once)}
 fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("meta:{s:x}"))}
 fn publish_once(&mut self,_:u32,v:u8)->Result<(),String>{self.step("publish")?;self.once=v;Ok(())}
}
impl PropertyHost for Entry{
 fn class(&mut self,c:bool)->Result<Option<Handle>,String>{assert!(!c);self.step("Buff class")?;Ok(Some(id(1)))}
 fn initialized(&mut self,_:Handle)->Result<i32,String>{self.step("E0")?;Ok(1)}
 fn initialize(&mut self,_:Handle)->Result<(),String>{panic!("not cold class fixture")}
 fn statics(&mut self,_:Handle)->Result<Option<Handle>,String>{self.step("statics")?;Ok(Some(id(2)))}
 fn patch(&mut self,_:Handle,o:u32)->Result<Option<Handle>,String>{self.step(format!("patch:{o:x}"))?;Ok(self.patch)}
}
#[test]fn load_and_run_have_independent_metadata_order_publication_and_patch_offsets(){
 for(t,slots,o)in[(n::LOAD,vec![0xc639cb8,0xc63d070,0xc60a218,0xc6aa5a8,0xc719d60,0xc66d638],0x680),(n::RUN,vec![0xc60a218,0xc6aa5a8,0xc6ae750],0x658)]{
  assert_eq!(e::metadata_slots(t).unwrap(),slots);let mut h=Entry{log:vec![],once:2,fail:0,patch:None};e::property(t,&mut h).unwrap();let mut want=vec!["once".to_string()];want.extend(slots.iter().map(|s|format!("meta:{s:x}")));want.extend(["publish".into(),"Buff class".into(),"E0".into(),"statics".into(),format!("patch:{o:x}")]);assert_eq!(h.log,want);assert_eq!(h.once,1);
  for fail in 2..2+slots.len(){let mut h=Entry{log:vec![],once:254,fail,patch:None};assert!(e::property(t,&mut h).is_err());assert_eq!(h.once,254);assert!(!h.log.iter().any(|s|s=="Buff class"));}
 }
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){b.buff_modifier.buff_class.write(Some(id(500)));b.controller_life.dictionaries.class(id(500)).initialized.write(1);b.controller_life.dictionaries.class(id(500)).static_fields.write(Some(id(600)));for(t,o)in[(n::LOAD,0x680),(n::RUN,0x658)]{b.buff_modifier.once.entry(t).or_default().write(1);b.buff_modifier.patches.entry((id(600),o)).or_default().write(None);}}
#[test]fn actual_shared_array_store_survives_unknown_gc_and_disabled_gc_needs_no_address(){
 let mut b=battle();profile(&mut b);let f=b.buff_bindings.reset_fields(77);f.actions.write(Some(id(10)));b.buff_reset_tail.actions.fields(id(10)).length.write(110);
 assert!(b.native_buff_load_actions(77,None).unwrap_err().contains("cecad98"));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots[&0].value.read(),Some(None));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots.len(),1);
 b.controller_life.dictionaries.equality_barrier.enabled.write(0);assert!(b.native_buff_load_actions(77,None).unwrap_err().contains("null map after109"));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots.len(),109);assert_eq!(b.native_buff_event_actions(77,108).unwrap(),None);assert!(b.native_buff_event_actions(77,109).unwrap_err().contains("slot+20"));assert!(b.native_buff_event_actions(77,u32::MAX).unwrap_err().contains("bounds"));assert!(b.buff_reset_tail.actions.fields(id(10)).slots[&0].address.read().is_none());
}
#[test]fn actual_enabled_gc_uses_real_slot_addresses_and_existing_shared_cards(){
 let mut b=battle();profile(&mut b);b.buff_bindings.reset_fields(77).actions.write(Some(id(10)));let a=b.buff_reset_tail.actions.fields(id(10));a.length.write(109);a.slots.entry(0).or_default().address.write(0x12345020);let index=((0x12345020u64>>18)&0x7fff)as u32;b.controller_life.dictionaries.equality_barrier.enabled.write(9);b.controller_life.dictionaries.equality_barrier.cards.entry(index).or_default().write(8);
 assert!(b.native_buff_load_actions(77,Some(id(20))).unwrap_err().contains("actual field address"));assert_eq!(b.controller_life.dictionaries.equality_barrier.cards[&index].read(),Some(8|(1u64<<0x5)));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots[&1].value.read(),Some(None));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots.len(),2);
}
#[test]fn actual_missing_map_body_is_not_empty_success_and_entry_patch_precedes_any_store(){
 let mut b=battle();profile(&mut b);b.buff_bindings.reset_fields(77).actions.write(Some(id(10)));b.buff_reset_tail.actions.fields(id(10)).length.write(109);b.controller_life.dictionaries.equality_barrier.enabled.write(0);
 b.buff_modifier.once[&n::LOAD].write(2);assert!(b.native_buff_load_actions(77,None).unwrap_err().contains("GOTc639cb8"));assert!(b.buff_reset_tail.actions.fields(id(10)).slots.is_empty());b.buff_modifier.once[&n::LOAD].write(1);b.buff_modifier.patches[&(id(600),0x680)].write(Some(id(9)));assert!(b.native_buff_load_actions(77,None).unwrap_err().contains("patched dispatch"));assert!(b.buff_reset_tail.actions.fields(id(10)).slots.is_empty());b.buff_modifier.patches[&(id(600),0x680)].write(None);
 assert!(b.native_buff_load_actions(77,Some(id(20))).unwrap_err().contains("0600561f actual74bdf34"));assert_eq!(b.buff_reset_tail.actions.fields(id(10)).slots.len(),109);
}
#[test]fn run_actions_entry_is_not_inherited_from_load_and_precedes_context(){
 let mut b=battle();profile(&mut b);b.buff_modifier.once[&n::RUN].write(2);assert!(b.native_buff_run_actions(77,crate::nodes::Ev::BuffTrigger).unwrap_err().contains("GOTc60a218"));b.buff_modifier.once[&n::RUN].write(1);b.buff_modifier.patches[&(id(600),0x658)].write(Some(id(9)));assert!(b.native_buff_run_actions(77,crate::nodes::Ev::BuffTrigger).unwrap_err().contains("patched dispatch"));assert_eq!(b.buff_modifier.once[&n::LOAD].read(),Some(1));
}

#[test]fn map_destination_is_captured_before_getters_and_reloaded_on_the_next_iteration(){
 let mut h=H::one();h.pair_swap=true;h.counts=VecDeque::from([1,2,2]);h.pairs.extend([(8,None),(0,Some(id(22)))]);n::load(Some(id(20)),&mut h).unwrap();assert_eq!(h.slots[&(id(10),7)],Some(id(30)));assert_eq!(h.slots[&(id(11),8)],Some(id(30)));assert!(!h.slots.contains_key(&(id(11),7)));assert_eq!(h.slots[&(id(10),8)],None);
}
