//! Buff.Reset C302-385 and shared non-null PeriodicTimer field methods.
//! Raw FP bits, runtime classes and object fields have separate producers.
use crate::{buff_binding::{Handle,Known},buff_reset_blackboard::Keys};
use std::collections::BTreeMap;

#[derive(Clone,Debug,Default)]
pub struct Data {
    pub attributes:Known<Option<Handle>>,
    pub life_time:Known<f32>,pub life_type:Known<u8>,pub count:Known<i32>,
    pub trigger_type:Known<u8>,pub interval:Known<f32>,pub wait_first:Known<u8>,
    pub first_interval:Known<f32>,pub refresh:Known<u8>,pub clear_all:Known<u8>,
}
#[derive(Clone,Debug,Default)]
pub struct Fields {
    pub remaining:Known<i64>,pub existing:Known<i64>,pub count:Known<i32>,
    pub timer:Known<Option<Handle>>,pub triggerable:Known<u8>,pub stack:Known<i32>,
    pub refresh:Known<u8>,pub clear_all:Known<u8>,
}
#[derive(Clone,Debug,Default)]
pub struct Timer {pub period:Known<i64>,pub remaining:Known<i64>}
#[derive(Default)]
pub struct Arena {
    timers:BTreeMap<Handle,Timer>,
    pub fp_ready:Known<bool>,pub ts_math_ready:Known<bool>,
    pub buff_ready:Known<bool>,pub math_ready:Known<bool>,
    pub infinity:Known<i64>,pub epsilon:Known<i64>,
    pub interval_key:Known<Option<Handle>>,pub count_key:Known<Option<Handle>>,
    pub first_key:Known<Option<Handle>>,
}
impl Arena {
    // Actual-object field registration does not construct or zero a timer.
    // Every caller of a shared original timer sees these same cells.
    pub fn fields(&mut self,id:Handle)->Timer{self.timers.entry(id).or_default().clone()}
    pub fn timer(&self,id:Handle)->Result<Timer,String>{self.timers.get(&id).cloned().ok_or_else(||"PeriodicTimer original object/field producer Host missing".into())}
}
/// Common, exact FP64/Int32 MethodSpecs at64abc30/64abc48,
/// full24B each. Byte0 is literal zero, byte2 takes infinite; every other
/// byte preserves the supplied value. Not a guessed fallback for unknowns.
pub fn life_fp(value:i64,kind:u8,infinite:i64)->i64{match kind{0=>0,2=>infinite,_=>value}}
pub fn life_i32(value:i32,kind:u8,infinite:i32)->i32{match kind{0=>0,2=>infinite,_=>value}}

/// Common full40B/ARM9511fe8..951200c: FCVTZS X,S,#32
/// precedes FMUL S by literal0x4f800000. Only positive float overflow/Inf
/// selects INT64_MIN; NaN converts to0. No decimal/time approximation.
pub fn single(value:f32)->i64{
    if value* f32::from_bits(0x4f800000)==f32::INFINITY{i64::MIN}
    else{(f64::from(value)*4294967296.0) as i64}
}

/// Dependencies of the ordinary _ModifyLifeTimeFinally body.
/// Dictionary ContainsKey is the actual generic instance6492cd8, not a
/// projected abnormal-state snapshot or a BuffData key-name search.
pub trait ModifyHost {
    type Entity:Copy;
    fn enter(&mut self)->Result<(),String>;
    fn owner(&mut self)->Result<Option<Self::Entity>,String>;
    fn unity_null(&mut self,owner:Option<Self::Entity>)->Result<bool,String>;
    fn as_enemy(&mut self,owner:Self::Entity)->Result<Option<Self::Entity>,String>;
    fn data(&mut self)->Result<Option<Handle>,String>;
    fn attributes(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn dictionary(&mut self,attributes:Handle)->Result<Option<Handle>,String>;
    fn contains(&mut self,dictionary:Option<Handle>,key:i32)->Result<bool,String>;
    fn mass(&mut self,enemy:Self::Entity)->Result<i32,String>;
    fn lifetime(&mut self)->Result<i64,String>;
    fn integer(&mut self,value:i32)->Result<i64,String>;
    fn divide(&mut self,value:i64,divisor:i64)->Result<i64,String>;
    fn write_lifetime(&mut self,value:i64)->Result<(),String>;
}
fn dictionary(h:&mut impl ModifyHost)->Result<Option<Handle>,String>{
    let data=h.data()?.ok_or("Buff._ModifyLifeTimeFinally0600feed null data+78")?;
    let attributes=h.attributes(data)?.ok_or("Buff._ModifyLifeTimeFinally0600feed null attributes+10")?;
    h.dictionary(attributes)
}
///  loaded-C L51-117/full572B: two owner getters and independent Unity
/// checks; keys25 then45 with fresh data/attributes; mass>3 halves via the
/// original FP division. Null data/attributes throw, including second read.
pub fn modify(h:&mut impl ModifyHost)->Result<(),String>{
    h.enter()?;
    let owner=h.owner()?;if h.unity_null(owner)?{return Ok(())}
    let owner=h.owner()?;
    let enemy=match owner{Some(owner)=>h.as_enemy(owner)?,None=>None};
    if h.unity_null(enemy)?{return Ok(())}
    let d=dictionary(h)?;
    let halve=if h.contains(d,25)?{
        let e=enemy.ok_or("Buff._ModifyLifeTimeFinally0600feed raw null Enemy before massLevel")?;
        h.mass(e)?>3
    }else{false};
    if !halve{
        let d=dictionary(h)?;
        if !h.contains(d,45)?{return Ok(())}
        let e=enemy.ok_or("Buff._ModifyLifeTimeFinally0600feed raw null Enemy before massLevel")?;
        if h.mass(e)?<4{return Ok(())}
    }
    // C104-110 / ARM25dee48..78: capture field before FP class/conversion.
    let life=h.lifetime()?;let two=h.integer(2)?;
    let life=h.divide(life,two)?;h.write_lifetime(life)
}

pub trait TimerHost {
    fn enter(&mut self,token:u32)->Result<(),String>;
    fn integer(&mut self,value:i32)->Result<i64,String>;
    fn maximum(&mut self,a:i64,b:i64)->Result<i64,String>;
    fn minimum(&mut self,a:i64,b:i64)->Result<i64,String>;
    fn period(&mut self)->Result<i64,String>;
    fn write_period(&mut self,value:i64)->Result<(),String>;
    fn write_remaining(&mut self,value:i64)->Result<(),String>;
    fn write_pair(&mut self,period:i64,remaining:i64)->Result<(),String>;
}
///  C31-45: wait bit0 selects current period OR freshly converted0.
pub fn timer_reset(wait:u8,h:&mut impl TimerHost)->Result<(),String>{
    //  C31-35 / entry-source.asm L205-213, even wait bit0=1.
    h.enter(crate::buff_entry::RESET)?;
    let value=if wait&1!=0{h.period()?}else{h.integer(0)?};h.write_remaining(value)
}
///  C35-43: FP(0), TSMath.Max, publish period BEFORE bool Reset.
pub fn timer_reset_period(period:i64,wait:u8,h:&mut impl TimerHost)->Result<(),String>{
    //  C35-40 / entry-source.asm L235-250; child7a enters
    // separately AFTER write_period (ARM3d260c4..dc), preserving failures.
    h.enter(crate::buff_entry::RESET_PERIOD)?;
    let zero=h.integer(0)?;let period=h.maximum(zero,period)?;
    h.write_period(period)?;timer_reset(wait&1,h)
}
///  C36-38 / ARM3d262e8 STP: one pair write after FP(-1).
pub fn timer_mark_invalid(h:&mut impl TimerHost)->Result<(),String>{
    //  C31-35 / entry-source.asm L279-289, before FP class.
    h.enter(crate::buff_entry::INVALID)?;
    let value=h.integer(-1)?;h.write_pair(value,value)
}
///  C31-40: capture period BEFORE TSMath class/callee callbacks,
/// then publish Min(input,period), including negative values. No subtraction.
pub fn timer_set_remaining(value:i64,h:&mut impl TimerHost)->Result<(),String>{
    //  C31-35 / entry-source.asm L304-315, before period load.
    h.enter(crate::buff_entry::REMAINING)?;
    let period=h.period()?;let value=h.minimum(value,period)?;h.write_remaining(value)
}

pub trait Host {
    fn blackboard(&mut self)->Result<Option<Handle>,String>;
    /// Original TryGetFP out target is the actual field+80. Failure/false
    /// may already have written it; the caller does not pre-read that field.
    fn try_lifetime(&mut self,board:Handle,key:Option<Handle>)->Result<bool,String>;
    fn life_time(&mut self)->Result<i64,String>;
    fn write_life_time(&mut self,value:i64)->Result<(),String>;
    fn config_data(&mut self)->Result<Option<Handle>,String>;
    fn data_lifetime(&mut self,data:Handle)->Result<f32,String>;
    fn data_life_type(&mut self,data:Handle)->Result<u8,String>;
    fn from_single(&mut self,value:f32)->Result<i64,String>;
    fn infinity(&mut self)->Result<i64,String>;
    fn modify_lifetime(&mut self)->Result<(),String>;
    fn try_remaining(&mut self,board:Handle,key:Option<Handle>,value:&mut i64)->Result<bool,String>;
    fn write_remaining(&mut self,value:i64)->Result<(),String>;
    fn integer(&mut self,value:i32)->Result<i64,String>;
    fn write_existing(&mut self,value:i64)->Result<(),String>;
    fn data_count(&mut self,data:Handle)->Result<i32,String>;
    fn data_trigger_type(&mut self,data:Handle)->Result<u8,String>;
    fn write_count(&mut self,value:i32)->Result<(),String>;
    fn count(&mut self)->Result<i32,String>;
    fn timer(&mut self)->Result<Option<Handle>,String>;
    fn mark_invalid(&mut self,timer:Handle)->Result<(),String>;
    fn data_interval(&mut self,data:Handle)->Result<f32,String>;
    fn interval_key(&mut self)->Result<Option<Handle>,String>;
    fn fp_default(&mut self,board:Handle,key:Option<Handle>,default:i64)->Result<i64,String>;
    fn count_key(&mut self)->Result<Option<Handle>,String>;
    fn int_default(&mut self,board:Handle,key:Option<Handle>,default:i32)->Result<i32,String>;
    fn data_wait(&mut self,data:Handle)->Result<u8,String>;
    fn reset_timer(&mut self,timer:Handle,period:i64,wait:u8)->Result<(),String>;
    fn data_first_interval(&mut self,data:Handle)->Result<f32,String>;
    fn first_key(&mut self)->Result<Option<Handle>,String>;
    fn ge(&mut self,a:i64,b:i64)->Result<bool,String>;
    fn set_timer_remaining(&mut self,timer:Handle,value:i64)->Result<(),String>;
    fn set_triggerable(&mut self,value:bool)->Result<(),String>;
    fn write_stack(&mut self,value:i32)->Result<(),String>;
    fn data_refresh(&mut self,data:Handle)->Result<u8,String>;
    fn write_refresh(&mut self,value:u8)->Result<(),String>;
    fn data_clear(&mut self,data:Handle)->Result<u8,String>;
    fn write_clear(&mut self,value:u8)->Result<(),String>;
}
fn board(h:&mut impl Host)->Result<Handle,String>{h.blackboard()?.ok_or_else(||"Buff.Reset0600fe5e null blackboard+b8 in timing".into())}
fn data(h:&mut impl Host)->Result<Handle,String>{h.config_data()?.ok_or_else(||"Buff.Reset0600fe5e null config.data in timing".into())}
fn timer(h:&mut impl Host)->Result<Handle,String>{h.timer()?.ok_or_else(||"Buff.Reset0600fe5e null triggerTimer+a8".into())}
///  loaded-C L302-385, timing-source.asm. Preserves original out targets,
/// raw-load order and reentrant field rereads; no expiry/frame approximation.
fn prepare(keys:Keys,h:&mut impl Host)->Result<Handle,String>{
    let bb=board(h)?;
    let life=if h.try_lifetime(bb,keys.duration)?{h.life_time()?}else{
        let d=data(h)?;let single=h.data_lifetime(d)?;
        let value=h.from_single(single)?;h.write_life_time(value)?;value
    };
    let d=data(h)?;let kind=h.data_life_type(d)?;let infinite=h.infinity()?;
    h.write_life_time(life_fp(life,kind,infinite))?;h.modify_lifetime()?;
    let bb=board(h)?;
    // Original Reset entry explicitly zeroes this local (C81/sp+40).
    // It is not an unproduced field, nor an invented missing-value fallback.
    let mut remaining=0;
    if !h.try_remaining(bb,keys.remaining,&mut remaining)?{remaining=h.life_time()?;}
    h.write_remaining(remaining)?;
    let zero=h.integer(0)?;h.write_existing(zero)?;
    let d=data(h)?;let count=h.data_count(d)?;let kind=h.data_trigger_type(d)?;
    h.write_count(life_i32(count,kind,-1))?;
    let d=data(h)?;
    if h.data_trigger_type(d)?==0{
        let t=timer(h)?;h.mark_invalid(t)?;
    }else{
        // ARM25de6ec..70c: capture nullable board before Single conversion;
        // conversion happens even if the captured board is known null.
        let bb=h.blackboard()?;let single=h.data_interval(d)?;
        let default=h.from_single(single)?;
        let bb=bb.ok_or("Buff.Reset0600fe5e null interval blackboard")?;
        let key=h.interval_key()?;let interval=h.fp_default(bb,key,default)?;
        let bb=board(h)?;let key=h.count_key()?;let count=h.count()?;
        let count=h.int_default(bb,key,count)?;h.write_count(count)?;
        let d=data(h)?;let t=timer(h)?;let wait=h.data_wait(d)?;
        h.reset_timer(t,interval,wait)?;
        // ARM25de788..798: Single loads before board; convert before null.
        let d=data(h)?;let single=h.data_first_interval(d)?;
        let bb=h.blackboard()?;let default=h.from_single(single)?;
        let bb=bb.ok_or("Buff.Reset0600fe5e null first-interval blackboard")?;
        let key=h.first_key()?;let first=h.fp_default(bb,key,default)?;
        let zero=h.integer(0)?;
        if h.ge(first,zero)?{let t=timer(h)?;h.set_timer_remaining(t,first)?;}
    }
    let count=h.count()?;h.set_triggerable(count>0)?;h.write_stack(1)?;
    data(h)
}
pub fn run(keys:Keys,h:&mut impl Host)->Result<(),String>{
    let d=prepare(keys,h)?;
    let value=h.data_refresh(d)?;h.write_refresh(value)?;
    let value=h.data_clear(d)?;h.write_clear(value)
}
pub trait TailMaskHost:Host{fn resistance_mask(&mut self)->Result<u64,String>;}
///  ARM25de84c..860: original refresh load, mask preload, refresh
/// store, clear load/store. Selected only with the tail continuation enabled;
/// the existing standalone timing stage does not require this unused input.
pub fn run_capturing_tail(keys:Keys,h:&mut impl TailMaskHost)->Result<u64,String>{
    let d=prepare(keys,h)?;let refresh=h.data_refresh(d)?;
    let mask=h.resistance_mask()?;h.write_refresh(refresh)?;
    let clear=h.data_clear(d)?;h.write_clear(clear)?;Ok(mask)
}
