//! Expected branches follow current81 bb-query-source.asm. Scripted callees
//! and supplied field cells are not an independent whole-query native oracle.
use crate::{blackboard_query::{self as n,EntryHost,ListHost,Host,CompareHost,Head,Pair},buff_binding::Handle};
use std::collections::BTreeMap;
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn pair(bits:u32,text:Option<Handle>)->Pair{Pair{head:Head{key:Some(id(20)),number:bits,padding:0x12345678},text}}
struct H{
    log:Vec<String>,fail:usize,flags:BTreeMap<u32,u8>,patch:Option<Handle>,size:i32,
    items:Option<Handle>,length:u32,rows:BTreeMap<i32,Pair>,lengths:BTreeMap<Handle,i32>,
    after_compare:Option<Pair>,after_empty:Option<Pair>,after_fp:Option<Pair>,compare_result:i32,
    compare_once:u8,compare_mode:Option<u32>,
}
impl H{
    fn new()->Self{Self{log:vec![],fail:0,flags:BTreeMap::from([(n::TRY_FP,1),(n::DEFAULT_FP,1),(n::NUMBER,1)]),patch:None,size:1,items:Some(id(11)),length:1,rows:BTreeMap::from([(0,pair(1.5f32.to_bits(),None))]),lengths:BTreeMap::from([(id(20),3),(id(30),0),(id(31),2)]),after_compare:None,after_empty:None,after_fp:None,compare_result:0,compare_once:1,compare_mode:None}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}
}
impl EntryHost for H{
    fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;Ok(self.flags[&t])}
    fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("metadata:{s:x}"))}
    fn publish_once(&mut self,t:u32)->Result<(),String>{self.step(format!("publish:{t:x}"))?;self.flags.insert(t,1);Ok(())}
    fn statics(&mut self)->Result<Option<Handle>,String>{self.step("statics")?;Ok(Some(id(300)))}
    fn patch(&mut self,_:Handle,o:u32)->Result<Option<Handle>,String>{self.step(format!("patch:{o:x}"))?;Ok(self.patch)}
}
impl ListHost for H{
    fn size(&mut self,_:Handle)->Result<i32,String>{self.step("size")?;Ok(self.size)}
    fn items(&mut self,_:Handle)->Result<Option<Handle>,String>{self.step("items")?;Ok(self.items)}
    fn length(&mut self,_:Handle)->Result<u32,String>{self.step("length")?;Ok(self.length)}
    fn tail(&mut self,_:Handle,i:i32)->Result<Option<Handle>,String>{self.step(format!("tail:{i}"))?;Ok(self.rows[&i].text)}
    fn head(&mut self,_:Handle,i:i32)->Result<Head,String>{self.step(format!("head:{i}"))?;Ok(self.rows[&i].head)}
}
impl Host for H{
    fn string_empty(&mut self,s:Option<Handle>)->Result<u32,String>{self.step(format!("empty:{s:?}"))?;let v=if let Some(s)=s{self.lengths[&s]==0}else{true};if s!=Some(id(20)){if let Some(p)=self.after_empty.take(){self.rows.insert(0,p);}}Ok(v as u32)}
    fn get_method(&mut self)->Result<Option<Handle>,String>{self.step("get-method")?;Ok(None)}
    fn compare(&mut self,l:Option<Handle>,r:Option<Handle>,c:u8)->Result<i32,String>{self.step(format!("compare:{l:?}:{r:?}:{c}"))?;if let Some(p)=self.after_compare.take(){self.rows.insert(0,p);}Ok(self.compare_result)}
    fn fp_class(&mut self)->Result<(),String>{self.step("fp-class")?;if let Some(p)=self.after_fp.take(){self.rows.insert(0,p);}Ok(())}
    fn single(&mut self,b:u32)->Result<i64,String>{self.step(format!("single:{b:08x}"))?;Ok(crate::buff_reset_timing::single(f32::from_bits(b)))}
}
impl CompareHost for H{
    fn compare_once(&mut self)->Result<u8,String>{self.step("compare-once")?;Ok(self.compare_once)}
    fn publish_compare_once(&mut self)->Result<(),String>{self.step("publish-compare")?;self.compare_once=1;Ok(())}
    fn distinct_compare(&mut self,_:Handle,_:Handle,c:u32)->Result<i32,String>{self.step(format!("culture:{c}"))?;self.compare_mode=Some(c);Ok(7)}
}
#[test]
fn query_entries_have_own_bit0_metadata_publication_and_three_static_offsets(){
    for(t,offset,slots)in[(n::TRY_FP,0xb0,vec![0xc6bd430,0xc65a7e8]),(n::DEFAULT_FP,0xf0,vec![0xc6bd430]),(n::NUMBER,0x160,vec![0xc6bd430,0xc628350,0xc6ca1e0])]{
        for raw in [0,2,254]{let mut h=H::new();h.flags.insert(t,raw);n::entry(t,&mut h).unwrap();assert_eq!(h.flags[&t],1);assert_eq!(&h.log[1..1+slots.len()],slots.iter().map(|s|format!("metadata:{s:x}")).collect::<Vec<_>>());assert_eq!(h.log.last().unwrap(),&format!("patch:{offset:x}"));}
        let mut h=H::new();h.flags.insert(t,255);n::entry(t,&mut h).unwrap();assert_eq!(h.flags[&t],255);assert_eq!(h.log.len(),3);
        let mut h=H::new();h.patch=Some(id(9));assert!(n::entry(t,&mut h).unwrap_err().contains("independent patch"));
    }
}
#[test]
fn entry_metadata_failures_keep_unpublished_byte_and_exact_prefix(){
    for t in [n::TRY_FP,n::DEFAULT_FP,n::NUMBER]{let mut base=H::new();base.flags.insert(t,0);n::entry(t,&mut base).unwrap();let publish=base.log.iter().position(|s|s.starts_with("publish:")).unwrap();for fail in 1..=publish+1{let mut h=H::new();h.flags.insert(t,0);h.fail=fail;assert_eq!(n::entry(t,&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);assert_eq!(h.flags[&t],0);}}
}
#[test]
fn empty_key_and_nonpositive_size_write_zero_without_unread_pair_dependencies(){
    for size in [i32::MIN,-1,0]{let mut h=H::new();h.size=size;h.items=None;let mut out=0xdeadbeef;assert_eq!(n::number(id(10),Some(id(20)),&mut out,&mut h).unwrap(),0);assert_eq!(out,0);assert!(!h.log.iter().any(|s|s=="get-method"));}
    let mut h=H::new();h.size=9;let mut out=9;assert_eq!(n::number(id(10),None,&mut out,&mut h).unwrap(),0);assert_eq!(out,0);assert!(!h.log.iter().any(|s|s=="size"));
    let mut h=H::new();h.lengths.insert(id(20),0);let mut out=9;n::number(id(10),Some(id(20)),&mut out,&mut h).unwrap();assert_eq!(out,0);assert!(!h.log.iter().any(|s|s=="size"));
}
#[test]
fn numeric_match_rereads_pair_three_times_and_uses_last_raw_number(){
    let mut h=H::new();h.after_compare=Some(pair(2.0f32.to_bits(),Some(id(30))));h.after_empty=Some(pair((-3.25f32).to_bits(),Some(id(31))));let mut out=0;
    assert_eq!(n::number(id(10),Some(id(20)),&mut out,&mut h).unwrap(),1);assert_eq!(out,(-3.25f32).to_bits());assert_eq!(h.log.iter().filter(|s|s.as_str()=="get-method").count(),3);
}
#[test]
fn matching_string_rows_are_skipped_and_count_is_fresh_after_callbacks(){
    let mut h=H::new();h.rows.insert(0,pair(1.0f32.to_bits(),Some(id(31))));h.rows.insert(1,pair(5.0f32.to_bits(),None));h.size=2;h.length=2;let mut out=0;
    assert_eq!(n::number(id(10),Some(id(20)),&mut out,&mut h).unwrap(),1);assert_eq!(out,5.0f32.to_bits());assert_eq!(h.log.iter().filter(|s|s.as_str()=="get-method").count(),5);
    let mut h=H::new();h.compare_result=17;let mut out=123;assert_eq!(n::number(id(10),Some(id(20)),&mut out,&mut h).unwrap(),0);assert_eq!(out,0);assert_eq!(h.log.iter().filter(|s|s.as_str()=="get-method").count(),1);assert_eq!(h.log.last().unwrap(),"size");
}
#[test]
fn list_get_keeps_unsigned_bounds_tail_head_order_and_padding(){
    let mut h=H::new();let p=n::list_get(id(10),0,None,&mut h).unwrap();assert_eq!(p.head.padding,0x12345678);assert_eq!(h.log,["size","items","length","tail:0","head:0"]);
    for i in [-1,1,i32::MAX]{let mut h=H::new();h.items=None;assert!(n::list_get(id(10),i,None,&mut h).unwrap_err().contains("index/size"));assert_eq!(h.log,["size"]);}
    let mut h=H::new();h.size=-1;assert!(n::list_get(id(10),0,None,&mut h).is_ok());let mut h=H::new();h.items=None;assert!(n::list_get(id(10),0,None,&mut h).unwrap_err().contains("null items"));let mut h=H::new();h.length=0;assert!(n::list_get(id(10),0,None,&mut h).unwrap_err().contains("array index"));
}
#[test]
fn try_fp_false_still_converts_and_writes_while_captured_bits_survive_class_callback(){
    let mut h=H::new();h.size=0;let mut out=77;assert_eq!(n::try_fp(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap(),0);assert_eq!(out,0);assert_eq!(&h.log[h.log.len()-2..],["fp-class","single:00000000"]);
    let mut h=H::new();h.after_fp=Some(pair(100.0f32.to_bits(),None));let mut out=0;assert_eq!(n::try_fp(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap(),1);assert_eq!(out,3i64<<31);
}
#[test]
fn fp_default_only_uses_default_on_false_and_enters_child_independently(){
    for warning in [0,1,255]{let mut h=H::new();assert_eq!(n::fp_default(id(10),Some(id(20)),-77,warning,&mut h).unwrap(),3i64<<31);let mut h=H::new();h.size=0;assert_eq!(n::fp_default(id(10),Some(id(20)),-77,warning,&mut h).unwrap(),-77);assert!(h.log.iter().any(|s|s=="once:600786f"));assert!(h.log.iter().any(|s|s=="once:6007885"));}
}
#[test]
fn each_query_child_failure_keeps_call_prefix_and_never_publishes_caller_out(){
    for size in [0,1]{let mut base=H::new();base.size=size;n::try_fp(id(10),Some(id(20)),&mut base,&mut |_|Ok(())).unwrap();for fail in 1..=base.log.len(){let mut h=H::new();h.size=size;h.fail=fail;let mut out=77;assert_eq!(n::try_fp(id(10),Some(id(20)),&mut h,&mut |v|{out=v;Ok(())}).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);assert_eq!(out,77);}}
    let mut h=H::new();assert_eq!(n::try_fp(id(10),Some(id(20)),&mut h,&mut |_|Err("out Host".into())).unwrap_err(),"out Host");
}
#[test]
fn string_bool_compare_runs_child_metadata_before_identity_or_null_prefix(){
    for raw in [0,1,2,255]{for(l,r,v)in[(None,None,0),(Some(id(20)),Some(id(20)),0),(None,Some(id(20)),-1),(Some(id(20)),None,1)]{let mut h=H::new();h.compare_once=0;assert_eq!(n::compare_bool(l,r,raw,&mut h).unwrap(),v);assert_eq!(h.log,["compare-once","metadata:c6f7f18","metadata:c6ceec8","publish-compare"]);assert_eq!(h.compare_once,1);}
        let mut h=H::new();assert_eq!(n::compare_bool(Some(id(20)),Some(id(21)),raw,&mut h).unwrap(),7);assert_eq!(h.compare_mode,Some(u32::from(raw&1)));
    }
    for fail in 1..=4{let mut h=H::new();h.compare_once=0;h.fail=fail;assert_eq!(n::compare_bool(None,None,1,&mut h).unwrap_err(),"injected");assert_eq!(h.compare_once,0);}
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){
    let q=&mut b.buff_blackboards.query;q.blackboard_class.write(Some(id(500)));for t in [n::TRY_FP,n::DEFAULT_FP,n::NUMBER]{q.once.entry(t).or_default().write(1);}for o in [0xb0,0xf0,0x160]{q.patches.entry((id(600),o)).or_default().write(None);}
    b.controller_life.dictionaries.class(id(500)).static_fields.write(Some(id(600))); // E0 deliberately unknown.
    b.buff_modifier.fp_class.write(Some(id(501)));b.controller_life.dictionaries.class(id(501)).initialized.write(1);b.buff_reset_inputs.string_length(id(20)).write(4);
}
fn numeric(b:&mut Battle<NullSink>){
    b.buff_blackboards.fields(id(10)).size.write(1);b.buff_blackboards.fields(id(10)).items.write(Some(id(11)));let q=&mut b.buff_blackboards.query;q.get_method.write(None);q.compare_once.write(1);let a=q.array(id(11));a.length.write(1);let f=a.slots.entry(0).or_default();f.key.write(Some(id(20)));f.number.write(1.5f32.to_bits());f.padding.write(0x456789ab);f.text.write(None);
}
#[test]
fn actual_empty_query_uses_shared_size_and_real_out_cell_without_reading_items_or_version(){
    let mut b=battle();profile(&mut b);let fields=b.buff_blackboards.fields(id(10));fields.size.write(0);let out=b.buff_bindings.reset_fields(77).reset.life_time;assert!(out.read().is_none());assert_eq!(b.native_blackboard_try_fp_field(id(10),Some(id(20)),out.clone()).unwrap(),0);assert_eq!(out.read(),Some(0));assert!(fields.items.read().is_none()&&fields.version.read().is_none());
    assert_eq!(b.native_blackboard_fp_default(id(10),Some(id(20)),-89,0).unwrap(),-89);let mut v=5;assert_eq!(b.native_blackboard_try_fp(id(999),None,&mut v).unwrap(),0);assert_eq!(v,0);
}
#[test]
fn actual_numeric_query_reads_real_pair_and_same_identity_only_after_compare_entry(){
    let mut b=battle();profile(&mut b);numeric(&mut b);let mut out=77;assert_eq!(b.native_blackboard_try_fp(id(10),Some(id(20)),&mut out).unwrap(),1);assert_eq!(out,3i64<<31);
    b.buff_blackboards.query.compare_once.write(0);out=77;assert!(b.native_blackboard_try_fp(id(10),Some(id(20)),&mut out).unwrap_err().contains("metadata GOTc6f7f18"));assert_eq!(out,77);assert_eq!(b.buff_blackboards.query.compare_once.read(),Some(0));
}
#[test]
fn actual_distinct_strings_need_literal_even_if_transport_lengths_agree(){
    let mut b=battle();profile(&mut b);numeric(&mut b);b.buff_blackboards.query.array(id(11)).slots[&0].key.write(Some(id(21)));b.buff_reset_inputs.string_length(id(21)).write(4);let mut out=77;
    assert!(b.native_blackboard_try_fp(id(10),Some(id(20)),&mut out).unwrap_err().contains("literal09c4103f"));assert_eq!(out,77);
}
#[test]
fn actual_source_and_child_entries_are_independent_of_fields_and_no_blackboard_e0_is_added(){
    let mut b=battle();let mut out=77;assert!(b.native_blackboard_try_fp(id(10),None,&mut out).unwrap_err().contains("method0600786f raw once"));assert_eq!(out,77);profile(&mut b);b.buff_blackboards.query.once[&n::NUMBER].write(0);assert!(b.native_blackboard_try_fp(id(10),None,&mut out).unwrap_err().contains("metadata GOTc6bd430"));assert_eq!(out,77);
    b.buff_blackboards.query.once[&n::NUMBER].write(1);assert_eq!(b.native_blackboard_try_fp(id(10),None,&mut out).unwrap(),0);assert_eq!(out,0);assert!(b.controller_life.dictionaries.class(id(500)).initialized.read().is_none());
}
#[test]
fn actual_fp_and_out_are_independent_and_patched_query_stops_before_out_write(){
    let mut b=battle();profile(&mut b);b.controller_life.dictionaries.class(id(501)).initialized.write(0);let mut out=77;assert!(b.native_blackboard_try_fp(id(10),None,&mut out).unwrap_err().contains("cold lock/cctor"));assert_eq!(out,77);
    b.controller_life.dictionaries.class(id(501)).initialized.write(1);for offset in [0xb0,0x160]{b.buff_blackboards.query.patches[&(id(600),offset)].write(Some(id(9)));assert!(b.native_blackboard_try_fp(id(10),None,&mut out).unwrap_err().contains("independent patch"));assert_eq!(out,77);b.buff_blackboards.query.patches[&(id(600),offset)].write(None);}
}
#[test]
fn actual_pair_padding_and_closed_method_input_cannot_be_inferred_or_skipped(){
    let mut b=battle();profile(&mut b);let f=b.buff_blackboards.fields(id(10));f.size.write(1);f.items.write(Some(id(11)));let a=b.buff_blackboards.query.array(id(11));a.length.write(1);let p=a.slots.entry(0).or_default();p.text.write(None);p.key.write(Some(id(20)));p.number.write(1.5f32.to_bits());let mut out=77;
    assert!(b.native_blackboard_try_fp(id(10),Some(id(20)),&mut out).unwrap_err().contains("get_Item MethodInfo"));b.buff_blackboards.query.get_method.write(None);assert!(b.native_blackboard_try_fp(id(10),Some(id(20)),&mut out).unwrap_err().contains("padding+c"));assert_eq!(out,77);
}
#[test]
fn actual_query_rollback_keeps_all_source_fields_and_uint32_domain_unchanged(){
    let mut b=battle();profile(&mut b);numeric(&mut b);let mut out=77;assert_eq!(out,77);assert_eq!(b.buff_blackboards.list(id(10)).unwrap().size.read(),Some(1));
}
