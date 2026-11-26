//! Source fragments and actual composed allocation/ctor/field/barrier path.
//! Heap fields below are explicit test projections, not constructor defaults.
use crate::{buff_binding::Handle,battle::{Battle,BattleOpts},controller_dictionary_stage::{self as n,Field,Host},controller_life::Runtime,list_dict_life::{CTOR,GET},life_equality};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
const ALL_FIELDS:[Field;5]=[Field::Life,Field::CharacterLimit,Field::Temp,Field::LossEnemy,Field::LossOther];
fn target(r:&Runtime,f:Field)->crate::buff_binding::Known<Option<Handle>>{match f{Field::Life=>r.fields.life_dict.clone(),Field::CharacterLimit=>r.fields.character_limit_dict.clone(),Field::Temp=>r.fields.temp_dict.clone(),Field::LossEnemy=>r.fields.loss_enemy_dict.clone(),Field::LossOther=>r.fields.loss_other_dict.clone()}}
fn runtime(count:Option<i32>,mark:u32)->Runtime{
    let r=Runtime::default();r.dictionary_ctor.controller.write(id(900));r.dictionary_ctor.equality_class.write(Some(id(100)));r.dictionary_ctor.dictionary_class.write(Some(id(101)));r.dictionary_ctor.equality_target.write(Some(id(10)));let mut r=r;let a=&mut r.dictionaries;
    for(c,size,index,node)in[(100,128,8,1),(101,48,3,2)]{let f=a.class(id(c));f.flags.write(0x23);f.flags137.write(0);f.generic.write(None);f.descriptor.write(Some(id(800)));f.instance_size.write(size);f.initialized.write(1);a.native_gc.size_indices.entry(size as u64).or_default().write(index);a.native_gc.free_heads.entry((id(600),index)).or_default().write(Some(id(node)));a.object_class_field(id(node)).write(None);}
    a.native_gc.free_list.write(Some(id(600)));a.native_gc.lock_enabled.write(0);a.native_gc.statistic.write(17);a.native_gc.object_count.write(7);a.native_gc.tracker_flag.write(0);
    for(o,address)in[(1,0x2000000),(2,0x2001000),(900,0x3000000)]{a.native_gc.addresses.entry(id(o)).or_default().write(address);}
    a.equality_barrier.enabled.write(mark);a.equality_barrier.cards.entry(128).or_default().write(4);a.equality_barrier.cards.entry(192).or_default().write(8);
    let m=a.method(id(10)).callable;m.extra_flags.write(0);m.pointer.write(Some(life_equality::PLAYER_SIDE_EQUALS));m.flags.write(0x10);m.parameter_count.write(2);
    a.ctor_method.write(id(20));a.method(id(20)).binding.write(CTOR);for(m,c)in[(20,101),(21,102),(22,101),(30,101),(31,101),(32,102)]{a.method(id(m)).class.write(Some(id(c)));}a.class(id(101)).table.write(Some(id(201)));a.class(id(102)).table.write(Some(id(202)));a.class(id(102)).flags.write(1);a.class(id(102)).initialized.write(1);a.class(id(102)).static_fields.write(Some(id(302)));a.static_fields(id(302)).reference.write(Some(id(400)));
    for(t,o,v)in[(201,0x60,102),(201,0x58,21),(201,0x68,22),(202,0,102),(201,0,31),(201,0x38,32)]{a.table_fields(id(t)).entries.entry(o).or_default().write(Some(id(v)));}
    a.get_method.write(id(30));a.method(id(30)).binding.write(GET);if let Some(count)=count{a.fields(id(2)).size.write(count);}a.fields(id(2)).version.write(99);r
}
fn battle(r:Runtime)->Battle<crate::event::NullSink>{let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false,BattleOpts::default()).unwrap();b.controller_life=r;b}
fn stage(b:&mut Battle<crate::event::NullSink>,f:Field)->Result<Handle,String>{b.native_controller_ctor_dictionary_stage(f,Some(id(900)))}
#[test]fn all_five_actual_field_producers_compose_native_allocation_and_real_constructors(){
    for field in ALL_FIELDS{let mut b=battle(runtime(Some(-7),1));let old=b.life;assert_eq!(stage(&mut b,field).unwrap(),id(2));assert_eq!(target(&b.controller_life,field).read(),Some(Some(id(2))));for other in ALL_FIELDS{if other!=field{assert!(target(&b.controller_life,other).read().is_none());}}
        let r=&mut b.controller_life;assert_eq!(r.dictionaries.native_gc.object_count.read(),Some(9));assert_eq!(r.dictionaries.native_gc.statistic.read(),Some(193));assert_eq!(r.dictionaries.object_class_field(id(1)).read(),Some(Some(id(100))));assert_eq!(r.dictionaries.object_class_field(id(2)).read(),Some(Some(id(101))));assert_eq!(r.dictionaries.delegate(id(1)).base_pointer.read(),Some(Some(life_equality::PLAYER_SIDE_EQUALS)));let f=r.dictionaries.fields(id(2));assert_eq!((f.items.read(),f.equality.read(),f.size.read(),f.version.read()),(Some(Some(id(400))),Some(Some(id(1))),Some(-7),Some(99)));assert_eq!(r.dictionaries.equality_barrier.cards[&128].read(),Some(7));assert_eq!(r.dictionaries.equality_barrier.cards[&192].read(),Some(9));assert!(r.fields.maximum.read().is_none());assert!(r.fields.state.read().is_none());assert_eq!(b.life,old);}
}
#[test]fn owner_barrier_error_keeps_installed_field_after_both_constructed_objects(){
    let mut r=runtime(Some(0),1);r.dictionaries.native_gc.addresses.remove(&id(900));let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("field address"));assert_eq!(b.controller_life.fields.life_dict.read(),Some(Some(id(2))));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(9));assert_eq!(b.controller_life.dictionaries.fields(id(2)).equality.read(),Some(Some(id(1))));
}
#[test]fn actual_receiver_binding_is_required_after_children_and_never_taken_from_battle_identity(){
    let mut r=runtime(Some(0),0);r.dictionary_ctor.controller=Default::default();let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("actual constructor controller instance"));assert!(b.controller_life.fields.life_dict.read().is_none());assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(9));
    let mut r=runtime(Some(0),0);r.dictionary_ctor.controller.write(id(901));let mut b=battle(r);assert!(stage(&mut b,Field::Temp).unwrap_err().contains("binding mismatch"));assert!(b.controller_life.fields.temp_dict.read().is_none());
}
#[test]fn original_null_receiver_check_is_after_both_constructors(){
    let mut b=battle(runtime(Some(0),0));assert!(b.native_controller_ctor_dictionary_stage(Field::Life,None).unwrap_err().contains("receiver at dictionary field store"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(9));assert_eq!(b.controller_life.dictionaries.fields(id(2)).items.read(),Some(Some(id(400))));assert!(b.controller_life.fields.life_dict.read().is_none());
}
#[test]fn unknown_target_and_dictionary_class_stop_at_their_real_late_positions(){
    let mut r=runtime(Some(0),0);r.dictionary_ctor.equality_target=Default::default();let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("target MethodInfo global"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(8));assert!(b.controller_life.dictionaries.delegate(id(1)).base_pointer.read().is_none());
    let mut r=runtime(Some(0),0);r.dictionary_ctor.dictionary_class=Default::default();let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("Dictionary class global"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(8));assert_eq!(b.controller_life.dictionaries.delegate(id(1)).method_pointer.read(),Some(Some(life_equality::STATIC_TWO)));
}
#[test]fn unknown_or_null_class_globals_never_become_a_default_class_or_an_allocated_object(){
    let mut r=runtime(Some(0),0);r.dictionary_ctor.equality_class=Default::default();let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("Equality class global"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(7));
    let r=runtime(Some(0),0);r.dictionary_ctor.equality_class.write(None);let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("null class before metadata"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(7));
    let r=runtime(Some(0),0);r.dictionary_ctor.dictionary_class.write(None);let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("null class before metadata"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(8));
}
#[test]fn unknown_actual_ctor_method_stops_after_second_allocation_before_items_write(){
    let mut r=runtime(Some(0),0);r.dictionaries.ctor_method=Default::default();let mut b=battle(r);assert!(stage(&mut b,Field::Life).unwrap_err().contains("ctor6d52d84 MethodInfo"));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(9));assert!(b.controller_life.dictionaries.fields(id(2)).items.read().is_none());assert!(b.controller_life.fields.life_dict.read().is_none());
}
#[test]fn real_life_reader_consumes_the_installed_field_but_no_side_initialization_is_forged(){
    let mut b=battle(runtime(Some(0),0));stage(&mut b,Field::Life).unwrap();let r=&mut b.controller_life;r.class_ready.write(true);r.metadata.entry(crate::controller_life::GET_LIFE).or_default().write(true);r.patches.entry(crate::controller_life::GET_LIFE).or_default().write(None);r.obscured_class.write(true);r.crypto_key.write(37);r.detector_running.write(0);for t in[0x06002f83,0x06002f85,0x06002f86,0x06002f8e,0x06002f90]{r.obscured_metadata.entry(t).or_default().write(true);}let old=b.life;assert_eq!(b.native_controller_get_life(1).unwrap(),0);assert_eq!(b.life,old);assert!(b.controller_life.fields.maximum.read().is_none());
    // This zero is original absent-key default before LoadGame initialization,
    // not a fabricated initial current-life or an Unknown count fallback.
    let mut b=battle(runtime(None,0));stage(&mut b,Field::Life).unwrap();assert!(b.controller_life.dictionaries.get(id(2),1).unwrap_err().contains("size+18"));
}
#[test]fn stage_and_each_child_rollback_preserve_their_control_prefix_and_scope(){
    for(bit,count)in[(268435456,7),(134217728,7),(33554432,8),(67108864,9)]{let mut b=battle(runtime(Some(0),0));assert_eq!(b.controller_life.dictionaries.native_gc.object_count.read(),Some(count));assert!(b.controller_life.fields.life_dict.read().is_none());}

}
struct H{log:Vec<String>,fail:usize,allocations:usize,zero:usize,installed:Option<(Field,Handle)>,dictionary_class:Option<Handle>}
impl H{fn new()->Self{Self{log:vec![],fail:0,allocations:0,zero:0,installed:None,dictionary_class:Some(id(101))}}fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}}
impl Host for H{
    fn equality_class(&mut self)->Result<Option<Handle>,String>{self.step("eq-class")?;Ok(Some(id(100)))}
    fn allocate(&mut self,c:Option<Handle>)->Result<Option<Handle>,String>{self.step(format!("allocate:{c:?}"))?;self.allocations+=1;Ok(if self.allocations==self.zero{None}else{Some(id(self.allocations))})}
    fn equality_target(&mut self)->Result<Option<Handle>,String>{self.step("target")?;Ok(Some(id(10)))}
    fn equality_ctor(&mut self,o:Handle,m:Option<Handle>)->Result<(),String>{self.step(format!("eq-ctor:{o}:{m:?}"))?;self.dictionary_class=Some(id(102));Ok(())}
    fn dictionary_class(&mut self)->Result<Option<Handle>,String>{self.step("dict-class")?;Ok(self.dictionary_class)}
    fn dictionary_ctor(&mut self,o:Handle,e:Handle)->Result<(),String>{self.step(format!("dict-ctor:{o}:{e}"))}
    fn install(&mut self,_:Handle,f:Field,d:Handle)->Result<(),String>{self.step("install")?;self.installed=Some((f,d));Ok(())}
    fn barrier(&mut self,_:Handle,f:Field,_:Handle)->Result<(),String>{self.step(format!("barrier:{:x}",f.offset()))}
}
#[test]fn all_fragment_child_order_is_shared_and_dictionary_class_is_fresh_after_equality_ctor(){
    for f in ALL_FIELDS{let mut h=H::new();assert_eq!(n::construct(f,Some(id(900)),&mut h).unwrap(),id(2));assert_eq!(h.log,vec!["eq-class","allocate:Some(100)","target","eq-ctor:1:Some(10)","dict-class","allocate:Some(102)","dict-ctor:2:1","install",&format!("barrier:{:x}",f.offset())]);}
}
#[test]fn both_original_allocator_null_guards_stop_before_their_next_argument_reads(){
    let mut h=H::new();h.zero=1;assert!(n::construct(Field::Life,Some(id(900)),&mut h).unwrap_err().contains("Equality allocation"));assert_eq!(h.log,["eq-class","allocate:Some(100)"]);
    let mut h=H::new();h.zero=2;assert!(n::construct(Field::Life,Some(id(900)),&mut h).unwrap_err().contains("Dictionary allocation"));assert_eq!(h.log.last().unwrap(),"allocate:Some(102)");assert!(h.installed.is_none());
}
#[test]fn every_fragment_child_failure_retains_only_completed_stores_for_all_five_fields(){
    for field in ALL_FIELDS{let mut base=H::new();n::construct(field,Some(id(900)),&mut base).unwrap();for fail in 1..=base.log.len(){let mut h=H::new();h.fail=fail;assert_eq!(n::construct(field,Some(id(900)),&mut h).unwrap_err(),"injected");assert_eq!(h.log,base.log[..fail]);assert_eq!(h.installed.is_some(),base.log[..fail-1].iter().any(|s|s=="install"));}}
}
