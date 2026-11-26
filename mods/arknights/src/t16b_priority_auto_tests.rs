//! Source FP branches and inline auto sequence, with independent child facts.
use crate::{buff_binding::{Handle,Known},native_fp::{self as f,Class,Host},buff_priority::{self as p,AutoHost},buff_modifier::Buffer};
use std::{collections::{BTreeMap,VecDeque},cell::Cell,rc::Rc};
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
const ONE:i64=1i64<<32;
struct H{
 log:Vec<String>,once:BTreeMap<u32,u8>,fail:usize,root:Handle,states:VecDeque<i32>,one:i64,max:i64,
 mutate:Option<Rc<Cell<i64>>>,keys:VecDeque<Option<Handle>>,empty:u32,lengths:BTreeMap<Handle,u32>,
 arrays:[Option<Handle>;4],values:BTreeMap<(Handle,u32),i64>,board:Option<Handle>,bb:i64,key:Option<Handle>,
 read_mutation:bool,
}
impl H{
 fn new()->Self{let mut values=BTreeMap::new();for a in [10,11,12]{for i in 0..38{values.insert((id(a),i),0);}}
  Self{log:vec![],once:[f::ROUND_INT,f::ROUND,f::AS_INT,f::ABS,f::TS_ABS].into_iter().map(|t|(t,1)).collect(),fail:0,root:id(1),states:VecDeque::new(),one:ONE,max:i64::MAX,mutate:None,keys:VecDeque::from([None]),empty:1,lengths:BTreeMap::from([(id(10),38),(id(11),38),(id(12),38),(id(20),1)]),arrays:[Some(id(10)),Some(id(12)),Some(id(11)),None],values,board:Some(id(30)),bb:-2*ONE,key:Some(id(40)),read_mutation:false}
 }
 fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}
 fn keyed()->Self{let mut h=Self::new();h.keys=VecDeque::from([Some(id(20)),Some(id(20)),Some(id(20))]);h.empty=0;h}
}
impl Host for H{
 fn once(&mut self,t:u32)->Result<u8,String>{self.step(format!("once:{t:x}"))?;Ok(self.once[&t])}
 fn metadata(&mut self,s:usize)->Result<(),String>{self.step(format!("meta:{s:x}"))}
 fn publish_once(&mut self,t:u32)->Result<(),String>{self.step(format!("publish:{t:x}"))?;self.once.insert(t,1);Ok(())}
 fn root(&mut self,c:Class)->Result<Option<Handle>,String>{self.step(format!("root:{c:?}"))?;Ok(Some(self.root))}
 fn initialized(&mut self,c:Handle)->Result<i32,String>{self.step(format!("E0:{c}"))?;Ok(self.states.pop_front().unwrap_or(1))}
 fn initialize(&mut self,c:Handle)->Result<(),String>{self.step(format!("init:{c}"))?;self.root=id(2);if let Some(v)=&self.mutate{v.set(77*ONE)}if self.read_mutation{self.values.insert((id(10),0),90*ONE);self.values.insert((id(11),0),90*ONE);}Ok(())}
 fn statics(&mut self,c:Handle)->Result<Option<Handle>,String>{self.step(format!("statics:{c}"))?;Ok(Some(id(3)))}
 fn value(&mut self,s:Handle,o:u32)->Result<i64,String>{self.step(format!("constant:{s}:{o:x}"))?;match o{0x10=>Ok(self.max),0x20=>Ok(self.one),_=>Err("unknown fixture offset".into())}}
}
impl AutoHost for H{
 fn keys(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("keys:{d}"))?;self.keys.pop_front().ok_or("missing next keys fact".into())}
 fn empty(&mut self,k:Option<Handle>)->Result<u32,String>{self.step(format!("empty:{k:?}"))?;Ok(self.empty)}
 fn array(&mut self,k:Buffer)->Result<Option<Handle>,String>{self.step(format!("array:{k:?}"))?;Ok(self.arrays[k as usize])}
 fn length(&mut self,a:Handle)->Result<u32,String>{self.step(format!("length:{a}"))?;Ok(self.lengths[&a])}
 fn read(&mut self,a:Handle,i:u32)->Result<i64,String>{self.step(format!("read:{a}:{i}"))?;self.values.get(&(a,i)).copied().ok_or("missing FP element fact".into())}
 fn key(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{self.step(format!("key:{a}:{i}"))?;Ok(self.key)}
 fn blackboard(&mut self)->Result<Option<Handle>,String>{self.step("blackboard")?;Ok(self.board)}
 fn integer(&mut self,v:i32)->Result<i64,String>{self.step(format!("integer:{v}"))?;Ok(i64::from(v)<<32)}
 fn single(&mut self,v:f32)->Result<i64,String>{self.step(format!("single:{:x}",v.to_bits()))?;assert_eq!(v.to_bits(),0x447a0000);Ok(1000*ONE)}
 fn add(&mut self,a:i64,b:i64)->Result<i64,String>{self.step(format!("add:{a}:{b}"))?;Ok(a.wrapping_add(b))}
 fn multiply(&mut self,a:i64,b:i64)->Result<i64,String>{self.step(format!("multiply:{a}:{b}"))?;Ok(((i128::from(a)*i128::from(b))>>32)as i64)}
 fn fp_default(&mut self,b:Handle,k:Option<Handle>,d:i64,w:u8)->Result<i64,String>{self.step(format!("bb:{b}:{k:?}:{d}:{w}"))?;Ok(self.bb)}
 fn abs(&mut self,v:i64)->Result<i64,String>{f::ts_abs(v,self)}
 fn round(&mut self,v:i64)->Result<i32,String>{f::round_to_int(v,self)}
}
#[test]fn round_is_raw_half_even_for_both_signs_and_wraps_the_actual_one(){
 for(raw,integer)in[(ONE/2,0),(ONE+ONE/2,2),(2*ONE+ONE/2,2),(-ONE/2,0),(-ONE-ONE/2,-2),(-2*ONE-ONE/2,-2),(i64::MAX,i32::MIN as i64)]{
  let mut h=H::new();assert_eq!(f::round_to_int(raw,&mut h).unwrap(),integer as i32);
 }
 let mut h=H::new();h.one=17;assert_eq!(f::round(ONE+ONE/2,&mut h).unwrap(),ONE+17);
 let mut h=H::new();f::round(ONE/2,&mut h).unwrap();assert!(!h.log.iter().any(|s|s.starts_with("statics:")||s.starts_with("constant:")));
}
#[test]fn as_int_load_is_between_root_and_e0_and_survives_initializer_mutation(){
 let raw=Rc::new(Cell::new(-3*ONE+1));let mut h=H::new();h.states.push_back(0);h.mutate=Some(raw.clone());let copy=raw.clone();assert_eq!(f::as_int(&mut ||Ok(copy.get()),&mut h).unwrap(),-3);assert_eq!(raw.get(),77*ONE);assert_eq!(h.log,["once:6000324","root:FP","E0:1","init:1"]);
}
#[test]fn round_up_rereads_class_after_initializer_before_static_read(){
 let mut h=H::new();h.states=VecDeque::from([1,0]);assert_eq!(f::round(ONE+ONE/2,&mut h).unwrap(),2*ONE);assert_eq!(&h.log[h.log.len()-6..],["root:FP","E0:1","init:1","root:FP","statics:2","constant:3:20"]);
}
#[test]fn abs_metadata_precedes_normal_cneg_but_min_requires_actual_max_static(){
 for v in [-7,0,9]{let mut h=H::new();h.once.insert(f::ABS,2);assert_eq!(f::abs(v,&mut h).unwrap(),v.abs());assert_eq!(h.log,["once:60002f5","meta:c65a7e8","publish:60002f5"]);}
 let mut h=H::new();h.max=37;assert_eq!(f::abs(i64::MIN,&mut h).unwrap(),37);assert!(h.log.contains(&"constant:3:10".into()));
}
#[test]fn independent_fp_entry_metadata_failures_do_not_publish_or_skip_children(){
 for token in [f::ROUND_INT,f::ROUND,f::AS_INT,f::ABS,f::TS_ABS]{let mut h=H::new();h.once.insert(token,254);h.fail=2;assert!(f::enter(token,&mut h).is_err());assert_eq!(h.once[&token],254);assert_eq!(h.log,[format!("once:{token:x}"),"meta:c65a7e8".into()]);}
 let mut h=H::new();h.once.insert(f::ROUND,0);h.once.insert(f::AS_INT,0);f::round_to_int(0,&mut h).unwrap();assert!(h.log.contains(&"publish:60002f9".into()));assert!(h.log.contains(&"publish:6000324".into()));
}
#[test]fn every_round_to_int_child_failure_preserves_the_completed_metadata_prefix(){
 let mut full=H::new();full.once.values_mut().for_each(|v|*v=0);f::round_to_int(ONE+ONE/2,&mut full).unwrap();for fail in 1..=full.log.len(){let mut h=H::new();h.once.values_mut().for_each(|v|*v=0);h.fail=fail;assert_eq!(f::round_to_int(ONE+ONE/2,&mut h).unwrap_err(),"injected");assert_eq!(h.log,full.log[..fail]);for t in [f::ROUND_INT,f::ROUND,f::AS_INT]{assert_eq!(h.once[&t],u8::from(full.log[..fail-1].contains(&format!("publish:{t:x}"))));}}
}
#[test]fn no_key_branch_sums_exact38_buffers_without_abs_or_final_scale(){
 let mut h=H::new();h.values.insert((id(10),0),ONE);h.values.insert((id(11),37),-2*ONE);h.values.insert((id(12),18),ONE/2);assert_eq!(p::automatic(id(5),&mut h).unwrap(),-500);assert_eq!(h.log.iter().filter(|s|s.starts_with("read:")).count(),114);assert!(!h.log.iter().any(|s|s.contains("FinalScale")||s=="once:60002f5"||s=="blackboard"));assert!(h.log.contains(&"single:447a0000".into()));
}
#[test]fn no_key_class_reentry_does_not_reread_captured_fp_values(){
 let mut h=H::new();h.values.insert((id(10),0),ONE);h.values.insert((id(11),0),2*ONE);h.states=VecDeque::from([1,0]);h.read_mutation=true;assert_eq!(p::automatic(id(5),&mut h).unwrap(),3000);let pos=h.log.iter().position(|s|s=="init:1").unwrap();assert_eq!(&h.log[pos-4..pos],["root:FP","read:10:0","read:11:0","E0:1"]);
}
#[test]fn key_branch_passes_warning1_and_independent_abs_methods_then_reloads_keys(){
 let mut h=H::keyed();assert_eq!(p::automatic(id(5),&mut h).unwrap(),2000);assert!(h.log.contains(&"bb:30:Some(40):0:1".into()));assert!(h.log.contains(&"once:600034b".into()));assert!(h.log.contains(&"once:60002f5".into()));assert_eq!(h.log.iter().filter(|s|*s=="keys:5").count(),3);assert!(!h.log.iter().any(|s|s.starts_with("array:")));
}
#[test]fn key_loop_checks_signed_length_and_null_fresh_tail_even_after_last_item(){
 let mut h=H::keyed();h.lengths.insert(id(20),u32::MAX);assert_eq!(p::automatic(id(5),&mut h).unwrap(),0);assert!(!h.log.iter().any(|s|s.starts_with("bb:")));
 let mut h=H::keyed();h.keys[2]=None;assert!(p::automatic(id(5),&mut h).unwrap_err().contains("fresh keys after accumulation"));assert!(h.log.contains(&"bb:30:Some(40):0:1".into()));assert!(!h.log.iter().any(|s|s.starts_with("single:")));
}
#[test]fn captured_blackboard_null_is_checked_after_key_fp_class_and_zero(){
 let mut h=H::keyed();h.board=None;assert!(p::automatic(id(5),&mut h).unwrap_err().contains("captured blackboard after FP zero"));assert_eq!(&h.log[h.log.len()-5..],["root:FP","key:20:0","blackboard","E0:1","integer:0"]);
}
#[test]fn every_auto_child_failure_stops_at_the_original_prefix(){
 for keyed in [false,true]{let mut full=if keyed{H::keyed()}else{H::new()};p::automatic(id(5),&mut full).unwrap();for fail in 1..=full.log.len(){let mut h=if keyed{H::keyed()}else{H::new()};h.fail=fail;assert_eq!(p::automatic(id(5),&mut h).unwrap_err(),"injected");assert_eq!(h.log,full.log[..fail]);}}
}
struct Collection{log:Vec<&'static str>,table:Option<Handle>,count:i32,fail_init:bool}
impl crate::native_collection_empty::Host for Collection{
 fn rgctx(&mut self,_:Handle)->Result<Option<Handle>,String>{self.log.push("rgctx");Ok(self.table)}
 fn initialize_rgctx(&mut self,_:Handle)->Result<(),String>{self.log.push("lazy");if self.fail_init{Err("lazy unavailable".into())}else{Ok(())}}
 fn count(&mut self,_:Handle,_:Handle)->Result<i32,String>{self.log.push("dispatchCount");Ok(self.count)}
}
#[test]fn collection_method_rgctx_precedes_null_and_only_exact_zero_count_is_empty(){
 let mut h=Collection{log:vec![],table:None,count:0,fail_init:true};assert!(crate::native_collection_empty::is_empty(None,Some(id(1)),&mut h).is_err());assert_eq!(h.log,["rgctx","lazy"]);h.fail_init=false;h.log.clear();assert_eq!(crate::native_collection_empty::is_empty(None,Some(id(1)),&mut h).unwrap(),1);assert_eq!(h.log,["rgctx","lazy"]);
 for c in [-1,0,1]{h.table=Some(id(2));h.count=c;h.log.clear();assert_eq!(crate::native_collection_empty::is_empty(Some(id(3)),Some(id(1)),&mut h).unwrap(),u32::from(c==0));assert_eq!(h.log,["rgctx","dispatchCount"]);}
 h.log.clear();assert!(crate::native_collection_empty::is_empty(None,None,&mut h).is_err());assert!(h.log.is_empty());
}
use crate::{battle::{Battle},event::NullSink};
fn battle()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn profile(b:&mut Battle<NullSink>){
 b.buff_modifier.buff_class.write(Some(id(400)));b.buff_modifier.data_class.write(Some(id(401)));b.buff_modifier.fp_class.write(Some(id(500)));b.buff_modifier.fp.math.write(Some(id(501)));b.buff_modifier.fp.ts.write(Some(id(502)));
 for(c,s)in[(id(400),id(600)),(id(401),id(601)),(id(500),id(602)),(id(501),id(603)),(id(502),id(604))]{b.controller_life.dictionaries.class(c).initialized.write(1);b.controller_life.dictionaries.class(c).static_fields.write(Some(s));}
 for t in [p::DATA,p::AUTO]{b.buff_modifier.once.entry(t).or_default().write(1);}b.buff_modifier.patches.entry((id(600),0x6a8)).or_default().write(None);b.buff_modifier.patches.entry((id(601),0)).or_default().write(None);
 for t in [f::ROUND_INT,f::ROUND,f::AS_INT,f::ABS,f::TS_ABS]{b.buff_modifier.fp.once.entry(t).or_default().write(1);}b.buff_modifier.fp.values.entry((id(602),0x20)).or_default().write(ONE);b.buff_modifier.fp.values.entry((id(602),0x10)).or_default().write(i64::MAX);
 b.buff_modifier.priority_keys_method.write(Some(id(700)));b.controller_life.dictionaries.method(id(700)).rgctx.write(Some(id(701)));let d=b.buff_reset_inputs.data_fields(id(5));d.buff_priority.write(-1);d.priority_keys.write(None);
 let fields=b.buff_bindings.reset_fields(77);for(k,a)in[(Buffer::Scalers,id(10)),(Buffer::Add,id(11)),(Buffer::FinalAdd,id(12))]{fields.modifier.arrays[k as usize].write(Some(a));let arr=b.buff_reset_tail.fields(a);arr.length.write(38);for i in 0..38{arr.values.entry(i).or_default().write(0);}}
}
#[test]fn actual_null_keys_auto_path_uses_shared_fields_and_returns_negative_sum(){
 let mut b=battle();profile(&mut b);b.buff_reset_tail.fields(id(10)).values[&0].write(ONE/2);b.buff_reset_tail.fields(id(11)).values[&0].write(-ONE);assert_eq!(b.native_buff_priority_data(77,Some(id(5))).unwrap(),-500);assert!(b.buff_timing.fp_ready.read().is_none());assert!(b.buff_blackboards.query.floating.control.read().is_none());assert!(b.buff_bindings.buff(77).unwrap().tail.priority.read().is_none());
}
#[test]fn actual_child_once_class_constant_and_collection_are_not_inherited_or_defaulted(){
 let mut b=battle();profile(&mut b);b.buff_modifier.fp.once[&f::ROUND].write(0);assert!(b.native_buff_priority_data(77,Some(id(5))).unwrap_err().contains("Common FP metadata"));b.buff_modifier.fp.once[&f::ROUND].write(1);b.controller_life.dictionaries.method(id(700)).rgctx.write(None);assert!(b.native_buff_priority_data(77,Some(id(5))).unwrap_err().contains("lazy method rgctx"));b.controller_life.dictionaries.method(id(700)).rgctx.write(Some(id(701)));b.buff_reset_inputs.data_fields(id(5)).priority_keys.write(Some(id(20)));assert!(b.native_buff_priority_data(77,Some(id(5))).unwrap_err().contains("actual ICollection<String>.Count"));
}
#[test]fn actual_fp_round_and_as_int_read_distinct_cells_and_rollback_preserves_them(){
 let mut b=battle();profile(&mut b);assert_eq!(b.native_fp_round(ONE+ONE/2).unwrap(),2*ONE);let field=Known::default();field.write(-2*ONE+1);assert_eq!(b.native_fp_as_int(field.clone()).unwrap(),-2);b.buff_modifier.fp.values[&(id(602),0x20)].write(7);assert_eq!(b.native_fp_round(ONE+ONE/2).unwrap(),ONE+7);assert_eq!(field.read(),Some(-2*ONE+1));
}
