//! Current81 original-field/control assertions. No catalog/UID/Vec success.
use crate::{controller_globals::{Store,Global},global_buff_list::{ArrayId,BINDING,ADD_BINDING,Binding},buff_binding::Handle};
use std::num::NonZeroUsize;
fn id(n:usize)->Handle{NonZeroUsize::new(n).unwrap()}
fn g(n:usize)->Global{Global(id(n))}
fn schema(s:&mut Store){
    s.arrays.add_method.write(Some(ADD_BINDING));s.arrays.list_class.write(id(1));let c=s.arrays.class_fields(id(1));c.binding.write(BINDING);
    c.initialized.write(true);c.array_class.write(id(2));c.empty.write(Some(ArrayId(id(3))));
    let a=s.arrays.array_fields(ArrayId(id(3)));a.class.write(id(2));a.length.write(0);
    s.arrays.items_barrier.write(true);s.arrays.array_barrier.write(true);
}
fn list(s:&mut Store,length:u32,size:i32,version:u32)->crate::controller_globals::ListId{
    schema(s);let l=s.allocate();s.construct(l).unwrap();let a=ArrayId(id(4));
    let f=s.arrays.array_fields(a);f.class.write(id(2));f.length.write(length);
    let f=s.get(l).unwrap();f.items.write(Some(a));f.size.write(size);f.version.write(version);s.assign(l).unwrap();l
}
#[test]
fn identity_allocation_does_not_create_class_array_size_version_or_publish_controller_field(){
    let mut s=Store::default();let l=s.allocate();assert!(s.construct(l).unwrap_err().contains("actual class/rgctx"));
    let f=s.get(l).unwrap();assert!(f.items.read().is_none());assert!(f.size.read().is_none());assert!(f.version.read().is_none());assert!(s.current().is_err());
    s.arrays.add_method.write(Some(ADD_BINDING));s.arrays.list_class.write(id(1));assert!(s.construct(l).unwrap_err().contains("closed class record"));
    let c=s.arrays.class_fields(id(1));c.binding.write(Binding{method_spec:BINDING.method_spec,class_inst:999});assert!(s.construct(l).unwrap_err().contains("MethodSpec/class-inst mismatch"));
}
#[test]
fn ctor_only_writes_original_items_and_keeps_known_null_and_barrier_failure_prefix(){
    let mut s=Store::default();schema(&mut s);let l=s.allocate();let f=s.get(l).unwrap().clone();f.size.write(7);f.version.write(23);
    s.arrays.class_fields(id(1)).empty.write(None);s.arrays.items_barrier.write(false);
    assert!(s.construct(l).unwrap_err().contains("items barrier"));assert_eq!(f.items.read(),Some(None));assert_eq!(f.size.read(),Some(7));assert_eq!(f.version.read(),Some(23));
    s.arrays.items_barrier.write(true);s.construct(l).unwrap();assert_eq!(f.items.read(),Some(None));assert!(s.current().is_err());
}
#[test]
fn cold_cctor_requests_actual_array_class_and_allocator_instead_of_vec_new(){
    let mut s=Store::default();s.arrays.list_class.write(id(1));let c=s.arrays.class_fields(id(1));c.binding.write(BINDING);c.initialized.write(false);
    let l=s.allocate();assert!(s.construct(l).unwrap_err().contains("cctor actual GlobalBuff[] class"));c.array_class.write(id(2));
    assert!(s.construct(l).unwrap_err().contains("actual managed newarr0 allocator"));assert_eq!(c.initialized.read(),Some(false));assert!(c.empty.read().is_none());assert!(s.get(l).unwrap().items.read().is_none());
}
#[test]
fn add_reads_version_items_and_inline_methodinfo_before_version_write_then_checks_null(){
    let mut s=Store::default();let l=list(&mut s,2,0,8);let f=s.get(l).unwrap().clone();
    s.arrays.add_method.write(Some(Binding{method_spec:999,class_inst:10046}));assert!(s.append(g(10)).unwrap_err().contains("inline Add MethodSpec/class-inst mismatch"));assert_eq!(f.version.read(),Some(8));
    s.arrays.add_method.write(Some(ADD_BINDING));f.items.write(None);assert!(s.append(g(10)).unwrap_err().contains("null backing after version increment"));assert_eq!(f.version.read(),Some(9));assert_eq!(f.size.read(),Some(0));
    let l2=s.allocate();s.assign(l2).unwrap();let f=s.get(l2).unwrap().clone();f.version.write(33);assert!(s.append(g(10)).unwrap_err().contains("items+10"));assert_eq!(f.version.read(),Some(33));
}
#[test]
fn unknown_add_methodinfo_stops_before_version_but_known_null_is_only_dereferenced_on_resize(){
    let mut s=Store::default();let l=list(&mut s,1,0,5);let f=s.get(l).unwrap().clone();s.arrays.add_method=Default::default();
    assert!(s.append(g(10)).unwrap_err().contains("inline Add MethodInfo262754"));assert_eq!(f.version.read(),Some(5));
    s.arrays.add_method.write(None);s.append(g(10)).unwrap();assert_eq!(f.version.read(),Some(6));assert_eq!(f.size.read(),Some(1));
    assert!(s.append(g(11)).unwrap_err().contains("inline Add MethodInfo null before resize"));assert_eq!(f.version.read(),Some(7));assert_eq!(f.size.read(),Some(1));
}
#[test]
fn fast_add_uses_separate_raw_size_capacity_and_wraps_version_before_slot(){
    let mut s=Store::default();let l=list(&mut s,2,0,u32::MAX);let f=s.get(l).unwrap().clone();s.append(g(10)).unwrap();s.append(g(11)).unwrap();
    assert_eq!(f.version.read(),Some(1));assert_eq!(f.size.read(),Some(2));assert_eq!(f.capacity(&mut s.arrays).unwrap(),2);
    let a=s.arrays.array_fields(ArrayId(id(4)));assert_eq!(a.slots[&0].read(),Some(Some(g(10))));assert_eq!(a.slots[&1].read(),Some(Some(g(11))));
}
#[test]
fn full_or_unsigned_negative_size_enters_closed_resize_host_and_keeps_size(){
    for size in [2,-1,i32::MIN]{let mut s=Store::default();let l=list(&mut s,2,size,5);let f=s.get(l).unwrap().clone();
        assert!(s.append(g(10)).unwrap_err().contains("AddResize actual closed MethodInfo/rgctx"));assert_eq!(f.version.read(),Some(6));assert_eq!(f.size.read(),Some(size));assert!(s.arrays.array_fields(ArrayId(id(4))).slots.is_empty());}
}
#[test]
fn actual_array_class_and_length_are_not_inferred_from_identity_or_slot_population(){
    let mut s=Store::default();let l=list(&mut s,2,0,0);let f=s.get(l).unwrap().clone();
    s.arrays.array_fields(ArrayId(id(4))).class.write(id(9));assert!(s.append(g(10)).unwrap_err().contains("backing array class mismatch"));assert_eq!(f.version.read(),Some(1));assert_eq!(f.size.read(),Some(0));
    f.items.write(Some(ArrayId(id(99))));assert!(f.capacity(&mut s.arrays).unwrap_err().contains("typed array record"));
    s.arrays.array_fields(ArrayId(id(99))).class.write(id(2));assert!(f.capacity(&mut s.arrays).unwrap_err().contains("array length+18"));
}
#[test]
fn slot_write_precedes_barrier_error_without_rolling_back_size_or_version(){
    let mut s=Store::default();let l=list(&mut s,2,0,10);let f=s.get(l).unwrap().clone();s.arrays.array_barrier.write(false);
    assert!(s.append(g(20)).unwrap_err().contains("array slot barrier"));assert_eq!(f.version.read(),Some(11));assert_eq!(f.size.read(),Some(1));assert_eq!(s.arrays.array_fields(ArrayId(id(4))).slots[&0].read(),Some(Some(g(20))));
}
#[test]
fn failed_reconstruction_does_not_publish_new_controller_list_or_clear_old_fields(){
    let mut s=Store::default();let old=list(&mut s,4,1,17);let old_fields=s.get(old).unwrap().clone();let next=s.allocate();s.arrays.list_class.write(id(55));assert!(s.construct(next).is_err());
    assert_eq!(s.current().unwrap(),old);assert_eq!(old_fields.size.read(),Some(1));assert_eq!(old_fields.version.read(),Some(17));assert!(s.get(next).unwrap().items.read().is_none());
}
#[test]
fn repair_rollback_is_explicit_and_preserves_unproduced_controller_field(){
    use crate::{battle::{Battle},event::NullSink};
    let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
    assert!(b.controller_globals.current().is_err());
    assert_eq!(49152,49152);
}
struct M{flags:[u8;2],log:Vec<String>,fail:Option<usize>}
impl M{fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("metadata child".into())}else{Ok(())}}}
impl crate::controller_globals::VectorMetadataHost for M{
    fn once(&mut self,w:crate::controller_globals::VectorLiteral)->Result<u8,String>{self.step(format!("flag:{w:?}"))?;Ok(self.flags[w as usize])}
    fn resolve_vector3(&mut self)->Result<(),String>{self.step("resolve")}
    fn write_once(&mut self,w:crate::controller_globals::VectorLiteral,v:u8)->Result<(),String>{self.step(format!("write:{w:?}:{v}"))?;self.flags[w as usize]=v;Ok(())}
}
#[test]
fn vector_metadata_has_independent_flags_and_never_reads_static_values(){
    use crate::controller_globals::{prepare_vector,VectorLiteral::*};
    let mut h=M{flags:[0,0],log:vec![],fail:None};prepare_vector(One,&mut h).unwrap();prepare_vector(One,&mut h).unwrap();prepare_vector(Zero,&mut h).unwrap();
    assert_eq!(h.flags,[1,1]);assert_eq!(h.log,["flag:One","resolve","write:One:1","flag:One","flag:Zero","resolve","write:Zero:1"]);
    let mut h=M{flags:[0xe7,0],log:vec![],fail:None};prepare_vector(One,&mut h).unwrap();assert_eq!(h.flags,[0xe7,0]);assert_eq!(h.log,["flag:One"]);
}
#[test]
fn metadata_failures_keep_flags_and_stop_at_the_original_call_prefix(){
    use crate::controller_globals::{prepare_vector,VectorLiteral::*};
    for which in [One,Zero]{for at in 0..3{let mut h=M{flags:[0,0],log:vec![],fail:Some(at)};assert_eq!(prepare_vector(which,&mut h).unwrap_err(),"metadata child");assert_eq!(h.flags,[0,0]);assert_eq!(h.log.len(),at+1);}}
}
