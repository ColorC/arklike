use crate::{buff_binding::Handle,buff_reset_blackboard::{self as n,Arena,AssignHost,ClearHost,CopyHost,FinishedHost,Host,Keys,List,Word},collection_ctor::{self,Element,Kind},buff_reset_header::{Args,Config}};
use std::{collections::VecDeque,num::NonZeroUsize};
fn id(n:usize)->Handle{NonZeroUsize::new(n).unwrap()}
fn args()->Args{Args{config:Config{template:Some(id(2)),data:Some(id(1))},container:Some(id(3)),source:None,ability:None,projectile:None,extra_blackboard:None,extra_blackboard2:None}}
#[derive(Clone)]struct L{list:List,size:i32,version:i32,items:Option<Handle>}
struct H {
    log:Vec<String>,fail:Option<usize>,board:Option<Handle>,board_changes:VecDeque<Option<Handle>>,
    lists:Vec<L>,equals:VecDeque<bool>,copies:VecDeque<Option<Handle>>,copy_changes:VecDeque<Option<Handle>>,
    data_reads:VecDeque<Option<Handle>>,duration:Option<Handle>,remaining:Option<Handle>,strip:u8,
    key_reads:VecDeque<Option<Handle>>,duration_reads:VecDeque<Option<Handle>>,own:Option<Handle>,
    contains:bool,tries:VecDeque<(bool,i64)>,format:Option<Handle>,status:Vec<Word>,derived:Option<collection_ctor::Id>,
}
impl H {
    fn new()->Self{Self{log:vec![],fail:None,board:Some(id(10)),board_changes:VecDeque::new(),lists:(10..=12).map(|x|L{list:List::Blackboard(id(x)),size:2,version:i32::MAX,items:Some(id(x+100))}).collect(),equals:VecDeque::from([false,false]),copies:VecDeque::from([Some(id(50)),Some(id(51))]),copy_changes:VecDeque::new(),data_reads:VecDeque::new(),duration:Some(id(20)),remaining:Some(id(21)),strip:0,key_reads:VecDeque::new(),duration_reads:VecDeque::new(),own:Some(id(30)),contains:false,tries:VecDeque::from([(true,7),(false,9)]),format:Some(id(41)),status:vec![],derived:None}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("injected child".into())}else{Ok(())}}
    fn shift(&mut self){if let Some(b)=self.board_changes.pop_front(){self.board=b;}}
    fn list(&mut self,l:List)->&mut L{self.lists.iter_mut().find(|f|f.list==l).unwrap()}
}
impl ClearHost for H {
    type Array=Handle;
    fn size_version(&mut self,l:List)->Result<(i32,i32),String>{self.step(format!("pair:{l:?}"))?;let f=self.list(l);Ok((f.size,f.version))}
    fn write_size_version(&mut self,l:List,s:i32,v:i32)->Result<(),String>{self.step(format!("write_pair:{l:?}:{s}:{v}"))?;let f=self.list(l);f.size=s;f.version=v;Ok(())}
    fn items(&mut self,l:List)->Result<Option<Handle>,String>{self.step(format!("items:{l:?}"))?;Ok(self.list(l).items)}
    fn array_clear(&mut self,a:Option<Handle>,i:i32,c:i32)->Result<(),String>{self.step(format!("array_clear:{a:?}:{i}:{c}"))}
}
impl Host for H {
    type Fp=i64;
    fn blackboard(&mut self)->Result<Option<Handle>,String>{self.step("board")?;Ok(self.board)}
    fn equals(&mut self,l:Handle,r:Option<Handle>)->Result<bool,String>{self.step(format!("equals:{l}:{r:?}"))?;Ok(self.equals.pop_front().unwrap_or(false))}
    fn allocate_copy(&mut self)->Result<Option<Handle>,String>{self.step("allocate_copy")?;Ok(self.copies.pop_front().unwrap())}
    fn construct_copy(&mut self,t:Handle,s:Handle)->Result<(),String>{self.step(format!("copy:{t}:{s}"))?;if let Some(b)=self.copy_changes.pop_front(){self.board=b;}Ok(())}
    fn clear_status(&mut self,w:Word)->Result<(),String>{self.step(format!("status:{w:?}"))?;self.status.push(w);Ok(())}
    fn derived(&mut self)->Result<Option<collection_ctor::Id>,String>{self.step("derived")?;Ok(self.derived)}
    fn config_data(&mut self)->Result<Option<Handle>,String>{self.step("data")?;Ok(self.data_reads.pop_front().unwrap_or(Some(id(1))))}
    fn data_duration(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("duration:{d}"))?;Ok(self.duration_reads.pop_front().unwrap_or(self.duration))}
    fn data_remaining(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("remaining:{d}"))?;Ok(self.remaining)}
    fn data_strip(&mut self,d:Handle)->Result<u8,String>{self.step(format!("strip:{d}"))?;Ok(self.strip)}
    fn default_duration(&mut self)->Result<Option<Handle>,String>{self.step("default_duration")?;Ok(Some(id(22)))}
    fn default_remaining(&mut self)->Result<Option<Handle>,String>{self.step("default_remaining")?;Ok(Some(id(23)))}
    fn string_empty(&mut self,s:Option<Handle>)->Result<bool,String>{self.step(format!("empty:{s:?}"))?;Ok(s.is_none()||s==Some(id(90)))}
    fn buff_key(&mut self)->Result<Option<Handle>,String>{self.step("buff_key")?;Ok(self.key_reads.pop_front().unwrap_or(Some(id(40))))}
    fn prefix_format(&mut self)->Result<Option<Handle>,String>{self.step("prefix_literal")?;Ok(Some(id(42)))}
    fn format_prefix(&mut self,f:Option<Handle>,k:Option<Handle>)->Result<Option<Handle>,String>{self.step(format!("format:{f:?}:{k:?}"))?;Ok(self.format)}
    fn assign(&mut self,d:Handle,s:Option<Handle>)->Result<(),String>{self.step(format!("assign:{d}:{s:?}"))?;self.shift();Ok(())}
    fn assign_prefix(&mut self,d:Handle,s:Handle,p:Option<Handle>)->Result<(),String>{self.step(format!("prefix:{d}:{s}:{p:?}"))?;self.shift();Ok(())}
    fn assign_string_prefix(&mut self,d:Handle,s:Handle,p:Option<Handle>)->Result<(),String>{self.step(format!("string_prefix:{d}:{s}:{p:?}"))?;self.shift();Ok(())}
    fn own_blackboard(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("own:{d}"))?;Ok(self.own)}
    fn contains(&mut self,b:Handle,k:Option<Handle>)->Result<bool,String>{self.step(format!("contains:{b}:{k:?}"))?;Ok(self.contains)}
    fn fp_integer(&mut self,v:i32)->Result<i64,String>{self.step(format!("fp_integer:{v}"))?;Ok(v as i64)}
    fn try_fp(&mut self,b:Handle,k:Option<Handle>,v:&mut i64)->Result<bool,String>{self.step(format!("try:{b}:{k:?}:{v}"))?;let (ok,x)=self.tries.pop_front().unwrap_or((false,44));*v=x;Ok(ok)}
    fn assign_fp(&mut self,b:Handle,k:Option<Handle>,v:i64)->Result<(),String>{self.step(format!("assign_fp:{b}:{k:?}:{v}"))}
}
#[test]
fn clear_reads_pair_before_write_wraps_version_and_skips_array_when_size_nonpositive(){
    for size in [-2,0,3]{let mut h=H::new();h.lists[0].size=size;n::clear(List::Blackboard(id(10)),&mut h).unwrap();assert_eq!(h.lists[0].size,0);assert_eq!(h.lists[0].version,i32::MIN);assert_eq!(h.log[0],"pair:Blackboard(10)");assert_eq!(h.log[1],"write_pair:Blackboard(10):0:-2147483648");assert_eq!(h.log.len(),if size>0{4}else{2});}
    let mut h=H::new();h.fail=Some(3);assert!(n::clear(List::Blackboard(id(10)),&mut h).is_err());assert_eq!(h.lists[0].size,0);assert_eq!(h.lists[0].version,i32::MIN);
}
#[test]
fn aliases_clone_independently_before_any_lifecycle_reset_and_reread_target(){
    let mut h=H::new();h.equals=VecDeque::from([true,true]);h.copy_changes=VecDeque::from([Some(id(11)),Some(id(12))]);n::run(Some(id(10)),Some(id(10)),&mut h).unwrap();
    assert_eq!(&h.log[..10],["board","equals:10:Some(10)","allocate_copy","copy:50:10","board","equals:10:Some(11)","allocate_copy","copy:51:10","status:EnableSide","status:StartSide"]);
    let a:Vec<_>=h.log.iter().filter(|s|s.starts_with("assign:")).cloned().collect();assert_eq!(a,["assign:12:Some(50)","assign:12:Some(51)","assign:12:Some(30)"]);
}
#[test]
fn clone_null_or_failure_leaves_lifecycle_and_target_list_unmodified(){
    let mut h=H::new();h.equals=VecDeque::from([true]);h.copies=VecDeque::from([None]);assert!(n::run(Some(id(10)),None,&mut h).unwrap_err().contains("null Blackboard copy allocation"));assert!(h.status.is_empty());assert_eq!(h.lists[0].size,2);
    let mut h=H::new();h.equals=VecDeque::from([true]);h.fail=Some(3);assert_eq!(n::run(Some(id(10)),None,&mut h).unwrap_err(),"injected child");assert!(h.status.is_empty());assert_eq!(h.log.last().unwrap(),"copy:50:10");
}
#[test]
fn raw_null_target_is_passed_to_equals_then_fails_only_at_required_destination(){
    let mut h=H::new();h.board=None;assert!(n::run(Some(id(10)),None,&mut h).unwrap_err().contains("null blackboard+b8"));assert_eq!(&h.log[..2],["board","equals:10:None"]);assert_eq!(h.status,[Word::EnableSide,Word::StartSide]);
}
#[test]
fn key_selector_preserves_arm_load_order_and_fresh_values_and_defaults(){
    let mut h=H::new();h.duration_reads=VecDeque::from([Some(id(20)),Some(id(24))]);let keys=n::run(None,None,&mut h).unwrap();assert_eq!(keys,Keys{duration:Some(id(24)),remaining:Some(id(21))});
    let p=h.log.iter().position(|s|s=="duration:1").unwrap();assert_eq!(&h.log[p..p+7],["duration:1","empty:Some(20)","data","remaining:1","duration:1","empty:Some(21)","data"]);
    let mut h=H::new();h.duration=None;h.remaining=Some(id(90));assert_eq!(n::run(None,None,&mut h).unwrap(),Keys{duration:Some(id(22)),remaining:Some(id(23))});assert!(h.log.iter().any(|s|s=="default_duration"));assert!(h.log.iter().any(|s|s=="default_remaining"));
}
#[test]
fn simple_assigns_use_fresh_destinations_and_own_null_still_calls_assign_last(){
    let mut h=H::new();h.board_changes=VecDeque::from([Some(id(11)),Some(id(12))]);h.own=None;n::run(Some(id(60)),Some(id(61)),&mut h).unwrap();let a:Vec<_>=h.log.iter().filter(|s|s.starts_with("assign:")).cloned().collect();assert_eq!(a,["assign:10:Some(60)","assign:11:Some(61)","assign:12:None"]);assert!(!h.log.iter().any(|s|s.starts_with("contains:")||s.starts_with("try:")));
}
#[test]
fn prefix_uses_second_key_read_and_each_assign_rereads_board_and_preserves_null_prefix(){
    let mut h=H::new();h.strip=2;h.key_reads=VecDeque::from([Some(id(40)),Some(id(43))]);h.board_changes=VecDeque::from([Some(id(11)),Some(id(12))]);h.contains=true;h.format=None;n::run(Some(id(60)),None,&mut h).unwrap();
    assert!(h.log.iter().any(|s|s=="format:Some(42):Some(43)"));assert!(h.log.iter().any(|s|s=="prefix:10:60:None"));assert!(h.log.iter().any(|s|s=="string_prefix:11:60:None"));assert!(h.log.iter().any(|s|s=="assign:12:Some(30)"));assert!(h.log.iter().any(|s|s=="contains:12:Some(20)"));assert!(!h.log.iter().any(|s|s.starts_with("fp_integer:")));
}
#[test]
fn empty_buff_key_uses_simple_path_without_format_or_duration_fallback_probe(){
    let mut h=H::new();h.strip=1;h.key_reads=VecDeque::from([None]);n::run(Some(id(60)),None,&mut h).unwrap();assert!(h.log.iter().any(|s|s=="assign:10:Some(60)"));assert!(!h.log.iter().any(|s|s=="prefix_literal"||s.starts_with("contains:")||s.starts_with("format:")));
}
#[test]
fn duration_fallback_calls_both_and_keeps_shared_out_even_when_second_false(){
    let mut h=H::new();h.strip=1;n::run(Some(id(60)),Some(id(61)),&mut h).unwrap();let a:Vec<_>=h.log.iter().filter(|s|s.starts_with("try:")||s.starts_with("assign_fp:")).cloned().collect();assert_eq!(a,["try:60:Some(20):-1","try:61:Some(20):7","assign_fp:10:Some(20):9"]);
    let mut h=H::new();h.strip=1;h.tries=VecDeque::from([(false,3),(true,4)]);n::run(Some(id(60)),Some(id(61)),&mut h).unwrap();assert!(h.log.iter().any(|s|s=="try:61:Some(20):3"));assert!(h.log.iter().any(|s|s=="assign_fp:10:Some(20):4"));
    let mut h=H::new();h.strip=1;h.tries=VecDeque::from([(false,3),(false,4)]);n::run(Some(id(60)),Some(id(61)),&mut h).unwrap();assert!(!h.log.iter().any(|s|s.starts_with("assign_fp:")));
}
#[test]
fn duration_fallback_one_or_no_extra_and_reentry_null_destination_preserve_prefix(){
    for (first,second,expect) in [(Some(id(60)),None,1),(None,Some(id(61)),1),(None,None,0)]{let mut h=H::new();h.strip=1;n::run(first,second,&mut h).unwrap();assert_eq!(h.log.iter().filter(|s|s.starts_with("try:")).count(),expect);assert!(h.log.iter().any(|s|s=="fp_integer:-1"));}
    let mut h=H::new();h.board_changes=VecDeque::from([None]);assert!(n::run(Some(id(60)),Some(id(61)),&mut h).unwrap_err().contains("null blackboard"));assert!(h.log.iter().any(|s|s=="assign:10:Some(60)"));assert!(!h.log.iter().any(|s|s.contains("Some(61)")&&s.starts_with("assign:")));
}
#[test]
fn every_composition_child_failure_keeps_exact_prefix_and_never_cleans_or_retries(){
    fn setup(kind:u8)->H{let mut h=H::new();if kind>0{h.strip=1;}if kind==2{h.equals=VecDeque::from([true,true]);}h}
    for kind in 0..3{let mut good=setup(kind);n::run(Some(id(60)),Some(id(61)),&mut good).unwrap();for i in 0..good.log.len(){let mut h=setup(kind);h.fail=Some(i);assert_eq!(n::run(Some(id(60)),Some(id(61)),&mut h).unwrap_err(),"injected child","kind{kind} step{i}");assert_eq!(h.log,good.log[..=i],"kind{kind} prefix{i}");}}
}
struct C{log:Vec<&'static str>,fail:Option<usize>,bridge:Option<Handle>}
impl C{fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(self.log.len()-1){Err("ctor child".into())}else{Ok(())}}}
impl CopyHost for C{fn initialize_base_class(&mut self)->Result<(),String>{self.step("class")}
fn base_constructor(&mut self,_:Handle)->Result<(),String>{self.step("base")}
fn copy_add_range(&mut self,_:Handle,_:Option<Handle>)->Result<(),String>{self.step("add_range")}
fn late_copy_bridge(&mut self)->Result<Option<Handle>,String>{self.step("late_bridge")?;Ok(self.bridge)}
fn invoke_copy_bridge(&mut self,b:Handle,_:Handle,_:Option<Handle>)->Result<(),String>{assert_eq!(b,id(9));self.step("invoke_bridge")}}
#[test]
fn copy_ctor_orders_base_add_range_before_late_hook_and_preserves_all_failures(){
    for source in [None,Some(id(2))]{for bridge in [None,Some(id(9))]{let mut good=C{log:vec![],fail:None,bridge};n::copy_construct(id(1),source,&mut good).unwrap();let mut expected=vec!["class","base","add_range","late_bridge"];if bridge.is_some(){expected.push("invoke_bridge");}assert_eq!(good.log,expected);for i in 0..good.log.len(){let mut h=C{log:vec![],fail:Some(i),bridge};assert_eq!(n::copy_construct(id(1),source,&mut h).unwrap_err(),"ctor child");assert_eq!(h.log,good.log[..=i]);}}}
}
struct A{log:Vec<String>,size:i32,counts:VecDeque<i32>,fail:Option<usize>}
impl A{fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("assign child".into())}else{Ok(())}}}
impl AssignHost for A{type Pair=(u64,u32,u64);
fn assign_entry(&mut self)->Result<(),String>{self.step("entry")}
fn destination_size(&mut self,_:Handle)->Result<i32,String>{self.step("size")?;Ok(self.size)}
fn assign_add_range(&mut self,_:Handle,s:Handle)->Result<(),String>{self.step(format!("add_range:{s}"))}
fn source_count(&mut self,_:Handle)->Result<i32,String>{self.step("count")?;Ok(self.counts.pop_front().unwrap_or(0))}
fn source_get(&mut self,_:Handle,i:i32)->Result<Self::Pair,String>{self.step(format!("get:{i}"))?;Ok((9,0x80000000+i as u32,11))}
fn assign_internal(&mut self,_:Handle,p:Self::Pair)->Result<(),String>{self.step(format!("internal:{p:?}"))}}
#[test]
fn assign_null_skips_destination_empty_uses_add_range_and_nonempty_rereads_count(){
    let mut h=A{log:vec![],size:5,counts:VecDeque::new(),fail:None};n::assign(id(1),None,&mut h).unwrap();assert_eq!(h.log,["entry"]);
    let mut h=A{log:vec![],size:0,counts:VecDeque::new(),fail:None};n::assign(id(1),Some(id(2)),&mut h).unwrap();assert_eq!(h.log,["entry","size","add_range:2"]);
    let mut h=A{log:vec![],size:5,counts:VecDeque::from([1,3,2]),fail:None};n::assign(id(1),Some(id(2)),&mut h).unwrap();assert_eq!(h.log,["entry","size","count","get:0","internal:(9, 2147483648, 11)","count","get:1","internal:(9, 2147483649, 11)","count"]);
}
#[test]
fn assign_every_fallible_prefix_has_no_additional_count_get_or_cleanup(){
    for size in [0,1]{let mut good=A{log:vec![],size,counts:VecDeque::from([2,2,2]),fail:None};n::assign(id(1),Some(id(2)),&mut good).unwrap();for i in 0..good.log.len(){let mut h=A{log:vec![],size,counts:VecDeque::from([2,2,2]),fail:Some(i)};assert_eq!(n::assign(id(1),Some(id(2)),&mut h).unwrap_err(),"assign child");assert_eq!(h.log,good.log[..=i]);}}
}
struct F{log:Vec<&'static str>,finished:u8,started:u8,fail:Option<usize>,zero:bool}
impl F{fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(self.log.len()-1){Err("finished child".into())}else{Ok(())}}}
impl FinishedHost for F{type Fp=i64;
fn finished_entry(&mut self)->Result<(),String>{self.step("entry")}
fn finished_byte(&mut self)->Result<u8,String>{self.step("finished")?;Ok(self.finished)}
fn started_byte(&mut self)->Result<u8,String>{self.step("started")?;Ok(self.started)}
fn life_time(&mut self)->Result<i64,String>{self.step("life")?;Ok(77)}
fn is_zero(&mut self,v:i64)->Result<bool,String>{assert_eq!(v,77);self.step("is_zero")?;Ok(self.zero)}}
#[test]
fn finished_getter_is_not_raw_flag_and_only_started_branch_reads_life_and_math(){
    for (finished,started,zero,expected,log) in [(2,0,false,true,vec!["entry","finished"]),(0,0,true,false,vec!["entry","finished","started"]),(0,2,true,true,vec!["entry","finished","started","life","is_zero"]),(0,2,false,false,vec!["entry","finished","started","life","is_zero"]) ]{
        let mut h=F{log:vec![],finished,started,fail:None,zero};assert_eq!(n::finished(&mut h).unwrap(),expected);assert_eq!(h.log,log);for i in 0..log.len(){let mut h=F{log:vec![],finished,started,fail:Some(i),zero};assert_eq!(n::finished(&mut h).unwrap_err(),"finished child");assert_eq!(h.log,log[..=i]);}
    }
}

use crate::{battle::{Battle},event::NullSink};
fn actual()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn prepare(b:&mut Battle<NullSink>){let d=b.buff_reset_inputs.data_fields(id(1));d.duration_key.write(Some(id(20)));d.remaining_key.write(Some(id(21)));d.strip.write(0);d.own_blackboard.write(None);b.buff_reset_inputs.string_length(id(20)).write(1);b.buff_reset_inputs.string_length(id(21)).write(1);let f=b.buff_bindings.reset_fields(77);f.reset.blackboard.write(Some(id(10)));f.reset.derived.write(None);for s in &f.reset.status{s.write(9);}f.reset.valid.write(7);f.reset.life_time.write(333);let l=b.buff_blackboards.fields(id(10));l.size.write(0);l.version.write(i32::MAX);}
#[test]
fn actual_empty_fields_and_null_own_source_complete_only_composition_not_reset(){
    let mut b=actual();prepare(&mut b);let f=b.buff_bindings.buff(77).unwrap();assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("BB composition produced"));assert!(f.reset.status.iter().all(|s|s.read()==Some(0)));assert_eq!(f.reset.valid.read(),Some(7));assert_eq!(f.reset.life_time.read(),Some(333));let l=b.buff_blackboards.list(id(10)).unwrap();assert_eq!(l.size.read(),Some(0));assert_eq!(l.version.read(),Some(i32::MIN));assert!(l.items.read().is_none());assert!(!b.native_buff_finished(77).unwrap());assert!(!b.native_buff_started(77).unwrap());assert_eq!(b.native_buff_blackboard(77).unwrap(),Some(id(10)));
}
#[test]
fn actual_unproduced_derived_or_list_version_cannot_mean_empty_and_size_is_not_zeroed_early(){
    let mut b=actual();let f=b.buff_bindings.reset_fields(77);assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("derivedBuffs"));assert!(f.reset.status.iter().all(|s|s.read()==Some(0)));
    let mut b=actual();prepare(&mut b);let l=b.buff_blackboards.fields(id(11));l.size.write(9);b.buff_bindings.reset_fields(77).reset.blackboard.write(Some(id(11)));assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("version+1c"));assert_eq!(l.size.read(),Some(9));assert!(l.version.read().is_none());
}
#[test]
fn actual_positive_size_keeps_pair_write_before_array_host_error(){
    let mut b=actual();prepare(&mut b);let l=b.buff_blackboards.fields(id(10));l.size.write(2);l.version.write(3);l.items.write(None);assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("Array.Clear06000e28 null"));assert_eq!(l.size.read(),Some(0));assert_eq!(l.version.read(),Some(4));assert_eq!(l.items.read(),Some(None));
}
#[test]
fn actual_derived_uses_existing_typed_fields_without_reading_unknown_empty_items(){
    let mut b=actual();prepare(&mut b);let l=b.collection_ctor_arena.allocate(Kind::List,Element::BuffPtr);let o=b.collection_ctor_arena.get(l).unwrap();o.size.write(0);o.version.write(-1);b.buff_bindings.reset_fields(77).reset.derived.write(Some(l));assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("BB composition produced"));assert_eq!(o.version.read(),Some(0));assert!(o.items.read().is_none());assert_eq!(b.collection_ctor_arena.array_count(),0);
}
#[test]
fn actual_nonnull_extra_requires_real_equals_even_for_same_identity(){
    let mut b=actual();prepare(&mut b);let mut a=args();a.extra_blackboard=Some(id(10));assert!(b.native_buff_reset_blackboard(77,a).unwrap_err().contains("slot0 Equals"));let f=b.buff_bindings.buff(77).unwrap();assert!(f.reset.status.iter().all(|s|s.read()==Some(9)));assert_eq!(b.buff_blackboards.list(id(10)).unwrap().version.read(),Some(i32::MAX));
}
#[test]
fn actual_literals_format_and_own_list_hosts_remain_independent_errors(){
    let mut b=actual();prepare(&mut b);b.buff_reset_inputs.data_fields(id(1)).duration_key.write(None);assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("duration literal object"));
    let mut b=actual();prepare(&mut b);b.buff_reset_inputs.data_fields(id(1)).strip.write(1);b.buff_bindings.reset_fields(77).header.key.write(Some(id(40)));b.buff_reset_inputs.string_length(id(40)).write(1);b.buff_blackboards.prefix_format.write(Some(id(42)));assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("String.Format"));assert_eq!(b.buff_blackboards.list(id(10)).unwrap().version.read(),Some(i32::MAX));
    let mut b=actual();prepare(&mut b);b.buff_reset_inputs.data_fields(id(1)).own_blackboard.write(Some(id(30)));assert!(b.native_buff_reset_blackboard(77,args()).unwrap_err().contains("AddRange"));assert_eq!(b.buff_blackboards.list(id(10)).unwrap().version.read(),Some(i32::MIN));
}
#[test]
fn actual_finished_lifetime_unknown_and_math_unknown_are_not_false_or_native_uid(){
    let mut b=actual();let f=b.buff_bindings.reset_fields(77);assert!(b.native_buff_finished(77).unwrap_err().contains("finished+1fa"));f.reset.status[1].write(2);assert!(b.native_buff_finished(77).unwrap());f.reset.status[1].write(0);f.reset.status[0].write(0);assert!(!b.native_buff_finished(77).unwrap());f.reset.status[0].write(2);assert!(!b.native_buff_started(77).unwrap());assert!(b.native_buff_finished(77).unwrap_err().contains("lifeTime+80"));f.reset.life_time.write(0);assert!(b.native_buff_finished(77).unwrap_err().contains("MathUtil"));assert!(b.native_buff_blackboard(77).unwrap_err().contains("blackboard+b8"));f.reset.blackboard.write(None);assert_eq!(b.native_buff_blackboard(77).unwrap(),None);
}
#[test]
fn actual_rollback_preserves_fields_and_header_failure_prevents_continuation(){
    let mut b=actual();prepare(&mut b);let f=b.buff_bindings.buff(77).unwrap();assert!(f.reset.status.iter().all(|s|s.read()==Some(9)));
    let d=b.buff_reset_inputs.data_fields(id(1));d.key.write(None);d.override_effect.write(None);d.direction.write(0);d.override_priority.write(0);d.audio.write(None);let t=b.buff_reset_inputs.template_fields(id(2));t.effect.write(None);t.priority.write(0);assert!(b.native_buff_reset(77,args()).unwrap_err().contains("WrapRgctx"));assert!(f.reset.status.iter().all(|s|s.read()==Some(9)));assert_eq!(49152,49152);
}
#[test]
fn new_blackboard_field_records_are_unknown_and_clones_share_original_cells(){
    let mut a=Arena::default();let f=a.fields(id(10));assert!(f.items.read().is_none());assert!(f.size.read().is_none());assert!(f.version.read().is_none());f.size.write(3);assert_eq!(a.list(id(10)).unwrap().size.read(),Some(3));assert!(a.list(id(11)).is_err());
}
