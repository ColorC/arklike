//! Branch expectations derive from current81 2419dc0/2419e9c/2419e44 ASM.
use crate::{buff_binding::Handle,list_dict_life::{Arena,NativeGcKind},native_gc_slow::{self as n,Host},native_managed_object as m};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn heap()->Arena{
    let mut a=Arena::default();let c=a.class(id(100));c.flags.write(0x22);c.flags137.write(0);c.generic.write(None);c.descriptor.write(Some(id(200)));c.instance_size.write(48);c.initialized.write(1);
    a.native_gc.lock_enabled.write(0);a.native_gc.size_indices.entry(48).or_default().write(3);a.native_gc.free_list.write(Some(id(600)));a.native_gc.free_heads.entry((id(600),3)).or_default().write(None);
    a.native_gc.kinds.entry(-7).or_default().free_list.write(Some(id(700)));a.native_gc.free_heads.entry((id(700),3)).or_default().write(Some(id(1)));a.object_class_field(id(1)).write(Some(id(2)));
    a.native_gc.statistic.write(17);a.native_gc.object_count.write(7);a.native_gc.tracker_flag.write(0);a.native_gc.epoch.write(11);a.native_gc.observed_epoch.write(11);a.native_gc.typed_kind.write(-7);a.native_gc.stack_counter.write(0);a.equality_barrier.enabled.write(0);a
}
#[test]fn original_typed_slow_reuses_actual_kind_list_then_outer_header_and_count(){
    let mut a=heap();let fields=a.fields(id(1));fields.size.write(-71);fields.version.write(u32::MAX);
    a.with_native_source(true,|a|{let _s=a.native_gc_slow_scope(true);assert_eq!(a.allocate_native_object(id(100)).unwrap(),Some(id(1)));});
    assert_eq!(a.native_gc.free_heads[&(id(700),3)].read(),Some(Some(id(2))));assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(100))));assert_eq!(a.native_gc.statistic.read(),Some(65));assert_eq!(a.native_gc.object_count.read(),Some(8));assert_eq!(a.native_gc.stack_counter.read(),Some(1));assert_eq!((fields.size.read(),fields.version.read()),(Some(-71),Some(u32::MAX)));
}
#[test]fn actual_kind_pop_clears_header_before_unknown_statistic_and_preserves_outer_count(){
    let mut a=heap();a.native_gc.statistic=Default::default();let e=a.with_native_source(true,|a|{let _s=a.native_gc_slow_scope(true);a.allocate_native_object(id(100))}).unwrap_err();assert!(e.contains("statistic"));assert_eq!(a.native_gc.free_heads[&(id(700),3)].read(),Some(Some(id(2))));assert_eq!(a.object_class_field(id(1)).read(),Some(None));assert_eq!(a.native_gc.object_count.read(),Some(7));assert_eq!(a.native_gc.stack_counter.read(),Some(0));
}
#[test]fn unavailable_children_keep_source_positions_and_never_fabricate_success(){
    let mut a=heap();a.native_gc.observed_epoch.write(0);a.native_gc.collection_enabled.write(1);a.native_gc.lock_enabled.write(1);a.native_gc.lock_word.write(9);assert!(n::prelude(&mut a).unwrap_err().contains("241e108"));assert_eq!(a.native_gc.lock_word.read(),Some(0));assert_eq!(a.native_gc.observed_epoch.read(),Some(0));
    let mut a=heap();a.native_gc.free_heads[&(id(700),3)].write(None);assert!(n::allocate(48,-7,&mut a).unwrap_err().contains("auxiliary+8"));a.native_gc.kinds[&-7].auxiliary.write(None);assert!(n::allocate(48,-7,&mut a).unwrap_err().contains("2418ce0"));a.native_gc.kinds[&-7].auxiliary.write(Some(id(900)));assert!(n::allocate(48,-7,&mut a).unwrap_err().contains("241e9a8"));
    let mut a=heap();a.native_gc.stack_counter.write(u32::MAX);assert!(n::adjust(Some(id(1)),&mut a).unwrap_err().contains("frame pointer"));assert_eq!(a.native_gc.stack_counter.read(),Some(0));a.native_gc.stack_counter.write(u32::MAX);a.native_gc.adjust_frame_pointer.write(0x400100);assert!(n::adjust(Some(id(1)),&mut a).unwrap_err().contains("2424d10"));
}
#[test]fn actual_epoch_kind_table_and_counters_remain_independent_unknown_cells(){
    let mut a=Arena::default();assert!(n::prelude(&mut a).unwrap_err().contains("epoch"));a.native_gc.epoch.write(1);a.native_gc.observed_epoch.write(1);n::prelude(&mut a).unwrap();assert!(a.native_gc.collection_enabled.read().is_none());assert!(n::typed_slow(48,&mut a).unwrap_err().contains("typed kind"));
    let mut a=heap();a.native_gc.kinds.insert(-7,NativeGcKind::default());assert!(n::allocate(48,-7,&mut a).unwrap_err().contains("kind free-list"));a.native_gc.kinds[&-7].free_list.write(None);assert!(n::allocate(48,-7,&mut a).unwrap_err().contains("null kind free-list"));assert_eq!(a.object_class_field(id(1)).read(),Some(Some(id(2))));
}
#[test]fn slow_scope_restores_on_error_panic_and_nested_rollback(){
    let mut a=heap();assert!(m::typed_gc(48,id(100),&mut a).unwrap_err().contains("slow prelude"));{
        let _outer=a.native_gc_slow_scope(true);{let _inner=a.native_gc_slow_scope(false);assert!(m::typed_gc(48,id(100),&mut a).unwrap_err().contains("slow prelude"));}m::typed_gc(48,id(100),&mut a).unwrap();}
    let mut a=heap();let _=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{let _s=a.native_gc_slow_scope(true);panic!("scope")}));assert!(m::typed_gc(48,id(100),&mut a).unwrap_err().contains("slow prelude"));
}
struct H{a:Arena,log:Vec<String>,fail:usize,large:Option<Handle>,aux:Option<Handle>,refill:Option<Handle>,fresh_epoch:Option<u64>,fresh_index:Option<u64>,fresh_table:Option<Handle>,after_collect_enabled:Option<u32>}
impl H{
 fn new()->Self{let a=heap();a.native_gc.collection_enabled.write(1);a.native_gc.adjust_frame_pointer.write(0x444447);Self{a,log:vec![],fail:0,large:Some(id(1)),aux:Some(id(900)),refill:Some(id(1)),fresh_epoch:None,fresh_index:None,fresh_table:None,after_collect_enabled:None}}
 fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.log.len()==self.fail{Err("injected".into())}else{Ok(())}}
}
macro_rules! get{($f:ident,$t:ty)=>{fn $f(&mut self)->Result<$t,String>{self.step(stringify!($f))?;Host::$f(&mut self.a)}}}
impl Host for H{
 get!(epoch,u64);get!(observed_epoch,u64);get!(collection_enabled,u32);get!(lock_enabled,u32);get!(lock_word,u64);get!(typed_kind,i32);get!(large_padding,i32);get!(statistic,u64);get!(stack_counter,u32);get!(adjust_frame_pointer,u64);
 fn write_observed_epoch(&mut self,v:u64)->Result<(),String>{self.step(format!("seen={v}"))?;Host::write_observed_epoch(&mut self.a,v)}
 fn write_lock_word(&mut self,v:u64)->Result<(),String>{self.step(format!("lock={v}"))?;Host::write_lock_word(&mut self.a,v)}
 fn wait_lock(&mut self)->Result<(),String>{self.step("wait")}
 fn collect_before_allocation(&mut self)->Result<(),String>{self.step("collect-before")?;if let Some(v)=self.fresh_epoch{self.a.native_gc.epoch.write(v);}if let Some(v)=self.after_collect_enabled{self.a.native_gc.lock_enabled.write(v);}Ok(())}
 fn size_index(&mut self,s:u64)->Result<u64,String>{self.step(format!("index:{s}"))?;Host::size_index(&mut self.a,s)}
 fn kind_table(&mut self,k:i32)->Result<Option<Handle>,String>{self.step(format!("kind:{k}"))?;Host::kind_table(&mut self.a,k)}
 fn free_head(&mut self,t:Handle,i:u64)->Result<Option<Handle>,String>{self.step(format!("head:{t}:{i}"))?;Host::free_head(&mut self.a,t,i)}
 fn header(&mut self,o:Handle)->Result<Option<Handle>,String>{self.step("next")?;Host::header(&mut self.a,o)}
 fn write_free_head(&mut self,t:Handle,i:u64,v:Option<Handle>)->Result<(),String>{self.step(format!("head-write:{t}:{i}"))?;Host::write_free_head(&mut self.a,t,i,v)}
 fn clear_header(&mut self,o:Handle)->Result<(),String>{self.step("clear-header")?;Host::clear_header(&mut self.a,o)}
 fn write_statistic(&mut self,v:u64)->Result<(),String>{self.step(format!("stat={v}"))?;Host::write_statistic(&mut self.a,v)}
 fn auxiliary(&mut self,k:i32)->Result<Option<Handle>,String>{self.step("auxiliary")?;Host::auxiliary(&mut self.a,k)}
 fn allocate_auxiliary(&mut self,b:u64)->Result<Option<Handle>,String>{self.step(format!("alloc-aux:{b}"))?;Ok(self.aux)}
 fn clear_auxiliary(&mut self,_:Handle,b:u64)->Result<(),String>{self.step(format!("clear-aux:{b}"))}
 fn write_auxiliary(&mut self,k:i32,o:Handle)->Result<(),String>{self.step("write-aux")?;Host::write_auxiliary(&mut self.a,k,o)}
 fn refill(&mut self,i:u64,k:i32)->Result<Option<Handle>,String>{self.step(format!("refill:{i}:{k}"))?;if let Some(t)=self.fresh_table{self.a.native_gc.kinds[&k].free_list.write(Some(t));}Ok(self.refill)}
 fn grow_size_map(&mut self,s:u64)->Result<(),String>{self.step(format!("grow:{s}"))?;if let Some(i)=self.fresh_index{self.a.native_gc.size_indices[&s].write(i);}if let Some(t)=self.fresh_table{self.a.native_gc.kinds[&-7].free_list.write(Some(t));}Ok(())}
 fn collect_small(&mut self)->Result<(),String>{self.step("collect-small")?;if let Some(i)=self.fresh_index{self.a.native_gc.size_indices[&48].write(i);}if let Some(t)=self.fresh_table{self.a.native_gc.kinds[&-7].free_list.write(Some(t));}Ok(())}
 fn allocate_large(&mut self,s:u64,k:i32,f:u32)->Result<Option<Handle>,String>{self.step(format!("large:{s}:{k}:{f}"))?;Ok(self.large)}
 fn write_stack_counter(&mut self,v:u32)->Result<(),String>{self.step(format!("counter={v}"))?;Host::write_stack_counter(&mut self.a,v)}
 fn clear_stack(&mut self,o:Option<Handle>,v:u64)->Result<Option<Handle>,String>{self.step(format!("stack:{v}"))?;Ok(o)}
}
#[test]fn prelude_short_circuits_and_uses_fresh_epoch_and_lock_flag_after_collection(){
 let mut h=H::new();n::prelude(&mut h).unwrap();assert_eq!(h.log,["epoch","observed_epoch"]);
 let mut h=H::new();h.a.native_gc.observed_epoch.write(0);h.a.native_gc.collection_enabled.write(0);n::prelude(&mut h).unwrap();assert_eq!(h.log,["epoch","observed_epoch","collection_enabled"]);
 let mut h=H::new();h.a.native_gc.observed_epoch.write(0);h.a.native_gc.lock_enabled.write(1);h.a.native_gc.lock_word.write(0xfedcba9876543200);h.fresh_epoch=Some(99);h.after_collect_enabled=Some(0);n::prelude(&mut h).unwrap();assert_eq!(h.a.native_gc.observed_epoch.read(),Some(99));assert_eq!(&h.log[3..],["lock_enabled","lock=0","collect-before","lock_enabled","epoch","seen=99"]);
 let mut h=H::new();h.a.native_gc.observed_epoch.write(0);h.after_collect_enabled=Some(1);h.a.native_gc.lock_word.write(0x12340000);n::prelude(&mut h).unwrap();assert_eq!(h.a.native_gc.lock_word.read(),Some(0x12340001));
}
#[test]fn large_size_padding_carry_and_statistics_follow_raw_u64_branches(){
 for(size,pad,request)in[(2049,0,2049),(2048,1,2049),(u64::MAX,1,u64::MAX),(2049,-1,u64::MAX)]{
   let mut h=H::new();h.a.native_gc.large_padding.write(pad);if pad==-1{h.a.native_gc.size_indices.entry(size).or_default().write(3);assert!(n::allocate(size,-7,&mut h).is_ok());assert!(!h.log.iter().any(|s|s.starts_with("large:")));continue}
   assert_eq!(n::allocate(size,-7,&mut h).unwrap(),Some(id(1)));assert!(h.log.contains(&format!("large:{request}:-7:0")));assert_eq!(h.a.native_gc.statistic.read(),Some(17u64.wrapping_add(size)));
 }
 let mut h=H::new();h.a.native_gc.large_padding.write(0);h.a.native_gc.statistic=Default::default();h.large=None;assert_eq!(n::allocate(2049,-7,&mut h).unwrap(),None);assert!(!h.log.contains(&"statistic".into()));
}
#[test]fn refill_keeps_captured_head_even_when_kind_descriptor_changes(){
 let mut h=H::new();h.a.native_gc.free_heads[&(id(700),3)].write(None);h.a.native_gc.kinds[&-7].auxiliary.write(Some(id(900)));h.fresh_table=Some(id(701));assert_eq!(n::allocate(48,-7,&mut h).unwrap(),Some(id(1)));assert_eq!(h.a.native_gc.kinds[&-7].free_list.read(),Some(Some(id(701))));assert_eq!(h.a.native_gc.free_heads[&(id(700),3)].read(),Some(Some(id(2))));assert!(!h.a.native_gc.free_heads.contains_key(&(id(701),3)));
}
#[test]fn auxiliary_allocation_zeroing_and_nulls_preserve_original_failure_prefixes(){
 let mut h=H::new();h.a.native_gc.free_heads[&(id(700),3)].write(None);h.a.native_gc.kinds[&-7].auxiliary.write(None);n::allocate(48,-7,&mut h).unwrap();assert_eq!(&h.log[3..8],["auxiliary","alloc-aux:1032","clear-aux:1032","write-aux","refill:3:-7"]);
 for is_aux in [true,false]{let mut h=H::new();h.a.native_gc.free_heads[&(id(700),3)].write(None);h.a.native_gc.kinds[&-7].auxiliary.write(None);if is_aux{h.aux=None}else{h.refill=None}assert_eq!(n::allocate(48,-7,&mut h).unwrap(),None);assert_eq!(h.a.native_gc.statistic.read(),Some(17));assert_eq!(h.a.native_gc.kinds[&-7].auxiliary.read(),Some(if is_aux{None}else{Some(id(900))}));}
}
#[test]fn zero_index_growth_and_collection_reload_size_and_kind_without_guessing_indices(){
 for enabled in [0,1]{let mut h=H::new();h.a.native_gc.collection_enabled.write(enabled);h.a.native_gc.size_indices[&48].write(0);h.a.native_gc.free_heads.entry((id(700),0)).or_default().write(None);h.a.native_gc.free_heads.entry((id(701),9)).or_default().write(Some(id(1)));h.fresh_index=Some(9);h.fresh_table=Some(id(701));n::allocate(48,-7,&mut h).unwrap();assert_eq!(h.a.native_gc.free_heads[&(id(701),9)].read(),Some(Some(id(2))));assert_eq!(h.a.native_gc.statistic.read(),Some(161));assert_eq!(h.log.iter().any(|s|s=="collect-small"),enabled==0);assert_eq!(h.log.iter().any(|s|s=="grow:48"),enabled!=0);}
 let mut h=H::new();h.a.native_gc.collection_enabled.write(0);h.a.native_gc.size_indices[&48].write(0);h.a.native_gc.free_heads.entry((id(700),0)).or_default().write(None);h.a.native_gc.kinds[&-7].auxiliary.write(Some(id(900)));n::allocate(48,-7,&mut h).unwrap();assert!(h.log.contains(&"grow:48".into()));assert!(h.log.contains(&"refill:0:-7".into()));assert_eq!(h.a.native_gc.statistic.read(),Some(17));
}
#[test]fn stack_adjust_wraps_product_and_uses_original_frame_aligned_limit(){
 for counter in [0,1,12,13,25,26,0x7fffffff,u32::MAX]{let mut h=H::new();h.a.native_gc.stack_counter.write(counter);assert_eq!(n::adjust(Some(id(1)),&mut h).unwrap(),Some(id(1)));let next=counter.wrapping_add(1);assert_eq!(h.a.native_gc.stack_counter.read(),Some(next));let expected=next.wrapping_mul(0xc4ec4ec5)<=0x13b13b13;assert_eq!(h.log.iter().any(|s|s=="adjust_frame_pointer"),expected);if expected{assert!(h.log.contains(&"stack:4457536".into()));}}
}
fn scenario(which:u8)->H{let mut h=H::new();match which{0=>{},1=>{h.a.native_gc.free_heads[&(id(700),3)].write(None);h.a.native_gc.kinds[&-7].auxiliary.write(None);},2=>{h.a.native_gc.observed_epoch.write(0);h.a.native_gc.lock_enabled.write(1);h.a.native_gc.lock_word.write(0);},3=>{h.a.native_gc.stack_counter.write(u32::MAX);},4=>{h.a.native_gc.large_padding.write(0);},_=>unreachable!()}h}
fn run(which:u8,h:&mut H)->Result<(),String>{match which{0|1=>n::allocate(48,-7,h).map(|_|()),2=>n::prelude(h),3=>n::adjust(Some(id(1)),h).map(|_|()),4=>n::allocate(4096,-7,h).map(|_|()),_=>unreachable!()}}
#[test]fn every_control_child_failure_keeps_exact_prefix_including_partial_writes(){
 for which in 0..5{let mut base=scenario(which);run(which,&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=scenario(which);h.fail=fail;assert_eq!(run(which,&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);let prefix=&base.log[..fail-1];if which==0||which==1{assert_eq!(h.a.object_class_field(id(1)).read(),Some(if prefix.contains(&"clear-header".into()){None}else{Some(id(2))}));assert_eq!(h.a.native_gc.free_heads[&(id(700),3)].read(),Some(if prefix.contains(&"head-write:700:3".into()){Some(id(2))}else if which==1{None}else{Some(id(1))}));}}}
}
#[test]fn controller_transports_slow_bit_and_retains_child_prefix_on_rollback(){
 use crate::battle::{Battle,BattleOpts};let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,BattleOpts::default()).unwrap();b.controller_life.dictionaries=heap();assert!(b.native_controller_allocate_life_dictionary(id(100)).unwrap_err().contains("slow prelude"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(7));assert_eq!(b.native_controller_allocate_life_dictionary(id(100)).unwrap(),id(1));assert!(b.controller_life.fields.life_dict.read().is_none());assert!(m::typed_gc(48,id(100),&mut b.controller_life.dictionaries).unwrap_err().contains("slow prelude"));
}
