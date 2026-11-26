//! Tail control expectations derive from Reset3332B and exact native offsets.
//! Scripted child results validate sequencing, not the pending child algorithms.
use crate::{ability_context::Reference,buff_binding::Handle,buff_reset_tail::{self as n,Host,ResistanceHost,Cast}};
use std::collections::{BTreeMap,VecDeque};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn entity(v:u32)->Reference{Reference::Entity{owner:v}}
struct H{
 log:Vec<String>,fail:usize,array:Option<Handle>,lengths:BTreeMap<Handle,u32>,values:BTreeMap<(Handle,u32),i64>,mask:u64,
 change_array:Option<Handle>,zero:i64,data:VecDeque<Option<Handle>>,template:Option<Handle>,container:Option<Handle>,independent:u8,
 cast:Cast,unity:u32,key:Option<Handle>,flags:[Option<u8>;3],priority:Option<i32>,status:u32,slow:u32,ep:u32,
}
impl H{
 fn new()->Self{Self{log:vec![],fail:0,array:Some(id(10)),lengths:BTreeMap::from([(id(10),46),(id(11),47)]),values:BTreeMap::new(),mask:0x8000000000000000,change_array:None,zero:0,data:VecDeque::new(),template:Some(id(2)),container:Some(id(3)),independent:0,cast:Cast::Inline(Some(entity(6))),unity:0,key:None,flags:[None;3],priority:None,status:0x10003,slow:0x10002,ep:u32::MAX}}
 fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}
}
impl ResistanceHost for H{
 fn array(&mut self)->Result<Option<Handle>,String>{self.step("array")?;Ok(self.array)}
 fn fp_zero(&mut self)->Result<i64,String>{self.step("fp0")?;if let Some(a)=self.change_array.take(){self.array=Some(a);}Ok(self.zero)}
 fn length(&mut self,a:Handle)->Result<u32,String>{self.step(format!("length:{a}"))?;Ok(self.lengths[&a])}
 fn store(&mut self,a:Handle,i:u32,v:i64)->Result<(),String>{self.step(format!("store:{a}:{i}:{v}"))?;self.values.insert((a,i),v);Ok(())}
 fn clear_mask(&mut self)->Result<(),String>{self.step("clear-mask")?;self.mask=0;Ok(())}
}
impl Host for H{
 fn config_data(&mut self)->Result<Option<Handle>,String>{self.step("data")?;Ok(self.data.pop_front().unwrap_or(Some(id(1))))}
 fn data_attributes(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("attributes:{d}"))?;Ok(None)}
 fn stack(&mut self)->Result<i32,String>{self.step("stack")?;Ok(-7)}
 fn load_attributes(&mut self,d:Option<Handle>,s:i32)->Result<(),String>{self.step(format!("load-attributes:{d:?}:{s}"))}
 fn config_template(&mut self)->Result<Option<Handle>,String>{self.step("template")?;Ok(self.template)}
 fn template_actions(&mut self,t:Handle)->Result<Option<Handle>,String>{self.step(format!("actions:{t}"))?;Ok(None)}
 fn load_actions(&mut self,a:Option<Handle>)->Result<(),String>{self.step(format!("load-actions:{a:?}"))}
 fn calculate_priority(&mut self)->Result<i32,String>{self.step("priority")?;Ok(i32::MIN)}
 fn set_priority(&mut self,v:i32)->Result<(),String>{self.step(format!("set-priority:{v}"))?;self.priority=Some(v);Ok(())}
 fn independent_character_source(&mut self,d:Handle)->Result<u8,String>{self.step(format!("independent:{d}"))?;Ok(self.independent)}
 fn as_character(&mut self,s:Reference)->Result<Cast,String>{self.step(format!("cast:{s:?}"))?;Ok(self.cast)}
 fn data_override_key(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("data-key:{d}"))?;Ok(None)}
 fn format_base(&mut self,k:Option<Handle>)->Result<Option<Handle>,String>{self.step(format!("format-base:{k:?}"))?;Ok(Some(id(50)))}
 fn character_unity_null(&mut self,s:Option<Reference>)->Result<u32,String>{self.step(format!("unity:{s:?}"))?;Ok(self.unity)}
 fn card_uid(&mut self,s:Reference)->Result<i32,String>{self.step(format!("card:{s:?}"))?;Ok(-19)}
 fn format_card(&mut self,k:Option<Handle>,v:i32)->Result<Option<Handle>,String>{self.step(format!("format-card:{k:?}:{v}"))?;Ok(Some(id(51)))}
 fn container(&mut self)->Result<Option<Handle>,String>{self.step("container")?;Ok(self.container)}
 fn find_override(&mut self,c:Handle,k:Option<Handle>)->Result<Option<Handle>,String>{self.step(format!("candidate:{c}:{k:?}"))?;Ok(None)}
 fn set_override(&mut self,k:Option<Handle>)->Result<(),String>{self.step(format!("set-key:{k:?}"))?;self.key=k;Ok(())}
 fn override_key(&mut self)->Result<Option<Handle>,String>{self.step("get-key")?;Ok(self.key)}
 fn update_override(&mut self,c:Handle,k:Option<Handle>,v:Option<Handle>)->Result<(),String>{self.step(format!("ensure-key:{c}:{k:?}:{v:?}"))}
 fn init_status(&mut self)->Result<u32,String>{self.step("init-status")?;Ok(self.status)}
 fn init_slow(&mut self,s:u8)->Result<u32,String>{self.step(format!("init-slow:{s}"))?;Ok(self.slow)}
 fn init_ep(&mut self)->Result<u32,String>{self.step("init-ep")?;Ok(self.ep)}
 fn write_flag(&mut self,i:usize,v:u8)->Result<(),String>{self.step(format!("flag:{i}:{v}"))?;self.flags[i]=Some(v);Ok(())}
 fn init_shield(&mut self)->Result<(),String>{self.step("shield")}
}
#[test]fn zero_captured_mask_skips_all_array_fp_and_mask_writes(){let mut h=H::new();h.array=None;n::resistance(0,&mut h).unwrap();assert!(h.log.is_empty());assert_eq!(h.mask,1u64<<63);}
#[test]fn forty_six_stores_precede_mask_clear_and_preserve_extra_slots(){let mut h=H::new();h.values.insert((id(10),46),-11);n::resistance(1,&mut h).unwrap();assert_eq!(h.values.len(),47);for i in 0..46{assert_eq!(h.values[&(id(10),i)],0)}assert_eq!(h.values[&(id(10),46)],-11);assert_eq!(h.mask,0);assert_eq!(h.log.last().unwrap(),"clear-mask");assert_eq!(h.log.iter().filter(|s|s.as_str()=="fp0").count(),46);}
#[test]fn captures_array_before_fp_callback_and_reloads_it_on_next_iteration(){let mut h=H::new();h.change_array=Some(id(11));h.zero=-19;n::resistance(1,&mut h).unwrap();assert_eq!(h.values[&(id(10),0)],-19);assert!(!h.values.contains_key(&(id(11),0)));for i in 1..46{assert_eq!(h.values[&(id(11),i)],-19)}assert_eq!(&h.log[..4],["array","fp0","length:10","store:10:0:-19"]);}
#[test]fn null_and_short_array_fail_after_fp_with_partial_writes_and_original_mask(){
 let mut h=H::new();h.array=None;assert!(n::resistance(1,&mut h).unwrap_err().contains("null resistance"));assert_eq!(h.log,["array","fp0"]);
 for len in [0,1,45]{let mut h=H::new();h.lengths.insert(id(10),len);assert!(n::resistance(1,&mut h).unwrap_err().contains("bounds"));assert_eq!(h.values.len(),len as usize);assert_eq!(h.mask,1u64<<63);assert_eq!(h.log.iter().filter(|s|s.as_str()=="fp0").count(),len as usize+1);}
 let mut h=H::new();h.lengths.insert(id(10),u32::MAX);n::resistance(1,&mut h).unwrap();assert_eq!(h.values.len(),46);
}
#[test]fn non_independent_override_preserves_nullable_key_and_masks_three_flag_results(){let mut h=H::new();n::run(0,None,&mut h).unwrap();assert_eq!(h.priority,Some(i32::MIN));assert_eq!(h.key,None);assert!(!h.log.iter().any(|s|s.starts_with("cast:")||s.starts_with("unity:")||s.starts_with("container")));assert_eq!(h.flags,[Some(1),Some(0),Some(1)]);assert!(h.log.contains(&"load-attributes:None:-7".into()));assert!(h.log.contains(&"load-actions:None".into()));assert_eq!(&h.log[h.log.len()-7..],["init-status","flag:0:1","init-slow:1","flag:1:0","init-ep","flag:2:1","shield"]);}
#[test]fn independent_character_key_uses_container_and_getter_after_setter(){let mut h=H::new();h.independent=0xe8;n::run(0,Some(entity(4)),&mut h).unwrap();assert_eq!(h.key,Some(id(51)));let p=h.log.iter().position(|s|s.starts_with("format-card:")).unwrap();assert_eq!(&h.log[p..p+5],["format-card:Some(50):-19","set-key:Some(51)","get-key","container","ensure-key:3:Some(50):Some(51)"]);assert!(h.log.iter().any(|s|s.contains("cast:Entity { owner: 4 }")));}
#[test]fn null_source_still_formats_and_calls_unity_before_nullable_candidate_key(){let mut h=H::new();h.independent=1;h.unity=3;n::run(0,None,&mut h).unwrap();assert!(h.log.contains(&"format-base:None".into()));assert!(h.log.contains(&"unity:None".into()));assert!(h.log.contains(&"candidate:3:Some(50)".into()));assert_eq!(h.key,None);assert!(!h.log.iter().any(|s|s.starts_with("cast:")||s.starts_with("card:")));
 let mut h=H::new();h.independent=1;h.unity=2;assert!(n::run(0,None,&mut h).unwrap_err().contains("raw null Character"));assert!(h.log.contains(&"unity:None".into()));}
#[test]fn only_runtime_cast_reloads_config_data_before_key_selector(){for runtime in [false,true]{let mut h=H::new();h.independent=1;h.data=VecDeque::from([Some(id(1)),Some(id(2)),None]);h.cast=if runtime{Cast::Runtime(Some(entity(6)))}else{Cast::Inline(Some(entity(6)))};let r=n::run(0,Some(entity(4)),&mut h);if runtime{assert!(r.unwrap_err().contains("null captured config.data"));assert!(!h.log.iter().any(|s|s.starts_with("data-key:")));}else{r.unwrap();assert!(h.log.contains(&"data-key:2".into()));assert_eq!(h.data.len(),1);}}}
#[test]fn null_template_and_late_container_keep_completed_prior_children(){let mut h=H::new();h.template=None;assert!(n::run(1,None,&mut h).unwrap_err().contains("null captured config.template"));assert_eq!(h.mask,0);assert!(h.log.contains(&"load-attributes:None:-7".into()));assert!(!h.log.iter().any(|s|s.starts_with("load-actions")));
 for null_unity in [0,1]{let mut h=H::new();h.independent=1;h.unity=null_unity;h.container=None;assert!(n::run(0,Some(entity(4)),&mut h).unwrap_err().contains("null container"));assert_eq!(h.key,if null_unity==0{Some(id(51))}else{None});if null_unity==0{assert!(h.log.contains(&"get-key".into()));}assert!(h.flags.iter().all(Option::is_none));}}
#[test]fn every_tail_child_failure_preserves_exact_completed_write_prefix(){
 for independent in [0,1]{for unity in [0,1]{let make=||{let mut h=H::new();h.independent=independent;h.unity=unity;h};let mut base=make();n::run(1,Some(entity(4)),&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=make();h.fail=fail;assert_eq!(n::run(1,Some(entity(4)),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let prefix=&base.log[..fail-1];assert_eq!(h.values.len(),prefix.iter().filter(|s|s.starts_with("store:")).count());assert_eq!(h.mask,if prefix.contains(&"clear-mask".into()){0}else{1u64<<63});for i in 0..3{assert_eq!(h.flags[i].is_some(),prefix.iter().any(|s|s.starts_with(&format!("flag:{i}:"))));}}}}
}
use crate::{battle::{Battle},event::NullSink,buff_reset_header::{Args,Config}};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn args()->Args{Args{config:Config{template:Some(id(2)),data:Some(id(1))},container:Some(id(3)),source:None,ability:None,projectile:None,extra_blackboard:None,extra_blackboard2:None}}
#[test]fn actual_array_producer_is_unknown_and_mask_clear_does_not_complete_reset(){let mut b=battle();let f=b.buff_bindings.reset_fields(77);assert!(f.tail.mask.read().is_none());assert!(f.tail.array.read().is_none());assert!(b.native_buff_reset_tail(77,args(),1).unwrap_err().contains("array+68"));f.tail.mask.write(7);f.tail.array.write(Some(id(10)));assert!(b.native_buff_reset_tail(77,args(),1).unwrap_err().contains("FP"));b.buff_timing.fp_ready.write(true);assert!(b.native_buff_reset_tail(77,args(),1).unwrap_err().contains("length+18"));b.buff_reset_tail.fields(id(10)).length.write(47);b.buff_reset_tail.fields(id(10)).values.entry(46).or_default().write(-19);
 assert!(b.native_buff_reset_tail(77,args(),1).unwrap_err().contains("BuffData actual object"));assert_eq!(f.tail.mask.read(),Some(0));for i in 0..46{assert_eq!(b.buff_reset_tail.fields(id(10)).values[&i].read(),Some(0));}assert_eq!(b.buff_reset_tail.fields(id(10)).values[&46].read(),Some(-19));assert!(f.tail.flags.iter().all(|f|f.read().is_none()));let d=b.buff_reset_inputs.data_fields(id(1));d.timing.attributes.write(None);f.reset.timing.stack.write(1);assert!(b.native_buff_reset_tail(77,args(),0).unwrap_err().contains("method0600feea raw once byte"));}
#[test]fn actual_short_array_keeps_writes_and_mask_until_last_store(){let mut b=battle();let f=b.buff_bindings.reset_fields(77);f.tail.mask.write(u64::MAX);f.tail.array.write(Some(id(10)));b.buff_timing.fp_ready.write(true);b.buff_reset_tail.fields(id(10)).length.write(45);assert!(b.native_buff_reset_tail(77,args(),3).unwrap_err().contains("bounds"));assert_eq!(f.tail.mask.read(),Some(u64::MAX));assert_eq!(b.buff_reset_tail.fields(id(10)).values.len(),45);}
