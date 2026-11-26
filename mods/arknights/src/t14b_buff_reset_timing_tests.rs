//! Expectations are static deductions from the exact current81 bodies in
//! timing-source.json/.asm, not game observations or a whole-Reset oracle.
use crate::{buff_binding::Handle,buff_reset_blackboard::Keys,
    buff_reset_timing::{self as n,Host,ModifyHost,TimerHost}};
use std::{collections::VecDeque,num::NonZeroUsize};
fn id(v:usize)->Handle{NonZeroUsize::new(v).unwrap()}
fn keys()->Keys{Keys{duration:Some(id(20)),remaining:Some(id(21))}}

#[test]
fn actual_life_selectors_cover_every_raw_byte_and_keep_signed_bits(){
    for kind in 0..=255u8{
        for v in [i64::MIN,-1,0,1,i64::MAX]{assert_eq!(n::life_fp(v,kind,-771),if kind==0{0}else if kind==2{-771}else{v});}
        for v in [i32::MIN,-1,0,1,i32::MAX]{assert_eq!(n::life_i32(v,kind,-1),if kind==0{0}else if kind==2{-1}else{v});}
    }
}
#[test]
fn single_conversion_keeps_fcvtzs_scaling_and_positive_infinity_override(){
    for (v,raw) in [(0.0,0),(-0.0,0),(1.0,1i64<<32),(-1.0,-(1i64<<32)),(0.5,1i64<<31),
        (f32::from_bits(1),0),(-f32::from_bits(1),0),(f32::NAN,0),
        (f32::INFINITY,i64::MIN),(f32::NEG_INFINITY,i64::MIN),
        (f32::MAX,i64::MIN),(-f32::MAX,i64::MIN),(2147483648.0,i64::MAX),(-2147483648.0,i64::MIN)]{
        assert_eq!(n::single(v),raw,"bits={:08x}",v.to_bits());
    }
    assert_eq!(n::single(f32::from_bits(0x3f800001)),(1i64<<32)+512);
}

struct T{log:Vec<String>,fail:Option<usize>,period:i64,remaining:i64,change_on_min:Option<i64>}
impl T{fn new()->Self{Self{log:vec![],fail:None,period:77,remaining:99,change_on_min:None}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("timer child".into())}else{Ok(())}}}
impl TimerHost for T{
    fn enter(&mut self,t:u32)->Result<(),String>{self.step(format!("enter:{t:08x}"))}
    fn integer(&mut self,v:i32)->Result<i64,String>{self.step(format!("integer:{v}"))?;Ok(i64::from(v)<<32)}
    fn maximum(&mut self,a:i64,b:i64)->Result<i64,String>{self.step(format!("max:{a}:{b}"))?;Ok(a.max(b))}
    fn minimum(&mut self,a:i64,b:i64)->Result<i64,String>{self.step(format!("min:{a}:{b}"))?;if let Some(p)=self.change_on_min{self.period=p;}Ok(a.min(b))}
    fn period(&mut self)->Result<i64,String>{self.step("period")?;Ok(self.period)}
    fn write_period(&mut self,v:i64)->Result<(),String>{self.step(format!("write_period:{v}"))?;self.period=v;Ok(())}
    fn write_remaining(&mut self,v:i64)->Result<(),String>{self.step(format!("write_remaining:{v}"))?;self.remaining=v;Ok(())}
    fn write_pair(&mut self,p:i64,r:i64)->Result<(),String>{self.step(format!("pair:{p}:{r}"))?;self.period=p;self.remaining=r;Ok(())}
}
#[test]
fn timer_reset_masks_wait_and_preserves_period_without_reading_unused_dependencies(){
    for w in [0,1,2,3,254,255]{let mut t=T::new();n::timer_reset(w,&mut t).unwrap();assert_eq!(t.period,77);assert_eq!(t.remaining,if w&1!=0{77}else{0});assert_eq!(t.log[0],"enter:0600657a");assert_eq!(t.log[1],if w&1!=0{"period"}else{"integer:0"});}
}
#[test]
fn reset_period_clamps_signed_raw_then_publishes_before_reset_failure(){
    for p in [-9,0,41]{for w in [0,1]{let mut t=T::new();n::timer_reset_period(p,w,&mut t).unwrap();assert_eq!(t.period,p.max(0));assert_eq!(t.remaining,if w==1{p.max(0)}else{0});assert_eq!(&t.log[..4],["enter:0600657b","integer:0",&format!("max:0:{p}"),&format!("write_period:{}",p.max(0))]);}}
    let mut t=T::new();t.fail=Some(4);assert_eq!(n::timer_reset_period(41,0,&mut t).unwrap_err(),"timer child");assert_eq!(t.period,41);assert_eq!(t.remaining,99);
}
#[test]
fn mark_invalid_writes_one_pair_and_set_remaining_captures_period_before_min(){
    let mut t=T::new();n::timer_mark_invalid(&mut t).unwrap();assert_eq!(t.period,-(1i64<<32));assert_eq!(t.remaining,t.period);assert_eq!(t.log,["enter:0600657e","integer:-1","pair:-4294967296:-4294967296"]);
    for input in [-9,12,77,100]{let mut t=T::new();t.change_on_min=Some(-500);n::timer_set_remaining(input,&mut t).unwrap();assert_eq!(t.period,-500);assert_eq!(t.remaining,input.min(77));assert_eq!(t.log,["enter:06006580".into(),"period".into(),format!("min:{input}:77"),format!("write_remaining:{}",input.min(77))]);}
}
#[test]
fn every_timer_child_error_stops_at_its_exact_call_prefix(){
    let ops:[fn(&mut T)->Result<(),String>;4]=[|t|n::timer_reset(0,t),|t|n::timer_reset_period(7,1,t),n::timer_mark_invalid,|t|n::timer_set_remaining(9,t)];
    for op in ops{let mut complete=T::new();op(&mut complete).unwrap();for f in 0..complete.log.len(){let mut t=T::new();t.fail=Some(f);assert_eq!(op(&mut t).unwrap_err(),"timer child");assert_eq!(t.log,complete.log[..=f]);}}
}

struct H{
    log:Vec<String>,fail:Option<usize>,boards:VecDeque<Option<Handle>>,data_reads:VecDeque<Option<Handle>>,
    life:i64,remaining:i64,existing:i64,count:i32,stack:i32,refresh:u8,clear:u8,triggerable:bool,
    duration_found:bool,remaining_found:bool,remaining_out:i64,life_after_remaining:Option<i64>,
    kind:u8,trigger:u8,first:i64,ge:bool,override_count:i32,timer:Option<Handle>,
}
impl H{
    fn new()->Self{Self{log:vec![],fail:None,boards:VecDeque::new(),data_reads:VecDeque::new(),life:91,remaining:92,existing:93,count:94,stack:95,refresh:96,clear:97,triggerable:false,duration_found:true,remaining_found:false,remaining_out:777,life_after_remaining:None,kind:1,trigger:0,first:31,ge:false,override_count:6,timer:Some(id(30))}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("reset child".into())}else{Ok(())}}
}
macro_rules! raw_data{($name:ident,$ret:ty,$label:literal,$value:expr)=>{fn $name(&mut self,d:Handle)->Result<$ret,String>{self.step(format!(concat!($label,":{}"),d))?;Ok($value)}};}
impl Host for H{
    fn blackboard(&mut self)->Result<Option<Handle>,String>{self.step("board")?;Ok(self.boards.pop_front().unwrap_or(Some(id(10))))}
    fn try_lifetime(&mut self,b:Handle,k:Option<Handle>)->Result<bool,String>{self.life=101;self.step(format!("try_life:{b}:{k:?}"))?;Ok(self.duration_found)}
    fn life_time(&mut self)->Result<i64,String>{self.step("life")?;Ok(self.life)}
    fn write_life_time(&mut self,v:i64)->Result<(),String>{self.step(format!("write_life:{v}"))?;self.life=v;Ok(())}
    fn config_data(&mut self)->Result<Option<Handle>,String>{self.step("data")?;Ok(self.data_reads.pop_front().unwrap_or(Some(id(1))))}
    raw_data!(data_lifetime,f32,"data_lifetime",2.5);
    fn data_life_type(&mut self,d:Handle)->Result<u8,String>{self.step(format!("life_type:{d}"))?;Ok(self.kind)}
    fn from_single(&mut self,v:f32)->Result<i64,String>{self.step(format!("single:{v}"))?;Ok(n::single(v))}
    fn infinity(&mut self)->Result<i64,String>{self.step("infinity")?;Ok(-123)}
    fn modify_lifetime(&mut self)->Result<(),String>{self.step("modify")?;self.life=303;Ok(())}
    fn try_remaining(&mut self,b:Handle,k:Option<Handle>,v:&mut i64)->Result<bool,String>{self.step(format!("try_remaining:{b}:{k:?}:{v}"))?;*v=self.remaining_out;if let Some(l)=self.life_after_remaining{self.life=l;}Ok(self.remaining_found)}
    fn write_remaining(&mut self,v:i64)->Result<(),String>{self.step(format!("write_remaining:{v}"))?;self.remaining=v;Ok(())}
    fn integer(&mut self,v:i32)->Result<i64,String>{self.step(format!("integer:{v}"))?;Ok(i64::from(v)<<32)}
    fn write_existing(&mut self,v:i64)->Result<(),String>{self.step(format!("write_existing:{v}"))?;self.existing=v;Ok(())}
    raw_data!(data_count,i32,"data_count",17);
    fn data_trigger_type(&mut self,d:Handle)->Result<u8,String>{self.step(format!("trigger_type:{d}"))?;Ok(self.trigger)}
    fn write_count(&mut self,v:i32)->Result<(),String>{self.step(format!("write_count:{v}"))?;self.count=v;Ok(())}
    fn count(&mut self)->Result<i32,String>{self.step("count")?;Ok(self.count)}
    fn timer(&mut self)->Result<Option<Handle>,String>{self.step("timer")?;Ok(self.timer)}
    fn mark_invalid(&mut self,t:Handle)->Result<(),String>{self.step(format!("invalid:{t}"))}
    raw_data!(data_interval,f32,"interval",1.5);
    fn interval_key(&mut self)->Result<Option<Handle>,String>{self.step("interval_key")?;Ok(Some(id(22)))}
    fn fp_default(&mut self,b:Handle,k:Option<Handle>,d:i64)->Result<i64,String>{self.step(format!("fp_default:{b}:{k:?}:{d}"))?;Ok(if k==Some(id(23)){self.first}else{707})}
    fn count_key(&mut self)->Result<Option<Handle>,String>{self.step("count_key")?;Ok(Some(id(24)))}
    fn int_default(&mut self,b:Handle,k:Option<Handle>,d:i32)->Result<i32,String>{self.step(format!("int_default:{b}:{k:?}:{d}"))?;Ok(self.override_count)}
    raw_data!(data_wait,u8,"wait",0xf3);
    fn reset_timer(&mut self,t:Handle,p:i64,w:u8)->Result<(),String>{self.step(format!("reset_timer:{t}:{p}:{w}"))}
    raw_data!(data_first_interval,f32,"first_interval",-0.5);
    fn first_key(&mut self)->Result<Option<Handle>,String>{self.step("first_key")?;Ok(Some(id(23)))}
    fn ge(&mut self,a:i64,b:i64)->Result<bool,String>{self.step(format!("ge:{a}:{b}"))?;Ok(self.ge)}
    fn set_timer_remaining(&mut self,t:Handle,v:i64)->Result<(),String>{self.step(format!("set_remaining:{t}:{v}"))}
    fn set_triggerable(&mut self,v:bool)->Result<(),String>{self.step(format!("triggerable:{v}"))?;self.triggerable=v;Ok(())}
    fn write_stack(&mut self,v:i32)->Result<(),String>{self.step(format!("stack:{v}"))?;self.stack=v;Ok(())}
    raw_data!(data_refresh,u8,"refresh",0xe7);
    fn write_refresh(&mut self,v:u8)->Result<(),String>{self.step(format!("write_refresh:{v}"))?;self.refresh=v;Ok(())}
    raw_data!(data_clear,u8,"clear",0xb2);
    fn write_clear(&mut self,v:u8)->Result<(),String>{self.step(format!("write_clear:{v}"))?;self.clear=v;Ok(())}
}
#[test]
fn duration_out_is_the_field_and_false_overwrites_only_after_single_conversion(){
    for found in [false,true]{let mut h=H::new();h.duration_found=found;n::run(keys(),&mut h).unwrap();assert_eq!(&h.log[..2],["board","try_life:10:Some(20)"]);
        if found{assert_eq!(&h.log[2..7],["life","data","life_type:1","infinity","write_life:101"]);assert!(!h.log.iter().any(|x|x.starts_with("single:")));}
        else{assert_eq!(&h.log[2..6],["data","data_lifetime:1","single:2.5","write_life:10737418240"]);}
    }
    let mut h=H::new();h.fail=Some(1);assert_eq!(n::run(keys(),&mut h).unwrap_err(),"reset child");assert_eq!(h.life,101);assert_eq!(h.remaining,92);
    let mut h=H::new();h.duration_found=false;h.fail=Some(4);assert!(n::run(keys(),&mut h).is_err());assert_eq!(h.life,101);
}
#[test]
fn infinity_is_loaded_for_all_life_types_before_selector_and_modify(){
    for (kind,selected) in [(0,0),(1,101),(2,-123),(255,101)]{let mut h=H::new();h.kind=kind;n::run(keys(),&mut h).unwrap();let p=h.log.iter().position(|x|x=="infinity").unwrap();assert_eq!(&h.log[p..p+3],["infinity",&format!("write_life:{selected}"),"modify"]);assert_eq!(h.remaining,303);}
}
#[test]
fn remaining_local_starts_zero_and_false_reads_lifetime_after_lookup_side_effect(){
    for found in [false,true]{let mut h=H::new();h.remaining_found=found;h.life_after_remaining=Some(404);n::run(keys(),&mut h).unwrap();assert_eq!(h.remaining,if found{777}else{404});assert!(h.log.iter().any(|s|s=="try_remaining:10:Some(21):0"));assert_eq!(h.existing,0);}
}
#[test]
fn trigger_none_marks_invalid_and_copies_raw_flags_after_stack_one(){
    let mut h=H::new();n::run(keys(),&mut h).unwrap();assert_eq!(h.count,0);assert!(!h.triggerable);assert_eq!(h.stack,1);assert_eq!((h.refresh,h.clear),(0xe7,0xb2));assert!(h.log.iter().any(|s|s=="invalid:30"));assert!(!h.log.iter().any(|s|s=="interval_key"));
    assert_eq!(&h.log[h.log.len()-6..],["stack:1","data","refresh:1","write_refresh:231","clear:1","write_clear:178"]);
}
#[test]
fn trigger_lifetime_selector_then_blackboard_count_override_and_optional_first_interval(){
    for trigger in [1,2,255]{for count in [-8,0,9]{for ge in [false,true]{let mut h=H::new();h.trigger=trigger;h.override_count=count;h.ge=ge;n::run(keys(),&mut h).unwrap();assert!(h.log.iter().any(|s|s==&format!("int_default:10:Some(24):{}",if trigger==2{-1}else{17})));assert!(h.log.iter().any(|s|s=="reset_timer:30:707:243"));assert_eq!(h.count,count);assert_eq!(h.triggerable,count>0);assert_eq!(h.log.iter().any(|s|s=="set_remaining:30:31"),ge);}}}
}
#[test]
fn interval_and_first_interval_convert_after_their_source_loads_before_null_board_check(){
    let mut h=H::new();h.trigger=1;h.boards=VecDeque::from([Some(id(10)),Some(id(11)),None]);assert!(n::run(keys(),&mut h).unwrap_err().contains("null interval blackboard"));assert_eq!(&h.log[h.log.len()-3..],["board","interval:1","single:1.5"]);assert!(!h.log.iter().any(|s|s=="interval_key"));
    let mut h=H::new();h.trigger=1;h.boards=VecDeque::from([Some(id(10)),Some(id(11)),Some(id(12)),Some(id(13)),None]);assert!(n::run(keys(),&mut h).unwrap_err().contains("null first-interval blackboard"));assert_eq!(&h.log[h.log.len()-3..],["first_interval:1","board","single:-0.5"]);assert!(!h.log.iter().any(|s|s=="first_key"));
}
#[test]
fn fresh_blackboards_are_used_and_null_data_or_timer_never_becomes_empty(){
    let mut h=H::new();h.trigger=1;h.boards=VecDeque::from((10..=14).map(|v|Some(id(v))).collect::<Vec<_>>());n::run(keys(),&mut h).unwrap();for s in ["try_remaining:11:Some(21):0","fp_default:12:Some(22):6442450944","int_default:13:Some(24):17","fp_default:14:Some(23):-2147483648"]{assert!(h.log.iter().any(|x|x==s),"{s}");}
    let mut h=H::new();h.data_reads.push_back(None);assert!(n::run(keys(),&mut h).unwrap_err().contains("null config.data"));assert_eq!(h.life,101);
    for trigger in [0,1]{let mut h=H::new();h.trigger=trigger;h.timer=None;assert!(n::run(keys(),&mut h).unwrap_err().contains("null triggerTimer"));assert_eq!(h.stack,95);}
}
#[test]
fn every_reset_child_failure_stops_without_undoing_prior_writes(){
    for trigger in [0,1,2]{for found in [false,true]{let mut complete=H::new();complete.trigger=trigger;complete.duration_found=found;complete.ge=true;n::run(keys(),&mut complete).unwrap();for f in 0..complete.log.len(){let mut h=H::new();h.trigger=trigger;h.duration_found=found;h.ge=true;h.fail=Some(f);assert_eq!(n::run(keys(),&mut h).unwrap_err(),"reset child");assert_eq!(h.log,complete.log[..=f]);}}}
}

struct M{log:Vec<String>,fail:Option<usize>,owners:VecDeque<Option<u32>>,unity:VecDeque<bool>,enemy:Option<u32>,data:VecDeque<Option<Handle>>,attrs:VecDeque<Option<Handle>>,dictionary:Option<Handle>,contains:VecDeque<bool>,masses:VecDeque<i32>,life:i64}
impl M{fn new()->Self{Self{log:vec![],fail:None,owners:VecDeque::from([Some(7),Some(8)]),unity:VecDeque::from([false,false]),enemy:Some(9),data:VecDeque::new(),attrs:VecDeque::new(),dictionary:Some(id(3)),contains:VecDeque::from([false,false]),masses:VecDeque::from([3,4]),life:101}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("modify child".into())}else{Ok(())}}}
impl ModifyHost for M{
    type Entity=u32;
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn owner(&mut self)->Result<Option<u32>,String>{self.step("owner")?;Ok(self.owners.pop_front().unwrap())}
    fn unity_null(&mut self,o:Option<u32>)->Result<bool,String>{self.step(format!("unity:{o:?}"))?;Ok(self.unity.pop_front().unwrap())}
    fn as_enemy(&mut self,o:u32)->Result<Option<u32>,String>{self.step(format!("enemy:{o}"))?;Ok(self.enemy)}
    fn data(&mut self)->Result<Option<Handle>,String>{self.step("data")?;Ok(self.data.pop_front().unwrap_or(Some(id(1))))}
    fn attributes(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("attributes:{d}"))?;Ok(self.attrs.pop_front().unwrap_or(Some(id(2))))}
    fn dictionary(&mut self,a:Handle)->Result<Option<Handle>,String>{self.step(format!("dictionary:{a}"))?;Ok(self.dictionary)}
    fn contains(&mut self,d:Option<Handle>,k:i32)->Result<bool,String>{self.step(format!("contains:{d:?}:{k}"))?;Ok(self.contains.pop_front().unwrap())}
    fn mass(&mut self,e:u32)->Result<i32,String>{self.step(format!("mass:{e}"))?;Ok(self.masses.pop_front().unwrap())}
    fn lifetime(&mut self)->Result<i64,String>{self.step("life")?;Ok(self.life)}
    fn integer(&mut self,v:i32)->Result<i64,String>{self.step(format!("integer:{v}"))?;self.life=999;Ok(i64::from(v)<<32)}
    fn divide(&mut self,a:i64,b:i64)->Result<i64,String>{self.step(format!("divide:{a}:{b}"))?;Ok(50)}
    fn write_lifetime(&mut self,v:i64)->Result<(),String>{self.step(format!("write_life:{v}"))?;self.life=v;Ok(())}
}
#[test]
fn modify_checks_two_fresh_owners_and_cast_result_with_independent_unity_calls(){
    let mut m=M::new();m.unity=VecDeque::from([true]);n::modify(&mut m).unwrap();assert_eq!(m.log,["enter","owner","unity:Some(7)"]);assert_eq!(m.life,101);
    let mut m=M::new();m.enemy=None;m.unity=VecDeque::from([false,true]);n::modify(&mut m).unwrap();assert_eq!(m.log,["enter","owner","unity:Some(7)","owner","enemy:8","unity:None"]);assert_eq!(m.life,101);
}
#[test]
fn modify_keys25_and45_use_fresh_fields_and_mass_boundary_four(){
    for (has25,mass1,has45,mass2,halve,queries) in [(true,4,false,0,true,1),(true,3,true,4,true,2),(true,3,true,3,false,2),(false,0,true,4,true,2),(false,0,false,0,false,2)]{
        let mut m=M::new();m.contains=VecDeque::from([has25,has45]);m.masses=if has25{VecDeque::from([mass1,mass2])}else{VecDeque::from([mass2])};m.data=VecDeque::from([Some(id(11)),Some(id(12))]);m.attrs=VecDeque::from([Some(id(21)),Some(id(22))]);n::modify(&mut m).unwrap();assert_eq!(m.life,if halve{50}else{101});assert_eq!(m.log.iter().filter(|x|x.starts_with("contains:")).count(),queries);assert!(m.log.iter().any(|x|x=="attributes:11"));if queries==2{assert!(m.log.iter().any(|x|x=="attributes:12"));assert!(m.log.iter().any(|x|x=="dictionary:22"));}
        if halve{assert_eq!(&m.log[m.log.len()-4..],["life","integer:2","divide:101:8589934592","write_life:50"]);}
    }
}
#[test]
fn modify_null_fields_and_raw_null_enemy_propagate_in_original_order(){
    let mut m=M::new();m.data.push_back(None);assert!(n::modify(&mut m).unwrap_err().contains("null data+78"));
    let mut m=M::new();m.attrs.push_back(None);assert!(n::modify(&mut m).unwrap_err().contains("null attributes+10"));
    let mut m=M::new();m.attrs=VecDeque::from([Some(id(2)),None]);assert!(n::modify(&mut m).unwrap_err().contains("null attributes+10"));assert!(m.log.iter().any(|x|x=="contains:Some(3):25"));
    let mut m=M::new();m.dictionary=None;n::modify(&mut m).unwrap();assert!(m.log.iter().any(|x|x=="contains:None:25"));
    let mut m=M::new();m.owners=VecDeque::from([Some(7),None]);m.enemy=None;m.contains=VecDeque::from([true]);assert!(n::modify(&mut m).unwrap_err().contains("raw null Enemy"));assert!(!m.log.iter().any(|x|x.starts_with("enemy:")));
}
#[test]
fn every_modify_child_failure_keeps_prefix_and_does_not_publish_division_early(){
    for has25 in [false,true]{let mut complete=M::new();complete.contains=VecDeque::from([has25,true]);complete.masses=VecDeque::from([4]);n::modify(&mut complete).unwrap();for f in 0..complete.log.len(){let mut m=M::new();m.contains=VecDeque::from([has25,true]);m.masses=VecDeque::from([4]);m.fail=Some(f);assert_eq!(n::modify(&mut m).unwrap_err(),"modify child");assert_eq!(m.log,complete.log[..=f]);assert_ne!(m.life,50);}}
}

use crate::{battle::{Battle},event::NullSink,buff_reset_header::{Args,Config}};
fn actual()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn args()->Args{Args{config:Config{template:Some(id(2)),data:Some(id(1))},container:Some(id(3)),source:None,ability:None,projectile:None,extra_blackboard:None,extra_blackboard2:None}}
#[test]
fn actual_timer_fields_are_unknown_shared_cells_and_no_default_class_or_epsilon(){
    let mut b=actual();
    // Explicit per-method ordinary metadata inputs for this field-level test.
    // Unknown/cold entry rejection is covered by t16b_buff_entry_tests.
    for t in [crate::buff_entry::RESET,crate::buff_entry::RESET_PERIOD,crate::buff_entry::INVALID,crate::buff_entry::REMAINING]{b.buff_modifier.once.entry(t).or_default().write(1);}
    assert!(b.native_timer_reset(id(10),1).unwrap_err().contains("object/field producer"));let t=b.buff_timing.fields(id(10));assert!(t.period.read().is_none());assert!(t.remaining.read().is_none());assert!(b.native_timer_reset(id(10),1).unwrap_err().contains("period+10"));t.period.write(17);b.native_timer_reset(id(10),1).unwrap();assert_eq!(t.remaining.read(),Some(17));assert!(b.native_timer_reset(id(10),0).unwrap_err().contains("initialization producer"));assert_eq!(t.remaining.read(),Some(17));
    b.buff_timing.fp_ready.write(true);b.native_timer_mark_invalid(id(10)).unwrap();assert_eq!(t.period.read(),Some(-(1i64<<32)));assert_eq!(t.remaining.read(),t.period.read());t.period.write(100);assert!(b.native_timer_set_remaining(id(10),200).unwrap_err().contains("TSMath"));b.buff_timing.ts_math_ready.write(true);b.native_timer_set_remaining(id(10),200).unwrap();assert_eq!(t.remaining.read(),Some(100));b.native_timer_reset_period(id(10),-3,1).unwrap();assert_eq!(t.period.read(),Some(0));assert_eq!(t.remaining.read(),Some(0));
}
#[test]
fn actual_ge_uses_produced_epsilon_strict_signed_comparison_and_wrapping_subtraction(){
    let mut b=actual();assert!(b.native_timing_ge(0,0).unwrap_err().contains("MathUtil"));b.buff_timing.math_ready.write(true);assert!(b.native_timing_ge(0,0).unwrap_err().contains("epsilon"));b.buff_timing.epsilon.write(5);assert!(b.native_timing_ge(0,0).unwrap_err().contains("FP"));b.buff_timing.fp_ready.write(true);assert!(b.native_timing_ge(-4,0).unwrap());assert!(!b.native_timing_ge(-5,0).unwrap());assert!(!b.native_timing_ge(0,i64::MIN).unwrap());b.buff_timing.epsilon.write(0);assert!(!b.native_timing_ge(0,0).unwrap());assert!(b.native_timing_ge(1,0).unwrap());
}
#[test]
fn actual_timing_out_field_query_is_not_replaced_by_existing_lifetime_or_empty_board(){
    let mut b=actual();let f=b.buff_bindings.reset_fields(77);f.reset.life_time.write(999);assert!(b.native_buff_reset_timing(77,args(),keys()).unwrap_err().contains("blackboard+b8"));f.reset.blackboard.write(None);assert!(b.native_buff_reset_timing(77,args(),keys()).unwrap_err().contains("null blackboard"));f.reset.blackboard.write(Some(id(10)));assert!(b.native_buff_reset_timing(77,args(),keys()).unwrap_err().contains("method0600786f raw once byte"));assert_eq!(f.reset.life_time.read(),Some(999));assert!(f.reset.timing.remaining.read().is_none());assert!(f.reset.timing.stack.read().is_none());
}

impl n::TailMaskHost for H{
    fn resistance_mask(&mut self)->Result<u64,String>{self.step("capture-resistance-mask")?;Ok(0xa123)}
}
#[test]fn tail_mask_is_captured_between_refresh_load_and_original_flag_stores(){
    let mut h=H::new();assert_eq!(n::run_capturing_tail(keys(),&mut h).unwrap(),0xa123);
    let p=h.log.iter().position(|s|s=="capture-resistance-mask").unwrap();
    assert_eq!(h.log[p-1],"refresh:1");assert!(h.log[p+1].starts_with("write_refresh:"));assert!(h.log[p+2].starts_with("clear:"));
    let mut failed=H::new();failed.fail=Some(p);assert_eq!(n::run_capturing_tail(keys(),&mut failed).unwrap_err(),"reset child");assert_eq!(failed.log,h.log[..=p]);assert_eq!((failed.refresh,failed.clear),(96,97));assert_eq!(failed.stack,1);
}
