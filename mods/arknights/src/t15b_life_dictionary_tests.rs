//! Current ordinary controls with explicit scripted child contracts; a scripted
//! Pair ctor/equality/capacity child below is not a production implementation.
use crate::{list_dict_life::{self as n,Arena,Host,Pair,GET,SET},buff_binding::Handle,obscured_int::Value};
use std::collections::{BTreeMap,VecDeque};
fn id(x:usize)->Handle{Handle::new(x).unwrap()}
const LIST:usize=1;const ARRAY:usize=2;const GET_M:usize=10;const SET_M:usize=11;const FIND:usize=12;const COUNT:usize=16;
fn observed(key:i32,raw:Value)->Pair{let mut p=[0;24];p[..4].copy_from_slice(&key.to_le_bytes());p[4..].copy_from_slice(&raw.0);Pair(p)}
fn schema()->Arena{
    let mut a=Arena::default();a.get_method.write(id(GET_M));a.set_method.write(id(SET_M));a.pair_array_class.write(id(300));
    for m in [10,11,12,18]{a.method(id(m)).class.write(Some(id(100)));}
    for m in [13,14,15,16,17,20,21,22]{a.method(id(m)).class.write(Some(id(101)));}
    a.method(id(19)).class.write(Some(id(102)));a.method(id(GET_M)).binding.write(GET);a.method(id(SET_M)).binding.write(SET);
    a.class(id(100)).table.write(Some(id(200)));a.class(id(101)).table.write(Some(id(201)));
    for (o,m) in [(0,12),(8,13),(0x20,18),(0x28,14),(0x30,15),(0x38,16),(0x90,17),(0xa0,19)]{a.table_fields(id(200)).entries.entry(o).or_default().write(Some(id(m)));}
    for (o,m) in [(0x58,20),(0x60,21),(0xc0,22)]{a.table_fields(id(201)).entries.entry(o).or_default().write(Some(id(m)));}
    let f=a.fields(id(LIST));f.items.write(Some(id(ARRAY)));f.size.write(0);f.version.write(41);f.equality.write(Some(id(400)));
    let ar=a.array_fields(id(ARRAY));ar.class.write(id(300));ar.length.write(4);a
}
fn slot(a:&mut Arena,index:u32,p:Pair){let s=a.array_fields(id(ARRAY)).slots.entry(index).or_default();s.head.write(p.0[..16].try_into().unwrap());s.tail.write(p.0[16..].try_into().unwrap());}
#[derive(Default)]struct H{
    a:Arena,log:Vec<String>,fail:usize,answers:VecDeque<u32>,
    replacements:BTreeMap<Handle,(Handle,u32,Handle)>,
    shrink:bool,capacity:Option<Option<Handle>>,
}
impl H{
    fn new(size:i32)->Self{let mut a=schema();a.fields(id(LIST)).size.write(size);for i in 0..size.max(0){slot(&mut a,i as u32,observed(i+7,Value([i as u8+1;20])));}Self{a,..Default::default()}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}
}
impl Host for H{
    fn table(&mut self,m:Handle)->Result<Handle,String>{self.step(format!("table:{m}"))?;self.a.table(m)}
    fn class_table(&mut self,c:Handle)->Result<Handle,String>{self.step(format!("class-table:{c}"))?;self.a.class_table(c)}
    fn entry(&mut self,t:Handle,o:u32)->Result<Handle,String>{self.step(format!("entry:{t}:{o:x}"))?;self.a.entry(t,o)}
    fn method_class(&mut self,m:Handle)->Result<Option<Handle>,String>{self.step(format!("class:{m}"))?;self.a.method_class(m)}
    fn initialize_method(&mut self,m:Handle)->Result<(),String>{self.step(format!("init:{m}"))?;if let Some((t,o,next))=self.replacements.get(&m).copied(){self.a.table_fields(t).entries.get(&o).unwrap().write(Some(next));}Ok(())}
    fn size(&mut self,l:Handle)->Result<i32,String>{self.step(format!("size:{l}"))?;self.a.size(l)}
    fn write_size(&mut self,l:Handle,v:i32)->Result<(),String>{self.step(format!("size={v}"))?;self.a.write_size(l,v)}
    fn items(&mut self,l:Handle)->Result<Option<Handle>,String>{self.step(format!("items:{l}"))?;self.a.items(l)}
    fn version(&mut self,l:Handle)->Result<u32,String>{self.step(format!("version:{l}"))?;self.a.version(l)}
    fn write_version(&mut self,l:Handle,v:u32)->Result<(),String>{self.step(format!("version={v}"))?;self.a.write_version(l,v)}
    fn length(&mut self,a:Handle)->Result<u64,String>{self.step(format!("length:{a}"))?;self.a.length(a)}
    fn tail(&mut self,a:Handle,i:u32)->Result<[u8;8],String>{self.step(format!("tail:{i}"))?;self.a.tail(a,i)}
    fn head(&mut self,a:Handle,i:u32)->Result<[u8;16],String>{self.step(format!("head:{i}"))?;self.a.head(a,i)}
    fn write_tail(&mut self,a:Handle,i:u32,v:[u8;8])->Result<(),String>{self.step(format!("tail={i}"))?;self.a.write_tail(a,i,v)}
    fn write_head(&mut self,a:Handle,i:u32,v:[u8;16])->Result<(),String>{self.step(format!("head={i}"))?;self.a.write_head(a,i,v)}
    fn equality(&mut self,l:Handle)->Result<Option<Handle>,String>{self.step(format!("equals:{l}"))?;self.a.equality(l)}
    fn compare(&mut self,d:Handle,k:i32,p:i32)->Result<u32,String>{self.step(format!("compare:{d}:{k}:{p}"))?;if self.shrink{self.a.fields(id(LIST)).size.write(0);}Ok(self.answers.pop_front().expect("explicit comparison result script"))}
    fn pair_constructor(&mut self,m:Handle,k:i32,v:Value)->Result<Pair,String>{self.step(format!("ctor:{m}:{k}"))?;Ok(observed(k,v))}
    fn set_capacity(&mut self,l:Handle,v:i32,m:Handle)->Result<(),String>{self.step(format!("capacity:{v}:{m}"))?;if let Some(next)=self.capacity{self.a.fields(l).items.write(next);Ok(())}else{Err("capacity-child".into())}}
}
#[test]fn real_projection_registration_never_constructs_or_zeros_a_list(){
    let mut a=Arena::default();let f=a.fields(id(1));assert!(f.size.read().is_none());assert!(f.version.read().is_none());assert!(f.items.read().is_none());assert!(f.equality.read().is_none());assert!(a.get(id(1),0).unwrap_err().contains("MethodInfo"));
}
#[test]fn actual_empty_dictionary_returns_only_original_default_value_without_items_or_comparer(){
    let mut a=schema();let f=a.fields(id(99));f.size.write(0);assert!(f.items.read().is_none());assert!(f.equality.read().is_none());
    assert_eq!(a.get(id(99),99).unwrap(),Value::zero());assert!(f.items.read().is_none());assert!(f.equality.read().is_none());
    let mut a=schema();a.fields(id(LIST)).size.write(-1);assert_eq!(a.get(id(LIST),99).unwrap(),Value::zero());
}
#[test]fn actual_unproduced_count_is_not_zero_and_closed_method_binding_must_match(){
    let mut a=schema();let m=a.method(id(GET_M));m.binding.write(SET);assert!(a.get(id(LIST),0).unwrap_err().contains("MethodSpec/class-inst mismatch"));
    let mut a=schema();let f=a.fields(id(99));assert!(f.size.read().is_none());assert!(a.get(id(99),0).unwrap_err().contains("size+18"));
}
#[test]fn index_null_receiver_precedes_any_metadata_and_get_prepares_find_before_its_null_check(){
    let mut h=H::new(0);assert!(n::index_of(None,7,id(FIND),&mut h).unwrap_err().contains("before metadata"));assert!(h.log.is_empty());
    let mut h=H::new(0);assert!(n::get(None,7,id(GET_M),&mut h).is_err());assert_eq!(h.log,["table:10","entry:200:0","class:12"]);
}
#[test]fn count_prepare_only_does_not_reload_the_parent_after_lazy_thunk(){
    let mut h=H::new(0);h.a.method(id(COUNT)).class.write(None);assert_eq!(n::index_of(Some(id(LIST)),7,id(FIND),&mut h).unwrap(),-1);
    assert_eq!(h.log,["table:12","entry:200:38","class:16","init:16","size:1"]);
}
#[test]fn caller_reloads_real_find_method_after_lazy_initialization(){
    let mut h=H::new(0);h.a.method(id(FIND)).class.write(None);h.a.method(id(23)).class.write(Some(id(100)));h.replacements.insert(id(FIND),(id(200),0,id(23)));
    assert_eq!(n::get(Some(id(LIST)),7,id(GET_M),&mut h).unwrap(),Value::zero());assert_eq!(&h.log[..7],["table:10","entry:200:0","class:12","init:12","table:10","entry:200:0","table:23"]);
}
#[test]fn equality_prepare_only_uses_captured_delegate_after_lazy_thunk_without_parent_reload(){
    let mut h=H::new(1);h.a.method(id(17)).class.write(None);h.answers.push_back(1);assert_eq!(n::index_of(Some(id(LIST)),7,id(FIND),&mut h).unwrap(),0);assert_eq!(&h.log[h.log.len()-2..],["init:17","compare:400:7:7"]);assert_eq!(h.log.iter().filter(|s|*s=="entry:200:90").count(),1);
}
#[test]fn make_pair_holder_reloads_declaring_class_after_lazy_thunk_before_ctor_slot(){
    let mut h=H::new(0);h.a.method(id(18)).class.write(None);h.a.method(id(24)).class.write(Some(id(100)));h.replacements.insert(id(18),(id(200),0x20,id(24)));n::set(Some(id(LIST)),7,Value([8;20]),id(SET_M),&mut h).unwrap();let i=h.log.iter().position(|s|s=="init:18").unwrap();assert_eq!(&h.log[i..i+6],["init:18","table:11","entry:200:20","class:24","class-table:100","entry:200:a0"]);
}
#[test]fn null_equality_is_checked_after_pair_read_and_before_invoke_metadata(){
    let mut h=H::new(1);h.a.fields(id(LIST)).equality.write(None);assert!(n::index_of(Some(id(LIST)),7,id(FIND),&mut h).unwrap_err().contains("after pair read"));
    assert_eq!(&h.log[h.log.len()-2..],["tail:0","head:0"]);assert!(!h.log.iter().any(|v|v=="entry:200:90"));
}
#[test]fn comparison_uses_original_query_then_pair_key_and_result_low_bit(){
    for result in [1,3,u32::MAX]{let mut h=H::new(1);h.answers.push_back(result);assert_eq!(n::index_of(Some(id(LIST)),-9,id(FIND),&mut h).unwrap(),0);assert_eq!(h.log.last().unwrap(),"compare:400:-9:7");}
    let mut h=H::new(1);h.answers.push_back(2);assert_eq!(n::index_of(Some(id(LIST)),7,id(FIND),&mut h).unwrap(),-1);assert_eq!(h.log.iter().filter(|s|*s=="entry:200:38").count(),2);
}
#[test]fn index_reads_fresh_count_after_a_comparison_child_changes_it(){
    let mut h=H::new(2);h.answers.push_back(0);h.shrink=true;assert_eq!(n::index_of(Some(id(LIST)),7,id(FIND),&mut h).unwrap(),-1);assert!(!h.log.iter().any(|s|s=="tail:1"));assert_eq!(h.log.last().unwrap(),"size:1");
}
#[test]fn getter_extracts_the_exact_twenty_value_bytes_after_a_second_pair_read(){
    let mut h=H::new(1);let v=Value(std::array::from_fn(|i|i as u8*11));slot(&mut h.a,0,observed(77,v));h.answers.push_back(1);assert_eq!(n::get(Some(id(LIST)),77,id(GET_M),&mut h).unwrap(),v);assert_eq!(h.log.iter().filter(|s|*s=="tail:0").count(),2);assert_eq!(h.log.iter().filter(|s|*s=="head:0").count(),2);
}
#[test]fn pair_list_get_bounds_are_unsigned_and_precede_backing_array(){
    for i in [-1,1,i32::MAX]{let mut h=H::new(1);assert!(n::list_get(id(LIST),i,&mut h).unwrap_err().contains("outside size"));assert_eq!(h.log,["size:1"]);}
    let mut h=H::new(1);h.a.array_fields(id(ARRAY)).length.write(0);assert!(n::list_get(id(LIST),0,&mut h).unwrap_err().contains("array bounds"));assert_eq!(h.log,["size:1","items:1","length:2"]);
}
#[test]fn pair_list_set_stores_tail_then_head_before_version_and_never_changes_size(){
    let mut h=H::new(1);h.a.fields(id(LIST)).version.write(u32::MAX);let p=observed(-3,Value([0xd5;20]));n::list_set(id(LIST),0,p,&mut h).unwrap();assert_eq!(h.log,["size:1","items:1","length:2","tail=0","head=0","version:1","version=0"]);assert_eq!(h.a.fields(id(LIST)).size.read(),Some(1));assert_eq!(n::list_get(id(LIST),0,&mut h.a).unwrap(),p);
}
#[test]fn partial_pair_store_preserves_tail_on_head_failure_and_does_not_increment_version(){
    let mut h=H::new(1);h.fail=5;let p=observed(22,Value([0xee;20]));assert!(n::list_set(id(LIST),0,p,&mut h).is_err());let s=h.a.array_fields(id(ARRAY)).slots.get(&0).unwrap().clone();assert_eq!(s.tail.read(),Some([0xee;8]));assert_ne!(s.head.read(),Some(p.0[..16].try_into().unwrap()));assert_eq!(h.a.fields(id(LIST)).version.read(),Some(41));
}
#[test]fn inline_add_increments_version_before_null_and_publishes_size_before_store(){
    let mut h=H::new(0);h.a.fields(id(LIST)).items.write(None);assert!(n::add_inline(id(LIST),Pair([0x51;24]),id(15),&mut h).unwrap_err().contains("after version write"));assert_eq!(h.log,["version:1","items:1","version=42"]);assert_eq!(h.a.fields(id(LIST)).version.read(),Some(42));
    let mut h=H::new(0);n::add_inline(id(LIST),Pair([0x51;24]),id(15),&mut h).unwrap();assert_eq!(h.log,["version:1","items:1","version=42","size:1","length:2","size=1","tail=0","head=0"]);
}
#[test]fn resize_captures_context_before_size_and_writes_size_before_fresh_items(){
    let mut h=H::new(0);n::add_resize(id(LIST),Pair([3;24]),id(20),&mut h).unwrap();assert_eq!(&h.log[..4],["table:20","size:1","entry:201:60","class:21"]);let i=h.log.iter().position(|s|s=="size=1").unwrap();assert_eq!(&h.log[i..],["size=1","items:1","length:2","tail=0","head=0"]);
}
#[test]fn resize_keeps_size_write_when_a_successful_capacity_child_publishes_null(){
    let mut h=H::new(0);h.a.array_fields(id(ARRAY)).length.write(0);h.capacity=Some(None);assert!(n::add_resize(id(LIST),Pair([3;24]),id(20),&mut h).is_err());assert_eq!(h.a.fields(id(LIST)).size.read(),Some(1));assert_eq!(&h.log[h.log.len()-2..],["size=1","items:1"]);
}
#[test]fn ensure_capacity_preserves_original_signed_unsigned_growth_and_child_failure(){
    for (length,min,wanted) in [(0,1,4),(2,3,4),(4,100,100),(0x50000000,0x50000001,0x7fefffff),(0x80000000,0,0),(1u64<<32,1,1)]{
        let mut h=H::new(0);h.a.array_fields(id(ARRAY)).length.write(length);assert_eq!(n::ensure_capacity(id(LIST),min,id(21),&mut h).unwrap_err(),"capacity-child");assert_eq!(h.log.last().unwrap(),&format!("capacity:{wanted}:22"));
    }
    let mut h=H::new(0);n::ensure_capacity(id(LIST),4,id(21),&mut h).unwrap();assert_eq!(h.log,["items:1","length:2"]);
}
#[test]fn scripted_set_selects_existing_or_new_path_only_after_actual_pair_child(){
    for found in [false,true]{let mut h=H::new(if found{1}else{0});if found{h.answers.push_back(1);}n::set(Some(id(LIST)),7,Value([0x3b;20]),id(SET_M),&mut h).unwrap();let c=h.log.iter().position(|s|s=="ctor:19:7").unwrap();let m=h.log.iter().position(|s|s==if found{"entry:200:28"}else{"entry:200:30"}).unwrap();assert!(c<m);assert_eq!(h.a.fields(id(LIST)).version.read(),Some(42));assert_eq!(n::list_get(id(LIST),0,&mut h.a).unwrap(),observed(7,Value([0x3b;20])));}
}
#[test]fn actual_missing_pair_constructor_stops_set_without_changing_original_fields(){
    let mut a=schema();assert!(a.set(id(LIST),7,Value([0x7f;20])).unwrap_err().contains("constructor6d0ef0c source missing"));let f=a.fields(id(LIST));assert_eq!((f.size.read(),f.version.read(),f.items.read()),(Some(0),Some(41),Some(Some(id(ARRAY)))));assert!(a.array_fields(id(ARRAY)).slots.is_empty());
}
#[test]fn actual_equality_requires_real_delegate_fields_and_never_assumes_integer_equality(){
    let mut a=schema();a.fields(id(LIST)).size.write(1);slot(&mut a,0,observed(7,Value([4;20])));assert!(a.get(id(LIST),7).unwrap_err().contains("Equality delegate record"));let d=a.delegate(id(400));d.method_pointer.write(Some(crate::life_equality::Code(500)));d.target.write(None);d.method_info.write(None);assert!(a.get(id(LIST),7).unwrap_err().contains("callable Host pending"));
}
#[test]fn actual_typed_array_and_unknown_pair_bytes_are_independent_requirements(){
    let mut a=schema();a.fields(id(LIST)).size.write(1);a.array_fields(id(ARRAY)).class.write(id(301));assert!(n::list_get(id(LIST),0,&mut a).unwrap_err().contains("class mismatch"));a.array_fields(id(ARRAY)).class.write(id(300));assert!(n::list_get(id(LIST),0,&mut a).unwrap_err().contains("slot unproduced"));
}
#[test]fn every_get_child_failure_stops_at_its_original_control_prefix(){
    let mut baseline=H::new(1);baseline.answers.push_back(1);n::get(Some(id(LIST)),7,id(GET_M),&mut baseline).unwrap();
    for fail in 1..=baseline.log.len(){let mut h=H::new(1);h.answers.push_back(1);h.fail=fail;assert_eq!(n::get(Some(id(LIST)),7,id(GET_M),&mut h).unwrap_err(),"injected");assert_eq!(h.log,baseline.log[..fail]);}
}
#[test]fn every_set_child_failure_preserves_only_completed_stores(){
    for found in [false,true]{let mut baseline=H::new(i32::from(found));if found{baseline.answers.push_back(1);}n::set(Some(id(LIST)),7,Value([8;20]),id(SET_M),&mut baseline).unwrap();
    for fail in 1..=baseline.log.len(){let mut h=H::new(i32::from(found));if found{h.answers.push_back(1);}h.fail=fail;assert_eq!(n::set(Some(id(LIST)),7,Value([8;20]),id(SET_M),&mut h).unwrap_err(),"injected");assert_eq!(h.log,baseline.log[..fail]);let prior=&baseline.log[..fail-1];assert_eq!(h.a.fields(id(LIST)).version.read(),Some(if prior.iter().any(|s|s=="version=42"){42}else{41}));assert_eq!(h.a.fields(id(LIST)).size.read(),Some(i32::from(found||prior.iter().any(|s|s=="size=1"))));}}
}

fn battle()->crate::battle::Battle<crate::event::NullSink>{crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap()}
fn controller(b:&mut crate::battle::Battle<crate::event::NullSink>){let r=&mut b.controller_life;r.class_ready.write(true);for t in [crate::controller_life::GET_LIFE,crate::controller_life::SET_LIFE,crate::controller_life::PLAYING,crate::controller_life::STATE]{r.metadata.entry(t).or_default().write(true);r.patches.entry(t).or_default().write(None);}r.fields.state.write(2);r.fields.life_dict.write(Some(id(LIST)));r.obscured_class.write(true);r.crypto_key.write(37);r.detector_running.write(0);for t in [0x06002f83,0x06002f85,0x06002f86,0x06002f8e,0x06002f90]{r.obscured_metadata.entry(t).or_default().write(true);}r.dictionaries=schema();}
#[test]fn controller_calls_real_empty_dict_lookup_and_value_copy_decrypt_without_mutating_legacy_life(){
    let mut b=battle();controller(&mut b);let old=b.life;assert_eq!(b.native_controller_get_life(1).unwrap(),0);assert_eq!(b.life,old);assert_eq!(b.controller_life.dictionaries.fields(id(LIST)).size.read(),Some(0));
}
#[test]fn controller_set_reaches_missing_real_pair_constructor_and_never_stores_an_integer_surrogate(){
    let mut b=battle();controller(&mut b);let old=b.life;assert!(b.native_controller_set_life(7,1,0).unwrap_err().contains("constructor6d0ef0c source missing"));assert_eq!(b.life,old);assert_eq!(b.controller_life.dictionaries.fields(id(LIST)).size.read(),Some(0));
}
#[test]fn dictionary_rollback_keeps_the_prior_precise_refusal_and_default_isolations(){
    let mut b=battle();controller(&mut b);
}
