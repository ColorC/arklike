//! Branch expectations from integer-source.asm; FP status follows the actual
//! FRINTM/FCVTMS/FCMP sequence. Scripted children are not a native Host oracle.
use crate::{blackboard_query::{self as n,EntryHost,ListHost,Host,IntHost,Head},buff_binding::Handle,native_floor_int as fp};
use std::collections::BTreeMap;
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
struct H{log:Vec<String>,fail:usize,flags:BTreeMap<u32,u8>,patch:Option<Handle>,found:bool,bits:u32,inline:u8,control:u32,status:u32,change_on_metadata:bool}
impl H{
    fn new()->Self{Self{log:vec![],fail:0,flags:BTreeMap::from([(n::NUMBER,1),(n::TRY_INT,1),(n::DEFAULT_INT,1)]),patch:None,found:true,bits:(-1.5f32).to_bits(),inline:1,control:0,status:0,change_on_metadata:false}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}
}
impl EntryHost for H{
    fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;Ok(self.flags[&t])}
    fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("metadata:{s:x}"))?;if self.change_on_metadata{self.bits=99f32.to_bits();}Ok(())}
    fn publish_once(&mut self,t:u32)->Result<(),String>{self.step(format!("publish:{t:x}"))?;self.flags.insert(t,1);Ok(())}
    fn statics(&mut self)->Result<Option<Handle>,String>{self.step("statics")?;Ok(Some(id(300)))}
    fn patch(&mut self,_:Handle,o:u32)->Result<Option<Handle>,String>{self.step(format!("patch:{o:x}"))?;Ok(self.patch)}
}
impl ListHost for H{
    fn size(&mut self,_:Handle)->Result<i32,String>{self.step("size")?;Ok(self.found as i32)}
    fn items(&mut self,_:Handle)->Result<Option<Handle>,String>{self.step("items")?;Ok(Some(id(11)))}
    fn length(&mut self,_:Handle)->Result<u32,String>{self.step("length")?;Ok(1)}
    fn tail(&mut self,_:Handle,_:i32)->Result<Option<Handle>,String>{self.step("tail")?;Ok(None)}
    fn head(&mut self,_:Handle,_:i32)->Result<Head,String>{self.step("head")?;Ok(Head{key:Some(id(20)),number:self.bits,padding:0x12345678})}
}
impl Host for H{
    fn string_empty(&mut self,s:Option<Handle>)->Result<u32,String>{self.step("empty")?;Ok(s.is_none() as u32)}
    fn get_method(&mut self)->Result<Option<Handle>,String>{self.step("method")?;Ok(None)}
    fn compare(&mut self,_:Option<Handle>,_:Option<Handle>,_:u8)->Result<i32,String>{self.step("compare")?;Ok(0)}
    fn fp_class(&mut self)->Result<(),String>{panic!("TryGetInt must not invoke Common FP class")}
    fn single(&mut self,_:u32)->Result<i64,String>{panic!("TryGetInt must not invoke FP.Single")}
}
impl IntHost for H{
    fn floor_once(&mut self)->Result<u8,String>{self.step("floor-once")?;Ok(self.inline)}
    fn publish_floor_once(&mut self)->Result<(),String>{self.step("publish-floor")?;self.inline=1;Ok(())}
    fn math_class(&mut self)->Result<(),String>{self.step("math-class")}
    fn floor_i32(&mut self,b:u32)->Result<i32,String>{self.step(format!("convert:{b:08x}"))?;let o=fp::convert(b,self.control,self.status)?;self.status=o.status;Ok(o.value)}
}
#[test]
fn integer_entries_have_independent_once_and_original_patch_offsets(){
    for(t,o)in[(n::TRY_INT,0xb8),(n::DEFAULT_INT,0x100)]{for raw in [0,2,254]{let mut h=H::new();h.flags.insert(t,raw);n::entry(t,&mut h).unwrap();assert_eq!(h.log,[format!("once:{t:x}"),"metadata:c6bd430".into(),format!("publish:{t:x}"),"statics".into(),format!("patch:{o:x}")]);assert_eq!(h.flags[&t],1);}let mut h=H::new();h.patch=Some(id(9));assert!(n::entry(t,&mut h).unwrap_err().contains("independent patch"));}
}
#[test]
fn false_number_writes_zero_without_inline_entry_math_or_fp_state(){
    let mut h=H::new();h.found=false;h.inline=0;h.control=u32::MAX;let mut out=77;assert_eq!(n::try_int(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap(),0);assert_eq!(out,0);assert_eq!(h.status,0);assert!(!h.log.iter().any(|s|s=="floor-once"));
}
#[test]
fn inline_byte_uses_nonzero_not_bit0_and_metadata_cannot_change_captured_single(){
    for raw in [1,2,254,255]{let mut h=H::new();h.inline=raw;let mut out=0;n::try_int(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap();assert_eq!(out,-2);assert_eq!(h.inline,raw);assert!(!h.log.iter().any(|s|s.starts_with("metadata:")));}
    let mut h=H::new();h.inline=0;h.change_on_metadata=true;let mut out=0;n::try_int(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap();assert_eq!(out,-2);assert_eq!(h.inline,1);assert_eq!(h.bits,99f32.to_bits());let p=h.log.iter().position(|s|s=="floor-once").unwrap();assert_eq!(&h.log[p..p+4],["floor-once","metadata:c649c08","publish-floor","math-class"]);
}
#[test]
fn default_is_only_selected_after_false_and_warning_does_not_add_ordinary_calls(){
    for warning in [0,1,255]{let mut h=H::new();assert_eq!(n::int_default(id(10),Some(id(20)),123,warning,&mut h).unwrap(),-2);assert!(h.log.iter().any(|s|s=="once:6007870"));let mut h=H::new();h.found=false;assert_eq!(n::int_default(id(10),Some(id(20)),i32::MIN,warning,&mut h).unwrap(),i32::MIN);}
}
#[test]
fn every_child_failure_preserves_original_prefix_and_prevents_integer_out(){
    for found in [false,true]{let mut base=H::new();base.found=found;base.inline=0;n::try_int(id(10),Some(id(20)),&mut base,&mut |_|Ok(())).unwrap();for fail in 1..=base.log.len(){let mut h=H::new();h.found=found;h.inline=0;h.fail=fail;let mut out=77;assert_eq!(n::try_int(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);assert_eq!(out,77);}}
    let mut h=H::new();assert_eq!(n::try_int(id(10),Some(id(20)),&mut h,&mut |_|Err("out Host".into())).unwrap_err(),"out Host");assert_eq!(h.status,fp::IXC);
}
#[test]
fn native_sequence_handles_all_binary32_classes_and_conversion_boundaries(){
    for(bits,value,flags)in[(0,0,0),(0x80000000,0,0),(0x3f800000,1,0),(0x3fc00000,1,fp::IXC),(0xbfc00000,-2,fp::IXC),(1,0,fp::IXC),(0x80000001,-1,fp::IXC),(0x7f800000,i32::MIN,fp::IOC),(0xff800000,i32::MIN,fp::IOC),(0x7fc00001,0,fp::IOC),(0x7f800001,0,fp::IOC),(0x7f7fffff,i32::MAX,fp::IOC),(0xff7fffff,i32::MIN,fp::IOC),(0x4f000000,i32::MAX,fp::IOC),(0xcf000000,i32::MIN,0),(0x4effffff,2147483520,0),(0xcf000001,i32::MIN,fp::IOC),(0x3f7fffff,0,fp::IXC),(0xbf7fffff,-1,fp::IXC)]{
        for mode in 0..4{for dn in [0,1<<25]{let initial=0x08000008;let o=fp::convert(bits,(mode<<22)|dn,initial).unwrap();assert_eq!((o.value,o.status),(value,initial|flags),"bits={bits:08x}");}}
    }
}
#[test]
fn flush_sets_input_denormal_without_inexact_and_unsupported_context_is_not_defaulted(){
    for bits in [1,0x007fffff,0x80000001,0x807fffff]{let o=fp::convert(bits,1<<24,0x11).unwrap();assert_eq!(o.value,0);assert_eq!(o.status,0x11|fp::IDC);}
    for c in [1,2,4,1<<8,1<<12,1<<15,1<<26,1<<31]{assert!(fp::convert(0x3f800000,c,0).unwrap_err().contains("FPCR controls/traps unsupported"));}
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){let q=&mut b.buff_blackboards.query;q.blackboard_class.write(Some(id(500)));for t in [n::TRY_INT,n::DEFAULT_INT,n::NUMBER]{q.once.entry(t).or_default().write(1);}for o in [0xb8,0x100,0x160]{q.patches.entry((id(600),o)).or_default().write(None);}b.controller_life.dictionaries.class(id(500)).static_fields.write(Some(id(600)));b.buff_reset_inputs.string_length(id(20)).write(3);}
fn numeric(b:&mut Battle<NullSink>,bits:u32){b.buff_blackboards.fields(id(10)).size.write(1);b.buff_blackboards.fields(id(10)).items.write(Some(id(11)));let q=&mut b.buff_blackboards.query;q.get_method.write(None);q.compare_once.write(1);let a=q.array(id(11));a.length.write(1);let p=a.slots.entry(0).or_default();p.key.write(Some(id(20)));p.number.write(bits);p.padding.write(0);p.text.write(None);}
fn math(b:&mut Battle<NullSink>){let q=&mut b.buff_blackboards.query;q.floor_once.write(2);q.math_class.write(Some(id(501)));q.floating.control.write(0);q.floating.status.write(0);b.controller_life.dictionaries.class(id(501)).initialized.write(1);}
#[test]
fn actual_false_out_can_start_unknown_and_has_no_fp_or_math_dependency(){
    let mut b=battle();profile(&mut b);b.buff_blackboards.fields(id(10)).size.write(0);let out=b.buff_bindings.reset_fields(77).reset.timing.count;assert!(out.read().is_none());assert_eq!(b.native_blackboard_try_int_field(id(10),Some(id(20)),out.clone()).unwrap(),0);assert_eq!(out.read(),Some(0));assert!(b.buff_blackboards.query.floor_once.read().is_none());assert!(b.buff_blackboards.query.floating.status.read().is_none());assert_eq!(b.native_blackboard_int_default(id(10),Some(id(20)),-99,0).unwrap(),-99);
}
#[test]
fn actual_numeric_success_needs_independent_inline_math_and_live_fp_state(){
    let mut b=battle();profile(&mut b);numeric(&mut b,(-1.5f32).to_bits());let mut out=77;assert!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap_err().contains("inline floor raw once"));assert_eq!(out,77);
    b.buff_blackboards.query.floor_once.write(0);assert!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap_err().contains("metadata GOTc649c08"));assert_eq!(b.buff_blackboards.query.floor_once.read(),Some(0));math(&mut b);assert_eq!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap(),1);assert_eq!(out,-2);assert_eq!(b.buff_blackboards.query.floating.status.read(),Some(fp::IXC));assert!(b.buff_modifier.fp_class.read().is_none());
}
#[test]
fn actual_unknown_fpcr_fpsr_and_enabled_trap_controls_never_write_out(){
    let mut b=battle();profile(&mut b);numeric(&mut b,1);b.buff_blackboards.query.floor_once.write(1);b.buff_blackboards.query.math_class.write(Some(id(501)));b.controller_life.dictionaries.class(id(501)).initialized.write(1);let mut out=77;
    assert!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap_err().contains("active FPCR"));b.buff_blackboards.query.floating.control.write(0);assert!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap_err().contains("active FPSR"));b.buff_blackboards.query.floating.status.write(9);b.buff_blackboards.query.floating.control.write(1<<8);assert!(b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap_err().contains("FPCR controls/traps unsupported"));assert_eq!(out,77);assert_eq!(b.buff_blackboards.query.floating.status.read(),Some(9));
}
#[test]
fn actual_fz_and_exception_flags_preserve_existing_context_and_raw_i32(){
    let mut b=battle();profile(&mut b);numeric(&mut b,0x80000001);math(&mut b);b.buff_blackboards.query.floating.control.write(1<<24);b.buff_blackboards.query.floating.status.write(0x08000008);let mut out=77;b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap();assert_eq!(out,0);assert_eq!(b.buff_blackboards.query.floating.status.read(),Some(0x08000008|fp::IDC));
    b.buff_blackboards.query.array(id(11)).slots[&0].number.write(0x7f800000);b.native_blackboard_try_int(id(10),Some(id(20)),&mut out).unwrap();assert_eq!(out,i32::MIN);assert_eq!(b.buff_blackboards.query.floating.status.read(),Some(0x08000008|fp::IDC|fp::IOC));
}
#[test]
fn actual_parent_patch_and_child_entries_remain_independent_and_rollback_keeps_context(){
    let mut b=battle();let mut out=77;assert!(b.native_blackboard_try_int(id(10),None,&mut out).unwrap_err().contains("method06007870 raw once"));profile(&mut b);b.buff_blackboards.query.once[&n::TRY_INT].write(0);assert!(b.native_blackboard_int_default(id(10),None,8,0).unwrap_err().contains("metadata GOTc6bd430"));assert_eq!(out,77);b.buff_blackboards.query.once[&n::TRY_INT].write(1);b.buff_blackboards.query.patches[&(id(600),0x100)].write(Some(id(9)));assert!(b.native_blackboard_int_default(id(10),None,8,0).unwrap_err().contains("method06007879 independent patch"));assert_eq!(out,77);
}
