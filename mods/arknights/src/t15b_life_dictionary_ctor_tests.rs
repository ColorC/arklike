//! Current source branches; scripted CLR/allocation below are child contracts.
use crate::{buff_binding::Handle,list_dict_life::{Arena,CTOR},life_dictionary_ctor::{self as n,Host}};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn schema()->Arena{
    let mut a=Arena::default();a.ctor_method.write(id(10));a.method(id(10)).binding.write(CTOR);
    for (m,c) in [(10,100),(11,101),(12,100),(13,103),(14,104),(15,103)]{a.method(id(m)).class.write(Some(id(c)));}
    for (c,t) in [(100,200),(101,201),(103,203)]{a.class(id(c)).table.write(Some(id(t)));a.class(id(c)).flags.write(0x81);}
    a.class(id(101)).initialized.write(1);a.class(id(104)).flags.write(1);
    for (t,o,v) in [(200,0x60,101),(200,0x58,11),(200,0x68,12),(200,0xa8,13),(200,0x88,104),(200,0xc0,14),(201,0,101),(203,0,103),(203,8,15)]{a.table_fields(id(t)).entries.entry(o).or_default().write(Some(id(v)));}
    for (c,s,v) in [(101,301,Some(id(900))),(103,303,Some(id(800)))]{a.class(id(c)).static_fields.write(Some(id(s)));a.static_fields(id(s)).reference.write(v);}
    a.fields(id(1));a.equality_barrier.enabled.write(0);a
}
#[test]fn actual_constructor_writes_items_and_given_equality_without_zeroing_other_fields(){
    let mut a=schema();a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap();let f=a.fields(id(1));assert_eq!(f.items.read(),Some(Some(id(900))));assert_eq!(f.equality.read(),Some(Some(id(400))));assert!(f.size.read().is_none());assert!(f.version.read().is_none());assert!(a.array_fields(id(900)).class.read().is_none());
}
#[test]fn actual_constructor_preserves_existing_raw_count_version_and_copies_known_null_static(){
    let mut a=schema();a.static_fields(id(301)).reference.write(None);let f=a.fields(id(1));f.size.write(-9);f.version.write(u32::MAX);a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap();assert_eq!((f.items.read(),f.size.read(),f.version.read()),(Some(None),Some(-9),Some(u32::MAX)));
}
#[test]fn root_binding_flags_and_class_initialization_are_independent_actual_requirements(){
    let mut a=schema();a.method(id(10)).binding.write(crate::list_dict_life::GET);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("MethodSpec/class-inst mismatch"));
    let mut a=schema();a.class(id(101)).flags.write(0x80);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("setup2367d08"));assert!(a.fields(id(1)).items.read().is_none());
    let mut a=schema();a.class(id(101)).initialized.write(0);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("initialization23ca958"));assert_eq!(a.class(id(101)).initialized.read(),Some(0));
    let mut a=schema();a.class(id(101)).initialized.write(i32::MIN);a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap();
}
#[test]fn unknown_class_status_is_never_ready_and_unknown_static_is_never_empty(){
    let mut a=schema();a.table_fields(id(200)).entries.get(&0x60).unwrap().write(Some(id(102)));a.class(id(102)).flags.write(1);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("initialized+e0"));
    let mut a=schema();a.class(id(101)).static_fields.write(None);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("static storage"));assert!(a.fields(id(1)).items.read().is_none());
    let mut a=schema();a.class(id(101)).static_fields.write(Some(id(302)));a.static_fields(id(302));assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("static+0"));
}
#[test]fn actual_items_and_equality_barriers_preserve_their_separate_write_prefixes(){
    let mut a=schema();a.equality_barrier=Default::default();assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("cecad98"));let f=a.fields(id(1));assert_eq!(f.items.read(),Some(Some(id(900))));assert!(f.equality.read().is_none());
    let mut a=schema();a.equality_barrier.enabled.write(1);let f=a.fields(id(1));f.items_address.write(0x1000010);a.equality_barrier.cards.entry(64).or_default().write(4);assert!(a.construct_dictionary(Some(id(1)),Some(id(400))).unwrap_err().contains("field address"));assert_eq!(f.equality.read(),Some(Some(id(400))));assert_eq!(a.equality_barrier.cards[&64].read(),Some(5));
}
#[test]fn set_equals_nonnull_bypasses_methodinfo_and_every_default_comparer_dependency(){
    let mut a=Arena::default();a.fields(id(1));a.equality_barrier.enabled.write(0);n::set_equals(Some(id(1)),Some(id(400)),None,&mut a).unwrap();assert_eq!(a.fields(id(1)).equality.read(),Some(Some(id(400))));assert!(a.fields(id(1)).items.read().is_none());
    assert!(n::set_equals(None,Some(id(400)),None,&mut a).unwrap_err().contains("receiver after"));
}
#[test]fn original_base_object_ret_does_not_move_null_check_before_class_and_static_reads(){
    let mut a=schema();assert!(n::base_list(None,id(11),&mut a).unwrap_err().contains("items write"));a.class(id(101)).flags.write(0);assert!(n::base_list(None,id(11),&mut a).unwrap_err().contains("setup2367d08"));
}
#[test]fn actual_warm_comparer_getter_does_not_require_initialized_e0_or_an_allocator(){
    let mut a=schema();assert!(a.class(id(103)).initialized.read().is_none());assert_eq!(n::get_default(id(13),&mut a).unwrap(),Some(id(800)));assert_eq!(a.static_fields(id(303)).reference.read(),Some(Some(id(800))));
}
#[test]fn actual_cold_comparer_request_and_delegate_allocator_are_separate_refusals(){
    let mut a=schema();a.static_fields(id(303)).reference.write(None);assert!(n::get_default(id(13),&mut a).unwrap_err().contains("67fdc94"));assert_eq!(a.static_fields(id(303)).reference.read(),Some(None));
    let mut a=schema();assert!(a.construct_dictionary(Some(id(1)),None).unwrap_err().contains("allocator23ca96c"));assert_eq!(a.fields(id(1)).items.read(),Some(Some(id(900))));assert!(a.fields(id(1)).equality.read().is_none());
}
struct H{a:Arena,log:Vec<String>,fail:usize,created:Option<Handle>,allocated:Option<Handle>,setup:Option<Handle>,init:bool,lazy:bool,barrier_replace:bool}
impl H{
    fn new()->Self{Self{a:schema(),log:vec![],fail:0,created:Some(id(801)),allocated:Some(id(600)),setup:None,init:false,lazy:false,barrier_replace:false}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}
}
impl Host for H{
    fn table(&mut self,m:Handle)->Result<Handle,String>{self.step(format!("table:{m}"))?;Host::table(&mut self.a,m)}
    fn class_table(&mut self,c:Handle)->Result<Handle,String>{self.step(format!("ctable:{c}"))?;Host::class_table(&mut self.a,c)}
    fn entry(&mut self,t:Handle,o:u32)->Result<Handle,String>{self.step(format!("entry:{t}:{o:x}"))?;Host::entry(&mut self.a,t,o)}
    fn method_class(&mut self,m:Handle)->Result<Option<Handle>,String>{self.step(format!("mclass:{m}"))?;Host::method_class(&mut self.a,m)}
    fn resolve(&mut self,m:Handle,o:u32,r:bool)->Result<Handle,String>{self.step(format!("resolve:{m}:{o:x}:{r}"))?;let result=Host::resolve(&mut self.a,m,o,r)?;if self.lazy&&o==0xc0{self.a.table_fields(id(200)).entries.get(&0xc0).unwrap().write(Some(id(16)));}Ok(result)}
    fn class_flags(&mut self,c:Handle)->Result<u8,String>{self.step(format!("flags:{c}"))?;Host::class_flags(&mut self.a,c)}
    fn setup_class(&mut self,c:Handle)->Result<Handle,String>{self.step(format!("setup:{c}"))?;Ok(self.setup.expect("explicit setup return"))}
    fn initialized(&mut self,c:Handle)->Result<i32,String>{self.step(format!("e0:{c}"))?;Host::initialized(&mut self.a,c)}
    fn initialize(&mut self,c:Handle)->Result<(),String>{self.step(format!("init:{c}"))?;assert!(self.init);self.a.class(c).initialized.write(1);self.a.table_fields(id(200)).entries.get(&0x58).unwrap().write(Some(id(17)));Ok(())}
    fn static_reference(&mut self,c:Handle)->Result<Option<Handle>,String>{self.step(format!("static:{c}"))?;Host::static_reference(&mut self.a,c)}
    fn write_static_reference(&mut self,c:Handle,v:Option<Handle>)->Result<(),String>{self.step(format!("static-write:{c}:{v:?}"))?;Host::write_static_reference(&mut self.a,c,v)}
    fn static_barrier(&mut self,c:Handle,v:Option<Handle>)->Result<(),String>{self.step(format!("static-barrier:{c}:{v:?}"))?;Host::static_barrier(&mut self.a,c,v)}
    fn write_items(&mut self,r:Option<Handle>,v:Option<Handle>)->Result<(),String>{self.step("items-write")?;Host::write_items(&mut self.a,r,v)}
    fn write_equality(&mut self,r:Handle,v:Handle)->Result<(),String>{self.step(format!("equals-write:{v}"))?;Host::write_equality(&mut self.a,r,v)}
    fn barrier(&mut self,r:Handle,o:u32,v:Option<Handle>)->Result<(),String>{self.step(format!("barrier:{o:x}"))?;Host::barrier(&mut self.a,r,o,v)}
    fn memory_barrier(&mut self)->Result<(),String>{self.step("dmb")?;if self.barrier_replace{self.a.static_fields(id(303)).reference.write(Some(id(802)));}Host::memory_barrier(&mut self.a)}
    fn create_comparer(&mut self,m:Handle)->Result<Option<Handle>,String>{self.step(format!("create:{m}"))?;Ok(self.created)}
    fn allocate_delegate(&mut self,c:Handle)->Result<Option<Handle>,String>{self.step(format!("allocate:{c}"))?;Ok(self.allocated)}
    fn dispatch_flag(&mut self)->Result<u8,String>{self.step("dispatch")?;Host::dispatch_flag(&mut self.a)}
    fn object_class(&mut self,o:Handle)->Result<Handle,String>{self.step(format!("object-class:{o}"))?;Host::object_class(&mut self.a,o)}
    fn normalize_vtable(&mut self,c:Handle)->Result<(),String>{self.step(format!("normalize:{c}"))}
    fn virtual_equals(&mut self,c:Handle)->Result<Option<Handle>,String>{self.step(format!("virtual:{c}"))?;Host::virtual_equals(&mut self.a,c)}
    fn delegate_ctor(&mut self,r:Handle,t:Handle,m:Option<Handle>,c:Handle)->Result<(),String>{self.step(format!("delegate-ctor:{r}:{t}:{m:?}:{c}"))}
}
#[test]fn constructor_reloads_base_metadata_after_cctor_and_checks_setup_return_class(){
    let mut h=H::new();h.init=true;h.a.class(id(101)).initialized.write(0);h.a.method(id(17)).class.write(Some(id(101)));n::construct(Some(id(1)),Some(id(400)),id(10),&mut h).unwrap();assert!(h.log.iter().any(|x|x=="table:17"));
    let mut h=H::new();h.a.class(id(101)).flags.write(0);h.setup=Some(id(102));h.a.class(id(102)).initialized.write(1);h.a.class(id(102)).static_fields.write(Some(id(301)));n::construct(Some(id(1)),Some(id(400)),id(10),&mut h).unwrap();assert!(h.log.iter().any(|x|x=="e0:102"));
}
#[test]fn warm_getter_returns_captured_reference_before_the_memory_barrier_mutates_storage(){
    let mut h=H::new();h.barrier_replace=true;assert_eq!(n::get_default(id(13),&mut h).unwrap(),Some(id(800)));assert_eq!(h.log.last().unwrap(),"dmb");assert_eq!(h.a.static_fields(id(303)).reference.read(),Some(Some(id(802))));
}
#[test]fn cold_getter_publishes_even_known_null_and_freshly_resolves_both_owners(){
    for value in [None,Some(id(801))]{let mut h=H::new();h.a.static_fields(id(303)).reference.write(None);h.created=value;assert_eq!(n::get_default(id(13),&mut h).unwrap(),value);assert_eq!(h.a.static_fields(id(303)).reference.read(),Some(value));assert_eq!(h.log.iter().filter(|s|*s=="dmb").count(),2);let w=h.log.iter().position(|s|s.starts_with("static-write")).unwrap();assert!(h.log[w+1..].iter().any(|s|s=="mclass:13"));assert!(h.log.last().unwrap().starts_with("static-barrier"));}
}
fn default_host()->H{let mut h=H::new();h.a.comparer_dispatch_flag.write(0);h.a.object_class_field(id(800)).write(Some(id(105)));h.a.class(id(105)).virtual_equals.write(Some(id(700)));h}
#[test]fn every_default_set_equals_failure_preserves_only_the_completed_field_write(){
    let mut base=default_host();n::set_equals(Some(id(1)),None,Some(id(12)),&mut base).unwrap();
    for fail in 1..=base.log.len(){let mut h=default_host();h.fail=fail;assert_eq!(n::set_equals(Some(id(1)),None,Some(id(12)),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let written=base.log[..fail-1].iter().any(|s|s.starts_with("equals-write"));assert_eq!(h.a.fields(id(1)).equality.read().is_some(),written);}
}
#[test]fn default_path_allocates_and_prepares_ctor_before_checking_captured_null_comparer(){
    let mut h=default_host();h.a.static_fields(id(303)).reference.write(None);h.created=None;assert!(n::set_equals(Some(id(1)),None,Some(id(12)),&mut h).unwrap_err().contains("captured default comparer"));assert_eq!(&h.log[h.log.len()-2..],["allocate:104","resolve:12:c0:false"]);assert!(!h.log.iter().any(|x|x=="dispatch"));assert!(h.a.fields(id(1)).equality.read().is_none());
    let mut h=default_host();h.allocated=None;assert!(n::set_equals(Some(id(1)),None,Some(id(12)),&mut h).unwrap_err().contains("allocated Equality"));assert!(!h.log.iter().any(|x|x.starts_with("resolve:")));
}
#[test]fn default_path_uses_fresh_ctor_slot_virtual_method_and_raw_nonzero_dispatch_flag(){
    let mut h=default_host();h.lazy=true;h.a.comparer_dispatch_flag.write(0x80);n::set_equals(Some(id(1)),None,Some(id(12)),&mut h).unwrap();assert!(h.log.iter().any(|s|s=="normalize:105"));assert!(h.log.iter().any(|s|s=="delegate-ctor:600:800:Some(700):16"));assert_eq!(h.a.fields(id(1)).equality.read(),Some(Some(id(600))));let end=&h.log[h.log.len()-8..];assert_eq!(end,["mclass:12","object-class:800","ctable:100","virtual:105","entry:200:c0","delegate-ctor:600:800:Some(700):16","equals-write:600","barrier:28"]);
}
#[test]fn null_receiver_in_default_path_is_checked_after_delegate_construction(){
    let mut h=default_host();assert!(n::set_equals(None,None,Some(id(12)),&mut h).unwrap_err().contains("receiver after"));assert!(h.log.last().unwrap().starts_with("delegate-ctor"));
}
#[test]fn every_constructor_child_failure_keeps_only_completed_original_stores(){
    let mut base=H::new();n::construct(Some(id(1)),Some(id(400)),id(10),&mut base).unwrap();
    for fail in 1..=base.log.len(){let mut h=H::new();h.fail=fail;assert_eq!(n::construct(Some(id(1)),Some(id(400)),id(10),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let prefix=&base.log[..fail-1];let f=h.a.fields(id(1));assert_eq!(f.items.read().is_some(),prefix.iter().any(|s|s=="items-write"));assert_eq!(f.equality.read().is_some(),prefix.iter().any(|s|s.starts_with("equals-write")));}
}
#[test]fn every_cold_getter_child_failure_keeps_only_completed_publication(){
    let mut base=H::new();base.a.static_fields(id(303)).reference.write(None);n::get_default(id(13),&mut base).unwrap();
    for fail in 1..=base.log.len(){let mut h=H::new();h.a.static_fields(id(303)).reference.write(None);h.fail=fail;assert_eq!(n::get_default(id(13),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let published=base.log[..fail-1].iter().any(|s|s.starts_with("static-write"));assert_eq!(h.a.static_fields(id(303)).reference.read(),Some(if published{Some(id(801))}else{None}));}
}
#[test]fn controller_constructor_stage_is_gated_and_never_installs_a_whole_controller(){
    use crate::battle::{Battle,BattleOpts};let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,BattleOpts::default()).unwrap();b.controller_life.dictionaries=schema();assert!(b.controller_life.dictionaries.fields(id(1)).items.read().is_none());b.native_controller_construct_life_dictionary(id(1),Some(id(400))).unwrap();assert!(b.controller_life.fields.life_dict.read().is_none());
}
