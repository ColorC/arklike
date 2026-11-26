//! Expectations are static deductions from entry-source.asm's eight exact
//! current81 bodies. Scripted metadata/class children are not a native oracle.
use crate::{buff_entry::{self as n,OnceHost,PropertyHost},buff_binding::{self,Handle,OwnerHost},ability_context::Reference};
use std::collections::{BTreeMap,VecDeque};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
const TOKENS:[u32;8]=[n::OWNER,n::CONTAINER_OWNER,n::MODIFY,n::TRIGGERABLE,n::RESET,n::RESET_PERIOD,n::INVALID,n::REMAINING];
#[derive(Clone)]
struct E{log:Vec<String>,flags:BTreeMap<u32,u8>,fail:usize,initialized:i32,roots:VecDeque<Option<Handle>>,patch:Option<Handle>,reenter:bool}
impl E{
    fn new()->Self{Self{log:vec![],flags:BTreeMap::new(),fail:0,initialized:1,roots:VecDeque::new(),patch:None,reenter:false}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}
}
impl OnceHost for E{
    fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;self.flags.get(&t).copied().ok_or("unproduced once".into())}
    fn metadata(&mut self,slot:usize)->Result<(),String>{self.step(format!("metadata:{slot:x}"))?;if self.reenter{self.reenter=false;n::once(n::MODIFY,self)?;}Ok(())}
    fn publish_once(&mut self,t:u32,v:u8)->Result<(),String>{self.step(format!("publish:{t:x}:{v}"))?;self.flags.insert(t,v);Ok(())}
}
impl PropertyHost for E{
    fn class(&mut self,c:bool)->Result<Option<Handle>,String>{self.step(format!("class:{c}"))?;Ok(self.roots.pop_front().unwrap_or(Some(id(if c{2}else{1}))))}
    fn initialized(&mut self,c:Handle)->Result<i32,String>{self.step(format!("initialized:{c}"))?;Ok(self.initialized)}
    fn initialize(&mut self,c:Handle)->Result<(),String>{self.step(format!("initialize:{c}"))}
    fn statics(&mut self,c:Handle)->Result<Option<Handle>,String>{self.step(format!("statics:{c}"))?;Ok(Some(id(c.get()+10)))}
    fn patch(&mut self,s:Handle,o:u32)->Result<Option<Handle>,String>{self.step(format!("patch:{s}:{o:x}"))?;Ok(self.patch)}
}
#[test]
fn every_method_has_its_own_bit0_once_and_ordered_usage_slots(){
    for t in TOKENS{
        for raw in [0,2,254]{let mut h=E::new();h.flags.insert(t,raw);n::once(t,&mut h).unwrap();assert_eq!(h.flags[&t],1);let slots=n::metadata_slots(t).unwrap();assert_eq!(&h.log[1..1+slots.len()],slots.iter().map(|s|format!("metadata:{s:x}")).collect::<Vec<_>>());assert_eq!(h.log.last().unwrap(),&format!("publish:{t:x}:1"));}
        for raw in [1,3,255]{let mut h=E::new();h.flags.insert(t,raw);n::once(t,&mut h).unwrap();assert_eq!(h.flags[&t],raw);assert_eq!(h.log,[format!("once:{t:x}")]);}
    }
    assert_eq!(n::metadata_slots(n::MODIFY).unwrap(),[0xc60a218,0xc6d4358,0xc71ec88,0xc65a7e8,0xc6a0560]);
    assert_eq!(n::metadata_slots(n::RESET_PERIOD).unwrap(),[0xc65a7e8,0xc5fdfb0]);
}
#[test]
fn cold_usage_failure_never_publishes_once_or_skips_later_dependencies(){
    for t in TOKENS{let mut base=E::new();base.flags.insert(t,2);n::once(t,&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=E::new();h.flags.insert(t,2);h.fail=fail;assert_eq!(n::once(t,&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);assert_eq!(h.flags[&t],2);}}
}
#[test]
fn metadata_reentry_sees_unpublished_byte_and_retains_both_original_call_sequences(){
    let mut h=E::new();h.flags.insert(n::MODIFY,0);h.reenter=true;n::once(n::MODIFY,&mut h).unwrap();
    assert_eq!(h.log.iter().filter(|x|x.starts_with("metadata:")).count(),10);
    assert_eq!(h.log.iter().filter(|x|x.starts_with("publish:")).count(),2);
    assert_eq!(&h.log[..3],["once:600feed","metadata:c60a218","once:600feed"]);assert_eq!(h.flags[&n::MODIFY],1);
}
#[test]
fn buff_class_reloads_after_cctor_and_each_property_uses_its_original_patch_offset(){
    for(t,offset)in[(n::OWNER,0x70),(n::MODIFY,0x678),(n::TRIGGERABLE,0x180)]{
        let mut h=E::new();h.flags.insert(t,1);h.initialized=0;h.roots=VecDeque::from([Some(id(7)),Some(id(9))]);n::property(t,&mut h).unwrap();
        assert_eq!(h.log,[format!("once:{t:x}"),"class:false".into(),"initialized:7".into(),"initialize:7".into(),"class:false".into(),"statics:9".into(),format!("patch:19:{offset:x}")]);
    }
}
#[test]
fn container_entry_never_inherits_the_buff_class_e0_check(){
    let mut h=E::new();h.flags.insert(n::CONTAINER_OWNER,1);h.initialized=0;n::property(n::CONTAINER_OWNER,&mut h).unwrap();
    assert_eq!(h.log,["once:600ff1c","class:true","statics:2","patch:12:0"]);
}
#[test]
fn property_failures_stop_at_each_call_and_patch_never_means_ordinary(){
    for t in [n::OWNER,n::CONTAINER_OWNER,n::MODIFY,n::TRIGGERABLE]{
        let mut base=E::new();base.flags.insert(t,0);base.initialized=0;n::property(t,&mut base).unwrap();
        for fail in 1..=base.log.len(){let mut h=E::new();h.flags.insert(t,0);h.initialized=0;h.fail=fail;assert_eq!(n::property(t,&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);}
        let mut h=E::new();h.flags.insert(t,1);h.patch=Some(id(99));assert!(n::property(t,&mut h).unwrap_err().contains("independent patched dispatch"));
    }
}
struct O{entry:E,container:Option<Handle>,owner:Option<Reference>}
impl OwnerHost for O{
    fn enter(&mut self)->Result<(),String>{n::property(n::OWNER,&mut self.entry)}
    fn container(&mut self)->Result<Option<Handle>,String>{self.entry.step("container")?;Ok(self.container)}
    fn enter_container(&mut self,_:Handle)->Result<(),String>{n::property(n::CONTAINER_OWNER,&mut self.entry)}
    fn owner(&mut self,_:Handle)->Result<Option<Reference>,String>{self.entry.step("raw-owner")?;Ok(self.owner)}
}
#[test]
fn owner_enters_before_container_null_and_container_enters_before_raw_owner(){
    let mut h=O{entry:E::new(),container:None,owner:None};assert!(buff_binding::owner(&mut h).unwrap_err().contains("unproduced once"));assert!(!h.entry.log.iter().any(|s|s=="container"));
    h.entry.flags.insert(n::OWNER,1);assert!(buff_binding::owner(&mut h).unwrap_err().contains("null container"));assert!(!h.entry.log.iter().any(|s|s=="once:600ff1c"));
    h.container=Some(id(20));assert!(buff_binding::owner(&mut h).unwrap_err().contains("unproduced once"));assert!(!h.entry.log.iter().any(|s|s=="raw-owner"));
    h.entry.flags.insert(n::CONTAINER_OWNER,1);assert_eq!(buff_binding::owner(&mut h).unwrap(),None);h.owner=Some(Reference::Entity{owner:5});assert_eq!(buff_binding::owner(&mut h).unwrap(),h.owner);
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){
    b.buff_modifier.buff_class.write(Some(id(100)));b.buff_modifier.container_class.write(Some(id(101)));
    let c=b.controller_life.dictionaries.class(id(100));c.initialized.write(1);c.static_fields.write(Some(id(300)));
    // Container E0 intentionally remains Unknown: its original getter never reads it.
    b.controller_life.dictionaries.class(id(101)).static_fields.write(Some(id(301)));
    for t in [n::OWNER,n::CONTAINER_OWNER,n::MODIFY,n::TRIGGERABLE]{b.buff_modifier.once.entry(t).or_default().write(1);}
    for(s,o)in[(300,0x70),(301,0),(300,0x678),(300,0x180)]{b.buff_modifier.patches.entry((id(s),o)).or_default().write(None);}
}
#[test]
fn actual_owner_and_newbuff_container_getter_share_independent_entries_and_raw_fields(){
    let mut b=battle();assert!(b.native_buff_owner(77).unwrap_err().contains("method0600fe2c raw once byte"));profile(&mut b);
    let f=b.buff_bindings.reset_fields(77);f.container.write(None);assert!(b.native_buff_owner(77).unwrap_err().contains("null container"));f.container.write(Some(id(6)));
    b.buff_modifier.once[&n::CONTAINER_OWNER].write(0);assert!(b.native_buff_owner(77).unwrap_err().contains("metadata GOTc727b80"));assert!(b.native_container_owner(id(6)).unwrap_err().contains("metadata GOTc727b80"));
    b.buff_modifier.once[&n::CONTAINER_OWNER].write(1);b.buff_bindings.container_owner(id(6)).write(None);assert_eq!(b.native_buff_owner(77).unwrap(),None);assert_eq!(b.native_container_owner(id(6)).unwrap(),None);
    b.buff_modifier.patches[&(id(301),0)].write(Some(id(99)));assert!(b.native_buff_owner(77).unwrap_err().contains("method0600ff1c independent patched"));assert!(b.native_container_owner(id(6)).unwrap_err().contains("method0600ff1c independent patched"));
}
#[test]
fn actual_parent_ordinary_does_not_supply_child_entry_and_fields_cannot_supply_once(){
    let mut b=battle();profile(&mut b);let f=b.buff_bindings.reset_fields(77);f.container.write(Some(id(6)));b.buff_bindings.container_owner(id(6)).write(None);
    b.native_buff_method_entry(n::MODIFY).unwrap();b.buff_modifier.once[&n::OWNER].write(2);assert!(b.native_buff_owner(77).unwrap_err().contains("metadata GOTc60a218"));assert_eq!(b.buff_modifier.once[&n::OWNER].read(),Some(2));
    b.buff_modifier.once[&n::OWNER].write(1);b.buff_modifier.patches[&(id(300),0x70)].write(Some(id(98)));assert!(b.native_buff_owner(77).unwrap_err().contains("method0600fe2c independent patched"));
}
#[test]
fn actual_triggerable_requires_own_entry_and_masks_only_after_entry_success(){
    let mut b=battle();let f=b.buff_bindings.reset_fields(77);f.reset.timing.triggerable.write(19);assert!(b.native_buff_set_triggerable(77,255).unwrap_err().contains("raw once byte"));assert_eq!(f.reset.timing.triggerable.read(),Some(19));profile(&mut b);
    b.buff_modifier.patches[&(id(300),0x180)].write(Some(id(99)));assert!(b.native_buff_set_triggerable(77,255).unwrap_err().contains("method0600fe4e independent patched"));assert_eq!(f.reset.timing.triggerable.read(),Some(19));
    b.buff_modifier.patches[&(id(300),0x180)].write(None);b.native_buff_set_triggerable(77,254).unwrap();assert_eq!(f.reset.timing.triggerable.read(),Some(0));b.native_buff_set_triggerable(77,255).unwrap();assert_eq!(f.reset.timing.triggerable.read(),Some(1));
}
#[test]
fn actual_timer_wait_true_needs_own_metadata_but_never_needs_unused_fp(){
    let mut b=battle();assert!(b.native_timer_reset(id(7),1).unwrap_err().contains("raw once byte"));let t=b.buff_timing.fields(id(7));t.period.write(17);t.remaining.write(23);
    b.buff_modifier.once.entry(n::RESET).or_default().write(2);assert!(b.native_timer_reset(id(7),1).unwrap_err().contains("metadata GOTc65a7e8"));assert_eq!(t.remaining.read(),Some(23));assert_eq!(b.buff_modifier.once[&n::RESET].read(),Some(2));
    b.buff_modifier.once[&n::RESET].write(3);b.native_timer_reset(id(7),255).unwrap();assert_eq!(t.remaining.read(),Some(17));assert!(b.buff_timing.fp_ready.read().is_none());
}
#[test]
fn actual_reset_period_publishes_period_before_child_entry_failure_without_remaining_write(){
    let mut b=battle();let t=b.buff_timing.fields(id(7));t.period.write(17);t.remaining.write(23);b.buff_timing.fp_ready.write(true);b.buff_timing.ts_math_ready.write(true);b.buff_modifier.once.entry(n::RESET_PERIOD).or_default().write(1);
    assert!(b.native_timer_reset_period(id(7),77,1).unwrap_err().contains("method0600657a raw once byte"));assert_eq!((t.period.read(),t.remaining.read()),(Some(77),Some(23)));
    b.buff_modifier.once.entry(n::RESET).or_default().write(0);assert!(b.native_timer_reset_period(id(7),99,0).unwrap_err().contains("metadata GOTc65a7e8"));assert_eq!((t.period.read(),t.remaining.read()),(Some(99),Some(23)));
    b.buff_modifier.once[&n::RESET].write(1);b.native_timer_reset_period(id(7),-1,1).unwrap();assert_eq!((t.period.read(),t.remaining.read()),(Some(0),Some(0)));
}
#[test]
fn actual_timer_entry_precedes_missing_record_and_every_method_keeps_its_own_once(){
    let mut b=battle();for token in [n::RESET,n::RESET_PERIOD,n::INVALID,n::REMAINING]{b.buff_modifier.once.entry(token).or_default().write(0);}
    assert!(b.native_timer_mark_invalid(id(7)).unwrap_err().contains("metadata GOTc65a7e8"));assert!(b.native_timer_set_remaining(id(7),2).unwrap_err().contains("metadata GOTc5fdfb0"));
    for token in [n::RESET,n::RESET_PERIOD,n::INVALID,n::REMAINING]{assert_eq!(b.buff_modifier.once[&token].read(),Some(0));}

}
#[test]
fn actual_cold_class_and_unknown_static_patch_are_not_ordinary_profiles(){
    let mut b=battle();profile(&mut b);b.controller_life.dictionaries.class(id(100)).initialized.write(0);assert!(b.native_buff_method_entry(n::OWNER).unwrap_err().contains("cold lock/cctor"));
    let mut b=battle();profile(&mut b);b.buff_modifier.patches.remove(&(id(300),0x70));assert!(b.native_buff_method_entry(n::OWNER).unwrap_err().contains("patch cell unproduced"));
}
