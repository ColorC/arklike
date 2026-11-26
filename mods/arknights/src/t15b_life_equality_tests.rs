//! Expected branches come from equality-source.asm; scripted reentry/failures
//! below test child boundaries, not an implementation of CLR allocation.
use crate::{buff_binding::Handle,life_equality::{self as n,Code,ConstructorHost,Fields,Method},list_dict_life::{Arena,Host,Pair,GET},obscured_int::Value};
fn id(x:usize)->Handle{Handle::new(x).unwrap()}
fn method(a:&mut Arena,flags:u8,extra:u8,count:u8){
    let m=a.method(id(500)).callable;m.pointer.write(Some(n::PLAYER_SIDE_EQUALS));m.flags.write(flags);m.extra_flags.write(extra);m.parameter_count.write(count);
}
fn arena()->Arena{let mut a=Arena::default();a.delegate(id(400));method(&mut a,0x10,0,2);a.equality_barrier.enabled.write(0);a}
fn construct(a:&mut Arena)->Result<(),String>{a.construct_equality(Some(id(400)),None,Some(id(500)))}
#[test]fn projection_registration_keeps_every_original_field_unknown(){
    let mut a=Arena::default();let d=a.delegate(id(400));assert!(d.base_pointer.read().is_none());assert!(d.method_pointer.read().is_none());assert!(d.source_target.read().is_none());assert!(d.target.read().is_none());assert!(d.method_info.read().is_none());assert!(d.multicast.read().is_none());assert!(d.source_target_slot_address.read().is_none());assert!(a.method(id(500)).callable.flags.read().is_none());assert!(a.equality_barrier.enabled.read().is_none());
}
#[test]fn static_two_constructor_writes_real_driver_and_invokes_the_bound_leaf(){
    let mut a=arena();construct(&mut a).unwrap();let d=a.delegate(id(400));assert_eq!(d.base_pointer.read(),Some(Some(n::PLAYER_SIDE_EQUALS)));assert_eq!(d.method_pointer.read(),Some(Some(n::STATIC_TWO)));assert_eq!(d.source_target.read(),Some(None));assert_eq!(d.target.read(),Some(Some(id(400))));assert_eq!(d.method_info.read(),Some(Some(id(500))));assert_eq!(d.multicast.read(),Some(n::MULTICAST));
    for (x,y) in [(i32::MIN,i32::MIN),(i32::MIN,i32::MAX),(-1,-1),(-1,0),(7,8),(i32::MAX,i32::MAX)]{assert_eq!(a.invoke_equality(id(400),x,y).unwrap(),u32::from(x==y));}
}
#[test]fn pointer_resolution_requires_actual_extra_flags_and_cold_branch_never_writes(){
    let mut a=Arena::default();let d=a.delegate(id(400));a.method(id(500));assert!(construct(&mut a).unwrap_err().contains("flags+53"));assert!(d.base_pointer.read().is_none());
    let mut a=arena();a.method(id(500)).callable.extra_flags.write(2);assert!(construct(&mut a).unwrap_err().contains("resolver236080c"));assert!(a.delegate(id(400)).base_pointer.read().is_none());
    let m=Method::default();m.extra_flags.write(0);assert!(n::resolve_method(&m).unwrap_err().contains("function+8"));
}
#[test]fn null_method_and_unallocated_receiver_are_not_filled_from_logical_handles(){
    let mut a=arena();assert!(a.construct_equality(Some(id(400)),None,None).unwrap_err().contains("MethodInfo before"));assert!(a.delegate(id(400)).base_pointer.read().is_none());
    assert!(a.construct_equality(Some(id(401)),None,Some(id(500))).unwrap_err().contains("allocated delegate"));
    assert!(a.construct_equality(None,None,Some(id(500))).unwrap_err().contains("first store"));
}
#[test]fn unknown_barrier_keeps_three_stores_and_stops_before_parameter_count(){
    let mut a=arena();a.equality_barrier=n::WriteBarrier::default();assert!(construct(&mut a).unwrap_err().contains("cecad98"));let d=a.delegate(id(400));assert_eq!(d.base_pointer.read(),Some(Some(n::PLAYER_SIDE_EQUALS)));assert_eq!(d.method_info.read(),Some(Some(id(500))));assert_eq!(d.source_target.read(),Some(None));assert!(d.target.read().is_none());assert!(d.method_pointer.read().is_none());assert!(d.multicast.read().is_none());
}
#[test]fn missing_count_stops_after_card_write_before_target_self(){
    let mut a=arena();
    // A separate actual MethodInfo has count unknown.
    let m=a.method(id(501)).callable;m.pointer.write(Some(n::PLAYER_SIDE_EQUALS));m.extra_flags.write(0);
    a.equality_barrier.enabled.write(9);let d=a.delegate(id(400));d.source_target_slot_address.write(0x12345020);
    let index=((0x12345020u64>>18)&0x7fff) as u32;a.equality_barrier.cards.entry(index).or_default().write(8);
    assert!(a.construct_equality(Some(id(400)),None,Some(id(501))).unwrap_err().contains("count+52"));assert_eq!(a.equality_barrier.cards[&index].read(),Some(8|(1u64<<0x5)));assert!(d.target.read().is_none());
}
#[test]fn unknown_static_flag_keeps_target_self_but_no_callable_or_multicast(){
    let mut a=arena();let m=a.method(id(501)).callable;m.pointer.write(Some(n::PLAYER_SIDE_EQUALS));m.extra_flags.write(0);m.parameter_count.write(2);
    assert!(a.construct_equality(Some(id(400)),None,Some(id(501))).unwrap_err().contains("flags+4c"));let d=a.delegate(id(400));assert_eq!(d.target.read(),Some(Some(id(400))));assert!(d.method_pointer.read().is_none());assert!(d.multicast.read().is_none());
}
#[test]fn instance_null_throws_after_self_target_without_installing_a_callable(){
    let mut a=arena();method(&mut a,0,0,2);assert!(construct(&mut a).unwrap_err().contains("instance-null target"));let d=a.delegate(id(400));assert_eq!(d.target.read(),Some(Some(id(400))));assert_eq!(d.source_target.read(),Some(None));assert!(d.method_pointer.read().is_none());assert!(d.multicast.read().is_none());
}
#[test]fn static_invoker_selection_uses_exact_param_count_and_extra_flag_bit_four(){
    for count in [0,1,2,3,255]{let mut a=arena();method(&mut a,0x90,0x90,count);construct(&mut a).unwrap();let d=a.delegate(id(400));assert_eq!(d.method_pointer.read(),Some(Some(if count==2{n::INVOKER_TWO}else{n::INVOKER_OTHER})));assert_eq!(d.target.read(),Some(Some(id(400))));assert!(a.invoke_equality(id(400),5,5).unwrap_err().contains("callable Host pending"));}
}
#[test]fn ordinary_fallback_preserves_nullable_function_pointer_and_original_target(){
    for (flags,count,target) in [(0x10,1,None),(0,2,Some(id(700)))]{let mut a=arena();method(&mut a,flags,0,count);a.method(id(500)).callable.pointer.write(None);a.construct_equality(Some(id(400)),target,Some(id(500))).unwrap();let d=a.delegate(id(400));assert_eq!(d.method_pointer.read(),Some(None));assert_eq!(d.target.read(),Some(target));assert_eq!(d.multicast.read(),Some(n::MULTICAST));assert!(a.invoke_equality(id(400),9,9).is_err());}
}
#[test]fn static_helper_reads_only_the_original_flag_bit(){
    for flags in 0..=255{let m=Method::default();m.flags.write(flags);assert_eq!(n::is_static(&m).unwrap(),u32::from(flags&0x10!=0));}
}
#[derive(Default)]struct Script{
    fields:Fields,method:Method,log:Vec<&'static str>,fail:usize,reenter:bool,
}
impl Script{
    fn new()->Self{let h=Self::default();h.method.pointer.write(Some(n::PLAYER_SIDE_EQUALS));h.method.extra_flags.write(0);h.method.flags.write(0);h.method.parameter_count.write(2);h}
    fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}
}
impl ConstructorHost for Script{
    fn resolve_method(&mut self,_:Option<Handle>)->Result<Option<Code>,String>{self.step("resolve")?;n::resolve_method(&self.method)}
    fn fields(&mut self,_:Handle)->Result<Fields,String>{self.step("fields")?;Ok(self.fields.clone())}
    fn barrier(&mut self,_:Handle,_:Option<Handle>)->Result<(),String>{self.step("barrier")}
    fn parameter_count(&mut self,_:Option<Handle>)->Result<u8,String>{self.step("count")?;n::known(&self.method.parameter_count,"count")}
    fn is_static(&mut self,_:Option<Handle>)->Result<u32,String>{self.step("static")?;if self.reenter{self.fields.base_pointer.write(Some(Code(777)));self.fields.source_target.write(Some(id(888)));}n::is_static(&self.method)}
    fn extra_flags(&mut self,_:Option<Handle>)->Result<u8,String>{self.step("extra")?;n::known(&self.method.extra_flags,"extra")}
}
#[test]fn fallback_rereads_both_fields_after_runtime_helper_reentry(){
    let mut h=Script::new();h.reenter=true;n::construct(Some(id(400)),Some(id(700)),Some(id(500)),&mut h).unwrap();assert_eq!(h.fields.method_pointer.read(),Some(Some(Code(777))));assert_eq!(h.fields.target.read(),Some(Some(id(888))));assert_eq!(h.log,["resolve","fields","barrier","count","static","fields"]);
}
#[test]fn every_constructor_child_failure_preserves_exact_original_write_prefix(){
    for flags in [0,0x10]{let mut base=Script::new();base.method.flags.write(flags);n::construct(Some(id(400)),Some(id(700)),Some(id(500)),&mut base).unwrap();
        for fail in 1..=base.log.len(){let mut h=Script::new();h.method.flags.write(flags);h.fail=fail;assert_eq!(n::construct(Some(id(400)),Some(id(700)),Some(id(500)),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let prefix=&base.log[..fail-1];assert_eq!(h.fields.base_pointer.read().is_some(),prefix.contains(&"fields"));assert_eq!(h.fields.target.read().is_some(),prefix.contains(&"count"));assert!(h.fields.multicast.read().is_none());}
    }
}
#[test]fn static_driver_uses_actual_invoke_target_and_forwards_known_null_methodinfo(){
    let mut a=arena();let d=a.delegate(id(400));d.method_pointer.write(Some(n::STATIC_TWO));d.method_info.write(None);d.target.write(Some(id(401)));d.base_pointer.write(Some(Code(777)));a.delegate(id(401)).base_pointer.write(Some(n::PLAYER_SIDE_EQUALS));assert_eq!(a.invoke_equality(id(400),4,4).unwrap(),1);
    a.delegate(id(401)).base_pointer.write(None);assert!(a.invoke_equality(id(400),4,4).unwrap_err().contains("binding is not inferred"));d.target.write(None);assert!(a.invoke_equality(id(400),4,4).unwrap_err().contains("invoke target"));
}
#[test]fn neither_direct_leaf_pointer_nor_unknown_delegate_gets_a_default_integer_comparator(){
    for ptr in [n::PLAYER_SIDE_EQUALS,n::MULTICAST,Code(123)]{let mut a=arena();let d=a.delegate(id(400));d.method_pointer.write(Some(ptr));d.method_info.write(None);d.target.write(None);assert!(a.invoke_equality(id(400),9,9).unwrap_err().contains("callable Host pending"));}
}
#[test]fn disabled_gc_barrier_reads_no_address_or_card_and_unknown_is_not_disabled(){
    let mut b=n::WriteBarrier::default();let slot=crate::buff_binding::Known::<u64>::default();assert!(b.apply(&slot).unwrap_err().contains("cecad98"));b.enabled.write(0);b.apply(&slot).unwrap();assert!(b.cards.is_empty());b.enabled.write(u32::MAX);assert!(b.apply(&slot).unwrap_err().contains("field address"));
}
#[test]fn enabled_gc_barrier_requires_a_produced_card_then_ors_exact_address_bits(){
    for address in [0u64,0xfff,0x1000,0x3f000,0x40000,0x1fffff000,0xffffffffffffffff]{let mut b=n::WriteBarrier::default();b.enabled.write(2);let slot=crate::buff_binding::Known::<u64>::default();slot.write(address);let index=((address>>18)&0x7fff) as u32;assert!(b.apply(&slot).unwrap_err().contains("card word"));let word=b.cards.entry(index).or_default().clone();assert!(b.apply(&slot).unwrap_err().contains("card word"));word.write(0x8000000000000005);b.apply(&slot).unwrap();assert_eq!(word.read(),Some(0x8000000000000005|(1u64<<((address>>12)&63))));assert_eq!(b.cards.len(),1);}
}
fn lookup()->Arena{
    let mut a=arena();construct(&mut a).unwrap();a.get_method.write(id(10));a.method(id(10)).binding.write(GET);a.pair_array_class.write(id(300));
    for m in [10,12,13,16,17]{a.method(id(m)).class.write(Some(id(100)));}a.class(id(100)).table.write(Some(id(200)));
    for (o,m) in [(0,12),(8,13),(0x38,16),(0x90,17)]{a.table_fields(id(200)).entries.entry(o).or_default().write(Some(id(m)));}
    let f=a.fields(id(1));f.size.write(2);f.items.write(Some(id(2)));f.equality.write(Some(id(400)));let ar=a.array_fields(id(2));ar.class.write(id(300));ar.length.write(2);
    for (i,key) in [1i32,7].into_iter().enumerate(){let mut raw=[i as u8+4;24];raw[..4].copy_from_slice(&key.to_le_bytes());let p=Pair(raw);let s=a.array_fields(id(2)).slots.entry(i as u32).or_default();s.head.write(p.0[..16].try_into().unwrap());s.tail.write(p.0[16..].try_into().unwrap());}a
}
#[test]fn actual_dictionary_lookup_calls_constructed_equality_and_returns_exact_value_bytes(){
    let mut a=lookup();assert_eq!(a.get(id(1),7).unwrap(),Value([5;20]));assert_eq!(a.get(id(1),1).unwrap(),Value([4;20]));assert_eq!(a.get(id(1),99).unwrap(),Value::zero());assert_eq!(a.fields(id(1)).size.read(),Some(2));assert!(a.fields(id(1)).version.read().is_none());
}
#[test]fn comparison_scope_restores_on_error_nested_calls_and_unwind(){
    let mut a=lookup();a.get(id(1),7).unwrap();
    a.with_equality_source(true,|h|{assert_eq!(h.compare(id(400),7,7).unwrap(),1);h.with_equality_source(false,|h|assert!(h.compare(id(400),7,7).is_err()));assert_eq!(h.compare(id(400),7,7).unwrap(),1);});
    let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||a.with_equality_source(true,|_|panic!("scope"))));assert!(result.is_err());assert!(a.compare(id(400),7,7).is_err());assert_eq!(a.get(id(1),7).unwrap(),Value([5;20]));
}
fn battle()->crate::battle::Battle<crate::event::NullSink>{crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap()}
#[test]fn controller_fragment_constructs_only_provided_delegate_and_rollback_stops_before_writes(){
    let mut b=battle();b.controller_life.dictionaries=arena();assert!(b.controller_life.dictionaries.delegate(id(400)).base_pointer.read().is_none());let old=b.life;b.native_controller_construct_life_equality(id(400),Some(id(500))).unwrap();assert_eq!(b.controller_life.dictionaries.invoke_equality(id(400),7,7).unwrap(),1);assert!(b.controller_life.fields.life_dict.read().is_none());assert_eq!(b.life,old);
}
#[test]fn controller_get_uses_the_same_profile_without_synthesizing_a_dictionary(){
    use crate::{controller_life as c};let mut b=battle();let r=&mut b.controller_life;r.class_ready.write(true);for token in [c::GET_LIFE]{r.metadata.entry(token).or_default().write(true);r.patches.entry(token).or_default().write(None);}r.fields.life_dict.write(Some(id(1)));r.dictionaries=lookup();
    // The comparison is reached before the separate ObscuredInt class Host.
    assert!(b.native_controller_get_life(7).unwrap_err().contains("ObscuredInt class"));assert!(b.native_controller_get_life(7).unwrap_err().contains("callable Host pending"));
}
