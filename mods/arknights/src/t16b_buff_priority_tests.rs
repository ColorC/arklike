//! Original priority entries/fixed branch. Auto is an independent INLINE continuation.
use crate::{buff_priority::{self as n,Host},buff_entry::{self as e,OnceHost,PropertyHost},buff_binding::Handle,buff_reset_header::Config};
use std::collections::{BTreeMap,VecDeque};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
struct H{log:Vec<String>,flags:BTreeMap<u32,u8>,values:VecDeque<i32>,output:Option<i32>,patch:Option<u32>,fail:usize}
impl H{fn new(values:&[i32])->Self{Self{log:vec![],flags:BTreeMap::from([(n::CONFIG,1),(n::DATA,1),(n::SET,1)]),values:values.iter().copied().collect(),output:None,patch:None,fail:0}}
fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("child".into())}else{Ok(())}}}
impl OnceHost for H{
 fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;Ok(self.flags[&t])}
 fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("metadata:{s:x}"))}
 fn publish_once(&mut self,t:u32,v:u8)->Result<(),String>{self.step(format!("publish:{t:x}"))?;self.flags.insert(t,v);Ok(())}
}
impl PropertyHost for H{
 fn class(&mut self,c:bool)->Result<Option<Handle>,String>{assert!(!c);self.step("buff-class")?;Ok(Some(id(500)))}
 fn initialized(&mut self,_:Handle)->Result<i32,String>{self.step("buff-e0")?;Ok(1)}
 fn initialize(&mut self,_:Handle)->Result<(),String>{panic!("class supplied initialized")}
 fn statics(&mut self,_:Handle)->Result<Option<Handle>,String>{self.step("statics")?;Ok(Some(id(600)))}
 fn patch(&mut self,_:Handle,o:u32)->Result<Option<Handle>,String>{self.step(format!("patch:{o:x}"))?;Ok((self.patch==Some(o)).then(||id(9)))}
}
impl Host for H{
 fn enter(&mut self,t:u32)->Result<(),String>{e::property(t,self)}
 fn auto_entry(&mut self)->Result<(),String>{self.step("auto-entry")}
 fn priority(&mut self,d:Handle)->Result<i32,String>{self.step(format!("priority:{d}"))?;self.values.pop_front().ok_or("priority fact".into())}
 fn auto_continuation(&mut self,d:Handle)->Result<i32,String>{self.step(format!("auto-inline:{d}"))?;Err("auto pending".into())}
 fn write_priority(&mut self,v:i32)->Result<(),String>{self.step(format!("write:{v}"))?;self.output=Some(v);Ok(())}
}
#[test]fn three_entries_have_original_metadata_order_and_independent_patch_offsets(){
 for(t,o,slots)in[(n::CONFIG,0x6a0,vec![0xc60a218]),(n::DATA,0x6a8,vec![0xc60a218,0xc6b23c0,0xc65a7e8,0xc63e100,0xc5fdfb0]),(n::SET,0x60,vec![0xc60a218])]{for byte in [0,2,254]{let mut h=H::new(&[]);h.flags.insert(t,byte);Host::enter(&mut h,t).unwrap();let mut want=vec![format!("once:{t:x}")];want.extend(slots.iter().map(|s|format!("metadata:{s:x}")));want.extend([format!("publish:{t:x}"),"buff-class".into(),"buff-e0".into(),"statics".into(),format!("patch:{o:x}")]);assert_eq!(h.log,want);assert_eq!(h.flags[&t],1);}}
}
#[test]fn config_passes_captured_data_and_does_not_read_template_or_header_event_priority(){
 for template in [None,Some(id(91))]{let mut h=H::new(&[4,17]);assert_eq!(n::from_config(Config{template,data:Some(id(1))},&mut h).unwrap(),17);assert_eq!(&h.log[h.log.len()-3..],["auto-entry","priority:1","priority:1"]);assert_eq!(h.log.iter().filter(|s|s==&&"once:600fef3".to_string()).count(),1);assert!(h.output.is_none());}
}
#[test]fn null_data_still_enters_both_overloads_and_patch_failure_precedes_null(){
 let mut h=H::new(&[]);assert!(n::from_config(Config{template:None,data:None},&mut h).unwrap_err().contains("null data after own entry"));assert!(h.log.iter().any(|s|s=="patch:6a8"));assert!(!h.log.iter().any(|s|s=="auto-entry"));let mut h=H::new(&[]);h.patch=Some(0x6a8);assert!(n::from_data(None,&mut h).unwrap_err().contains("patched dispatch"));
}
#[test]fn getter_tests_raw_sign_bit_and_fixed_branch_rereads_the_field(){
 for v in [i32::MIN,-1,0,1,i32::MAX]{let mut h=H::new(&[v]);assert_eq!(n::is_auto(id(1),&mut h).unwrap(),(v as u32)>>31);assert_eq!(h.log,["auto-entry","priority:1"]);}
 let mut h=H::new(&[0,-77]);assert_eq!(n::from_data(Some(id(1)),&mut h).unwrap(),-77);
}
#[test]fn auto_branch_stops_at_inline_continuation_without_fresh_fixed_read_or_write(){
 let mut h=H::new(&[-1,999]);assert_eq!(n::from_data(Some(id(1)),&mut h).unwrap_err(),"auto pending");assert_eq!(&h.log[h.log.len()-3..],["auto-entry","priority:1","auto-inline:1"]);assert_eq!(h.values,VecDeque::from([999]));assert!(h.output.is_none());
}
#[test]fn setter_preserves_all_i32_bits_and_does_not_preread_output(){
 for v in [i32::MIN,-1,0,1,i32::MAX]{let mut h=H::new(&[]);n::set(v,&mut h).unwrap();assert_eq!(h.output,Some(v));assert_eq!(h.log.last().unwrap(),&format!("write:{v}"));}let mut h=H::new(&[]);h.patch=Some(0x60);assert!(n::set(9,&mut h).is_err());assert_eq!(h.output,None);
}
#[test]fn every_child_failure_preserves_prefix_and_never_publishes_setter_early(){
 let mut base=H::new(&[0,7]);base.flags.values_mut().for_each(|v|*v=0);n::from_config(Config{template:None,data:Some(id(1))},&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=H::new(&[0,7]);h.flags.values_mut().for_each(|v|*v=0);h.fail=fail;assert_eq!(n::from_config(Config{template:None,data:Some(id(1))},&mut h).unwrap_err(),"child");assert_eq!(h.log,base.log[..fail]);assert!(h.output.is_none());}
 let mut base=H::new(&[]);n::set(5,&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=H::new(&[]);h.fail=fail;assert_eq!(n::set(5,&mut h).unwrap_err(),"child");assert_eq!(h.log,base.log[..fail]);assert!(h.output.is_none());}
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){b.buff_modifier.buff_class.write(Some(id(500)));b.buff_modifier.data_class.write(Some(id(501)));b.controller_life.dictionaries.class(id(500)).initialized.write(1);b.controller_life.dictionaries.class(id(500)).static_fields.write(Some(id(600)));b.controller_life.dictionaries.class(id(501)).static_fields.write(Some(id(601)));for t in [n::CONFIG,n::DATA,n::SET,n::AUTO]{b.buff_modifier.once.entry(t).or_default().write(1);}for(s,o)in[(id(600),0x6a0),(id(600),0x6a8),(id(600),0x60),(id(601),0)]{b.buff_modifier.patches.entry((s,o)).or_default().write(None);}}
#[test]fn actual_priority_has_distinct_original_data_and_output_cells(){
 let mut b=battle();profile(&mut b);let d=b.buff_reset_inputs.data_fields(id(1));d.priority.write(1234);let f=b.buff_bindings.reset_fields(77);assert!(b.native_buff_priority_data(77,Some(id(1))).unwrap_err().contains("priority+a8"));d.buff_priority.write(17);let config=Config{template:None,data:Some(id(1))};assert_eq!(b.native_buff_priority_config(77,config).unwrap(),17);assert!(f.tail.priority.read().is_none());b.native_buff_set_priority(77,17).unwrap();assert_eq!(f.tail.priority.read(),Some(17));assert_eq!(d.priority.read(),Some(1234));assert!(f.header.priority.read().is_none());b.native_buff_set_priority(77,i32::MIN).unwrap();assert_eq!(f.tail.priority.read(),Some(i32::MIN));
}
#[test]fn actual_data_getter_has_no_e0_and_no_buff_receiver_dependency(){
 let mut b=battle();b.buff_modifier.data_class.write(Some(id(501)));b.controller_life.dictionaries.class(id(501)).static_fields.write(Some(id(601)));b.buff_modifier.once.entry(n::AUTO).or_default().write(2);b.buff_modifier.patches.entry((id(601),0)).or_default().write(None);b.buff_reset_inputs.data_fields(id(1)).buff_priority.write(i32::MIN);assert!(b.native_buff_data_auto_priority(id(1)).unwrap_err().contains("metadata GOTc6d2b08"));assert_eq!(b.buff_modifier.once[&n::AUTO].read(),Some(2));b.buff_modifier.once[&n::AUTO].write(1);assert_eq!(b.native_buff_data_auto_priority(id(1)).unwrap(),1);assert!(b.controller_life.dictionaries.class(id(501)).initialized.read().is_none());assert!(b.buff_bindings.buff(0).is_err());
}
#[test]fn actual_parent_ordinary_does_not_supply_child_entries_or_patch_cells(){
 let mut b=battle();profile(&mut b);b.buff_modifier.once[&n::DATA].write(0);assert!(b.native_buff_priority_config(77,Config{template:None,data:None}).unwrap_err().contains("metadata GOTc60a218"));b.buff_modifier.once[&n::DATA].write(1);b.buff_modifier.once[&n::AUTO].write(0);assert!(b.native_buff_priority_data(77,Some(id(1))).unwrap_err().contains("metadata GOTc6d2b08"));b.buff_modifier.once[&n::AUTO].write(1);b.buff_modifier.patches[&(id(601),0)].write(Some(id(9)));assert!(b.native_buff_priority_data(77,Some(id(1))).unwrap_err().contains("independent patch"));
}
#[test]fn actual_auto_requires_original_fp_inputs_and_rollback_never_changes_priority(){
 let mut b=battle();profile(&mut b);b.buff_reset_inputs.data_fields(id(1)).buff_priority.write(-1);let f=b.buff_bindings.reset_fields(77);f.tail.priority.write(23);assert!(b.native_buff_priority_data(77,Some(id(1))).unwrap_err().contains("FP class root"));assert_eq!(f.tail.priority.read(),Some(23));assert_eq!(f.tail.priority.read(),Some(23));
}
