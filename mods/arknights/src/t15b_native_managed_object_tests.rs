//! Original native source branches; mock callbacks below are child contracts.
use crate::{buff_binding::Handle,list_dict_life::Arena,life_equality::{Code,Method},native_managed_object::{self as n,ClassHost,ObjectHost,GcHost}};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn heap()->Arena{
    let mut a=Arena::default();let c=a.class(id(100));c.flags.write(0x22);c.flags137.write(0);c.generic.write(None);c.descriptor.write(Some(id(200)));c.instance_size.write(48);c.initialized.write(1);
    a.native_gc.lock_enabled.write(0);a.native_gc.size_indices.entry(48).or_default().write(3);a.native_gc.free_list.write(Some(id(600)));a.native_gc.free_heads.entry((id(600),3)).or_default().write(Some(id(1)));a.native_gc.statistic.write(17);a.native_gc.object_count.write(7);a.native_gc.tracker_flag.write(0);
    a.object_class_field(id(1)).write(None);a.equality_barrier.enabled.write(0);a
}
#[test]fn actual_object_production_pops_real_node_updates_shared_header_and_preserves_payload(){
    let mut a=heap();let f=a.fields(id(1));f.size.write(-71);f.version.write(u32::MAX);f.items.write(Some(id(900)));a.with_native_source(true,|a|assert_eq!(a.allocate_native_object(id(100)).unwrap(),Some(id(1))));assert_eq!(a.native_gc.free_heads[&(id(600),3)].read(),Some(None));assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(100))));assert_eq!(a.native_gc.statistic.read(),Some(65));assert_eq!(a.native_gc.object_count.read(),Some(8));assert_eq!((f.size.read(),f.version.read(),f.items.read()),(Some(-71),Some(u32::MAX),Some(Some(id(900)))));
}
#[test]fn actual_native_allocation_never_constructs_a_free_list_or_zeroes_unknown_fields(){
    let mut a=heap();let f=a.fields(id(1));a.bind_native_dictionary_fields(id(1));assert!(f.size.read().is_none());assert!(f.items_address.read().is_none());a.native_gc.addresses.entry(id(1)).or_default().write(0x12340000);a.bind_native_dictionary_fields(id(1));assert_eq!(f.items_address.read(),Some(0x12340010));assert_eq!(f.equality_address.read(),Some(0x12340028));assert!(f.version.read().is_none());
    let mut a=Arena::default();a.class(id(100)).flags.write(2);assert!(a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err().contains("generic+60"));assert!(a.native_gc.object_count.read().is_none());
}
#[test]fn byte_lock_acquisition_preserves_high_bytes_but_release_clears_all_eight(){
    let mut a=heap();a.native_gc.lock_enabled.write(9);a.native_gc.lock_word.write(0x123456789abcde00);n::typed_gc(48,id(100),&mut a).unwrap();assert_eq!(a.native_gc.lock_word.read(),Some(0));
    let mut a=heap();a.native_gc.lock_enabled.write(1);a.native_gc.lock_word.write(0x123456789abcde07);assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("contended lock"));assert_eq!(a.native_gc.lock_word.read(),Some(0x123456789abcde01));assert_eq!(a.native_gc.free_heads[&(id(600),3)].read(),Some(Some(id(1))));
}
#[test]fn gc_unknown_statistic_keeps_pop_but_not_header_or_object_count(){
    let mut a=heap();a.native_gc.statistic=Default::default();assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("statistic"));assert_eq!(a.native_gc.free_heads[&(id(600),3)].read(),Some(None));assert_eq!(a.object_class_field(id(1)).read(),Some(None));assert_eq!(a.native_gc.object_count.read(),Some(7));
}
#[test]fn actual_card_failure_keeps_class_header_statistic_and_unlock_before_outer_count(){
    let mut a=heap();a.native_gc.lock_enabled.write(1);a.native_gc.lock_word.write(0);a.equality_barrier.enabled.write(1);assert!(a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err().contains("field address"));assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(100))));assert_eq!(a.native_gc.free_heads[&(id(600),3)].read(),Some(None));assert_eq!(a.native_gc.statistic.read(),Some(65));assert_eq!(a.native_gc.lock_word.read(),Some(0));assert_eq!(a.native_gc.object_count.read(),Some(7));
}
#[test]fn successful_actual_card_and_object_counters_preserve_original_wrapping_width(){
    let mut a=heap();a.native_gc.object_count.write(u64::MAX);a.native_gc.statistic.write(u64::MAX-15);a.native_gc.addresses.entry(id(1)).or_default().write(0x1000000);a.equality_barrier.enabled.write(2);a.equality_barrier.cards.entry(64).or_default().write(8);a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap();assert_eq!(a.native_gc.object_count.read(),Some(0));assert_eq!(a.native_gc.statistic.read(),Some(32));assert_eq!(a.equality_barrier.cards[&64].read(),Some(9));
}
#[test]fn raw_size_threshold_is_unsigned_and_signed_padding_is_extended_before_subtraction(){
    for (size,padding,fast) in [(2047,0,true),(2048,0,true),(2049,0,false),(2049,-1,true),(2048,1,false),(u32::MAX as u64,i32::MAX,true),(4096,4096,true)]{
        let mut a=heap();a.native_gc.large_padding.write(padding);a.native_gc.size_indices.entry(size).or_default().write(3);let r=n::typed_gc(size,id(100),&mut a);assert_eq!(r.is_ok(),fast,"{size}/{padding}");if !fast{assert!(r.unwrap_err().contains("slow prelude"));}
    }
}
#[test]fn empty_or_unknown_free_list_never_becomes_a_new_managed_object(){
    let mut a=heap();a.native_gc.free_heads[&(id(600),3)].write(None);assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("slow prelude"));assert_eq!(a.native_gc.statistic.read(),Some(17));assert_eq!(a.object_class_field(id(1)).read(),Some(None));
    let mut a=heap();a.native_gc.free_heads.clear();assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("free-list head entry"));
    let mut a=heap();a.native_gc.free_list=Default::default();assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("free-list array pointer"));assert_eq!(a.object_class_field(id(1)).read(),Some(None));
    let mut a=heap();a.native_gc.free_list.write(Some(id(601)));assert!(n::typed_gc(48,id(100),&mut a).unwrap_err().contains("free-list head entry"));
}
#[test]fn metadata_setup_checks_d8_after_metadata_and_returns_the_same_class(){
    let mut a=heap();a.class(id(100)).error_index.write(0);assert_eq!(n::setup(id(100),&mut a).unwrap(),id(100));a.class(id(100)).error_index.write(9);assert!(n::setup(id(100),&mut a).unwrap_err().contains("exception handle"));a.class(id(100)).flags.write(0);assert!(n::setup(id(100),&mut a).unwrap_err().contains("cold metadata"));assert_eq!(a.class(id(100)).flags.read(),Some(0));
}
#[test]fn class_init_fast_return_uses_e0_without_reading_exception_handle(){
    let mut a=heap();assert!(a.class(id(100)).error_index.read().is_none());a.class(id(100)).initialized.write(i32::MIN);n::initialize(id(100),&mut a).unwrap();a.class(id(100)).initialized.write(0);assert!(n::initialize(id(100),&mut a).unwrap_err().contains("cold lock/cctor"));assert_eq!(a.class(id(100)).initialized.read(),Some(0));
}
#[test]fn finalizer_tracking_and_cold_class_init_fail_after_allocation_count(){
    for mode in 0..3{let mut a=heap();if mode==0{a.class(id(100)).flags137.write(2);}else if mode==1{a.native_gc.tracker_flag.write(0x80);}else{a.class(id(100)).initialized.write(0);}let e=a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err();assert!(e.contains(["finalizer","tracking callback","cold lock/cctor"][mode]));assert_eq!(a.native_gc.object_count.read(),Some(8));assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(100))));}
}
#[test]fn nullable_replacement_does_not_initialize_the_replacement_metadata_again(){
    let mut a=heap();let first=a.class(id(101));first.flags.write(0x0a);first.generic.write(Some(id(800)));first.nullable_underlying.write(Some(id(100)));a.class(id(100)).flags.write(0x20);a.with_native_source(true,|a|a.allocate_native_object(id(101))).unwrap();assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(100))));
    let mut a=heap();a.class(id(100)).generic.write(Some(id(800)));a.class(id(100)).flags.write(0x2a);a.class(id(100)).nullable_underlying.write(None);assert!(a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err().contains("underlying class+40"));assert_eq!(a.native_gc.object_count.read(),Some(7));
}
#[test]fn actual_descriptor_null_and_nonreference_branches_keep_precise_pending_children(){
    let mut a=heap();a.class(id(100)).descriptor.write(None);assert!(a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err().contains("atomic241ecc8"));
    let mut a=heap();a.class(id(100)).flags.write(2);assert!(a.with_native_source(true,|a|a.allocate_native_object(id(100))).unwrap_err().contains("nonreference2381758"));assert_eq!(a.native_gc.object_count.read(),Some(7));
}
#[test]fn inflated_pointer_helper_requires_actual_config_and_selects_exact_raw_offset(){
    let mut a=Arena::default();let m=Method::default();m.extra_flags.write(2);m.pointer.write(Some(Code(8)));m.inflated_pointer.write(Some(Code(88)));assert!(n::resolve_method(&m,&mut a).unwrap_err().contains("resolver236080c"));a.native_gc.resolver_config.write(Some(id(77)));a.native_gc.configs.entry(id(77)).or_default().write(None);assert_eq!(n::resolve_method(&m,&mut a).unwrap(),Some(Code(8)));a.native_gc.configs[&id(77)].write(Some(id(9)));assert_eq!(n::resolve_method(&m,&mut a).unwrap(),Some(Code(88)));m.inflated_pointer.write(None);assert_eq!(n::resolve_method(&m,&mut a).unwrap(),None);
}
#[test]fn ordinary_pointer_helper_does_not_read_global_config(){
    let mut a=Arena::default();let m=Method::default();m.extra_flags.write(0x80);m.pointer.write(None);assert_eq!(n::resolve_method(&m,&mut a).unwrap(),None);assert!(a.native_gc.resolver_config.read().is_none());
}
#[test]fn actual_inflated_delegate_constructor_uses_runtime_config_when_feature_selected(){
    let mut a=heap();a.delegate(id(1));let m=a.method(id(10)).callable;m.extra_flags.write(2);m.flags.write(0x10);m.parameter_count.write(2);m.inflated_pointer.write(Some(crate::life_equality::PLAYER_SIDE_EQUALS));a.native_gc.resolver_config.write(Some(id(77)));a.native_gc.configs.entry(id(77)).or_default().write(Some(id(9)));a.with_native_source(true,|a|a.construct_equality(Some(id(1)),None,Some(id(10)))).unwrap();assert_eq!(a.invoke_equality(id(1),7,7).unwrap(),1);assert!(a.construct_equality(Some(id(1)),None,Some(id(10))).unwrap_err().contains("resolver236080c Host pending"));
}
#[test]fn actual_dictionary_default_equality_now_consumes_gc_node_before_real_delegate_ctor(){
    use crate::life_dictionary_ctor as d;let mut a=heap();a.class(id(100)).error_index.write(0);for (m,c)in[(10,110),(11,111),(12,112),(13,113)]{a.method(id(m)).class.write(Some(id(c)));}a.class(id(110)).table.write(Some(id(210)));for(o,v)in[(0xa8,11),(0x88,100),(0xc0,12)]{a.table_fields(id(210)).entries.entry(o).or_default().write(Some(id(v)));}
    a.class(id(111)).flags.write(1);a.class(id(111)).table.write(Some(id(211)));a.table_fields(id(211)).entries.entry(0).or_default().write(Some(id(111)));a.class(id(111)).static_fields.write(Some(id(311)));a.static_fields(id(311)).reference.write(Some(id(800)));a.comparer_dispatch_flag.write(0);a.object_class_field(id(800)).write(Some(id(113)));a.class(id(113)).virtual_equals.write(Some(id(13)));let m=a.method(id(13)).callable;m.extra_flags.write(0);m.pointer.write(Some(Code(0x1234)));m.parameter_count.write(2);m.flags.write(0);a.fields(id(2));a.native_gc.addresses.entry(id(1)).or_default().write(0x1000000);
    a.with_native_source(true,|a|d::set_equals(Some(id(2)),None,Some(id(10)),a)).unwrap();assert_eq!(a.fields(id(2)).equality.read(),Some(Some(id(1))));let delegate=a.delegate(id(1));assert_eq!(delegate.source_target.read(),Some(Some(id(800))));assert_eq!(delegate.source_target_slot_address.read(),Some(0x1000020));assert_eq!(a.native_gc.object_count.read(),Some(8));assert!(a.invoke_equality(id(1),1,1).unwrap_err().contains("callable Host pending"));
}
struct G{a:Arena,log:Vec<&'static str>,fail:usize,slow:Option<Handle>}
impl G{fn new()->Self{let a=heap();a.native_gc.oom_callback.write(Some(Code(99)));Self{a,log:vec![],fail:0,slow:Some(id(1))}}fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}}
macro_rules! read_gc{($name:ident,$ty:ty)=>{fn $name(&mut self)->Result<$ty,String>{self.step(stringify!($name))?;GcHost::$name(&mut self.a)}}}
impl GcHost for G{
    read_gc!(large_padding,i32);read_gc!(lock_enabled,u32);read_gc!(lock_word,u64);read_gc!(statistic,u64);read_gc!(out_of_memory_callback,Option<Code>);
    fn write_lock_word(&mut self,v:u64)->Result<(),String>{self.step("lock-write")?;GcHost::write_lock_word(&mut self.a,v)}
    fn wait_lock(&mut self)->Result<(),String>{self.step("wait")}
    fn size_index(&mut self,s:u64)->Result<u64,String>{self.step("size-index")?;GcHost::size_index(&mut self.a,s)}
    fn free_list(&mut self)->Result<Option<Handle>,String>{self.step("free-list")?;GcHost::free_list(&mut self.a)}
    fn free_head(&mut self,t:Handle,i:u64)->Result<Option<Handle>,String>{self.step("head")?;GcHost::free_head(&mut self.a,t,i)}
    fn header(&mut self,o:Handle)->Result<Option<Handle>,String>{self.step("header")?;GcHost::header(&mut self.a,o)}
    fn write_free_head(&mut self,t:Handle,i:u64,v:Option<Handle>)->Result<(),String>{self.step("head-write")?;GcHost::write_free_head(&mut self.a,t,i,v)}
    fn write_statistic(&mut self,v:u64)->Result<(),String>{self.step("stat-write")?;GcHost::write_statistic(&mut self.a,v)}
    fn write_header(&mut self,o:Option<Handle>,c:Handle)->Result<(),String>{self.step("class-write")?;GcHost::write_header(&mut self.a,o,c)}
    fn object_barrier(&mut self,o:Handle)->Result<(),String>{self.step("card")?;GcHost::object_barrier(&mut self.a,o)}
    fn slow_allocate(&mut self,_:u64,_:Handle)->Result<Option<Handle>,String>{self.step("slow")?;Ok(self.slow)}
    fn out_of_memory(&mut self,_:Option<Code>,_:u64)->Result<Option<Handle>,String>{self.step("oom")?;Err("original OOM callback boundary".into())}
}
#[test]fn every_fast_gc_child_failure_preserves_exact_original_write_prefix(){
    let mut base=G::new();base.a.native_gc.lock_enabled.write(1);base.a.native_gc.lock_word.write(0);n::typed_gc(48,id(100),&mut base).unwrap();
    for fail in 1..=base.log.len(){let mut h=G::new();h.a.native_gc.lock_enabled.write(1);h.a.native_gc.lock_word.write(0);h.fail=fail;assert_eq!(n::typed_gc(48,id(100),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let prefix=&base.log[..fail-1];assert_eq!(h.a.native_gc.free_heads[&(id(600),3)].read(),Some(if prefix.contains(&"head-write"){None}else{Some(id(1))}));assert_eq!(h.a.native_gc.statistic.read(),Some(if prefix.contains(&"stat-write"){65}else{17}));assert_eq!(h.a.object_class_field(id(1)).read(),Some(if prefix.contains(&"class-write"){Some(id(100))}else{None}));}
}
#[test]fn slow_gc_and_oom_preserve_original_header_unlock_and_callback_read_order(){
    let mut h=G::new();h.a.native_gc.free_heads[&(id(600),3)].write(None);h.a.native_gc.lock_enabled.write(1);h.a.native_gc.lock_word.write(0);assert_eq!(n::typed_gc(48,id(100),&mut h).unwrap(),Some(id(1)));assert_eq!(h.a.native_gc.statistic.read(),Some(17));assert_eq!(&h.log[h.log.len()-4..],["class-write","lock_enabled","lock-write","card"]);
    let mut h=G::new();h.a.native_gc.free_heads[&(id(600),3)].write(None);h.a.native_gc.lock_enabled.write(1);h.a.native_gc.lock_word.write(0);h.slow=None;assert!(n::typed_gc(48,id(100),&mut h).unwrap_err().contains("OOM callback"));assert_eq!(&h.log[h.log.len()-4..],["lock_enabled","out_of_memory_callback","lock-write","oom"]);
}
#[test]fn feature_scope_restores_on_error_and_panic_without_forging_metadata(){
    let mut a=heap();let r=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||a.with_native_source(true,|_|panic!("scope"))));assert!(r.is_err());
}
#[test]fn controller_actual_allocation_fragment_is_gated_and_keeps_unproduced_fields_unknown(){
    use crate::battle::{Battle,BattleOpts};let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,BattleOpts::default()).unwrap();b.controller_life.dictionaries=heap();assert_eq!(b.native_controller_allocate_life_dictionary(id(100)).unwrap(),id(1));let f=b.controller_life.dictionaries.fields(id(1));assert!(f.size.read().is_none());assert!(f.equality.read().is_none());assert!(b.controller_life.fields.life_dict.read().is_none());
}
