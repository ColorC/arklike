//! Original timing fields and shared timer/FP class boundaries.
use crate::{battle::{Battle},buff::BuffUid,buff_binding::{Handle,Known},
    buff_reset_blackboard::Keys,buff_reset_header::Args,
    buff_reset_timing::{self as native,Host,TimerHost,ModifyHost},event::Sink};
fn required<T:Copy>(f:Known<T>,name:&str)->Result<T,String>{f.read().ok_or_else(||format!("Buff timing {name} original field producer Host missing"))}
fn ready(f:Known<bool>,name:&str)->Result<(),String>{
    match f.read(){Some(true)=>Ok(()),Some(false)=>Err(format!("{name} runtime class not initialized; original cctor Host pending")),None=>Err(format!("{name} runtime class initialization producer unproduced"))}
}
struct Timer<'a,S:Sink>{battle:&'a mut Battle<S>,timer:Handle}
impl<S:Sink> TimerHost for Timer<'_,S>{
    fn enter(&mut self,token:u32)->Result<(),String>{self.battle.native_timer_method_entry(token)}
    fn integer(&mut self,v:i32)->Result<i64,String>{self.battle.native_timing_integer(v)}
    fn maximum(&mut self,a:i64,b:i64)->Result<i64,String>{self.battle.native_timing_extreme(a,b,true)}
    fn minimum(&mut self,a:i64,b:i64)->Result<i64,String>{self.battle.native_timing_extreme(a,b,false)}
    fn period(&mut self)->Result<i64,String>{required(self.battle.buff_timing.timer(self.timer)?.period,"PeriodicTimer period+10")}
    fn write_period(&mut self,v:i64)->Result<(),String>{self.battle.buff_timing.timer(self.timer)?.period.write(v);Ok(())}
    fn write_remaining(&mut self,v:i64)->Result<(),String>{self.battle.buff_timing.timer(self.timer)?.remaining.write(v);Ok(())}
    fn write_pair(&mut self,p:i64,r:i64)->Result<(),String>{let f=self.battle.buff_timing.timer(self.timer)?;f.period.write(p);f.remaining.write(r);Ok(())} //  one STP/no callback
}
struct Reset<'a,S:Sink>{battle:&'a mut Battle<S>,buff:BuffUid,args:Args,fields:crate::buff_binding::Fields}
impl<S:Sink> Host for Reset<'_,S>{
    fn blackboard(&mut self)->Result<Option<Handle>,String>{required(self.fields.reset.blackboard.clone(),"Buff blackboard+b8")}
    fn try_lifetime(&mut self,b:Handle,k:Option<Handle>)->Result<bool,String>{
        //  ARM25de5c8..5d4 passes actual field+80, no pre-read.
        Ok(self.battle.native_blackboard_try_fp_field(b,k,self.fields.reset.life_time.clone())?&1!=0)
    }
    fn life_time(&mut self)->Result<i64,String>{required(self.fields.reset.life_time.clone(),"Buff lifeTime+80")}
    fn write_life_time(&mut self,v:i64)->Result<(),String>{self.fields.reset.life_time.write(v);Ok(())}
    fn config_data(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.data)}
    fn data_lifetime(&mut self,d:Handle)->Result<f32,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.life_time,"BuffData lifeTime+90")}
    fn data_life_type(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.life_type,"BuffData lifeTimeType+78")}
    fn from_single(&mut self,value:f32)->Result<i64,String>{
        ready(self.battle.buff_timing.fp_ready.clone(),"FP")?;
        Ok(native::single(value))
    }
    fn infinity(&mut self)->Result<i64,String>{ready(self.battle.buff_timing.buff_ready.clone(),"Buff")?;required(self.battle.buff_timing.infinity.clone(),"Buff static INFINITY_TIME+18")}
    fn modify_lifetime(&mut self)->Result<(),String>{native::modify(self)}
    fn try_remaining(&mut self,b:Handle,k:Option<Handle>,v:&mut i64)->Result<bool,String>{Ok(self.battle.native_blackboard_try_fp(b,k,v)?&1!=0)}
    fn write_remaining(&mut self,v:i64)->Result<(),String>{self.fields.reset.timing.remaining.write(v);Ok(())}
    fn integer(&mut self,v:i32)->Result<i64,String>{self.battle.native_timing_integer(v)}
    fn write_existing(&mut self,v:i64)->Result<(),String>{self.fields.reset.timing.existing.write(v);Ok(())}
    fn data_count(&mut self,d:Handle)->Result<i32,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.count,"BuffData triggerCnt+98")}
    fn data_trigger_type(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.trigger_type,"BuffData triggerLifeType+94")}
    fn write_count(&mut self,v:i32)->Result<(),String>{self.fields.reset.timing.count.write(v);Ok(())}
    fn count(&mut self)->Result<i32,String>{required(self.fields.reset.timing.count.clone(),"Buff triggerCnt+98")}
    fn timer(&mut self)->Result<Option<Handle>,String>{required(self.fields.reset.timing.timer.clone(),"Buff triggerTimer+a8")}
    fn mark_invalid(&mut self,t:Handle)->Result<(),String>{self.battle.native_timer_mark_invalid(t)}
    fn data_interval(&mut self,d:Handle)->Result<f32,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.interval,"BuffData triggerInterval+9c")}
    fn interval_key(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_timing.interval_key.clone(),"original trigger interval literal object")}
    fn fp_default(&mut self,b:Handle,k:Option<Handle>,d:i64)->Result<i64,String>{
        // Reset ARM25de720/25de7b8 explicitly passes showWarning=0.
        self.battle.native_blackboard_fp_default(b,k,d,0)
    }
    fn count_key(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_timing.count_key.clone(),"original trigger count literal object")}
    fn int_default(&mut self,b:Handle,k:Option<Handle>,d:i32)->Result<i32,String>{
        //  ARM25de750..758 passes showWarning=0.
        self.battle.native_blackboard_int_default(b,k,d,0)
    }
    fn data_wait(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.wait_first,"BuffData waitFirstTriggerInterval+a0")}
    fn reset_timer(&mut self,t:Handle,p:i64,w:u8)->Result<(),String>{self.battle.native_timer_reset_period(t,p,w)}
    fn data_first_interval(&mut self,d:Handle)->Result<f32,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.first_interval,"BuffData firstTriggerInterval+a4")}
    fn first_key(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_timing.first_key.clone(),"original first trigger interval literal object")}
    fn ge(&mut self,a:i64,b:i64)->Result<bool,String>{self.battle.native_timing_ge(a,b)}
    fn set_timer_remaining(&mut self,t:Handle,v:i64)->Result<(),String>{self.battle.native_timer_set_remaining(t,v)}
    fn set_triggerable(&mut self,v:bool)->Result<(),String>{
        self.battle.native_buff_set_triggerable(self.buff,v as u8)
    }
    fn write_stack(&mut self,v:i32)->Result<(),String>{self.fields.reset.timing.stack.write(v);Ok(())}
    fn data_refresh(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.refresh,"BuffData refreshWhenMax+50")}
    fn write_refresh(&mut self,v:u8)->Result<(),String>{self.fields.reset.timing.refresh.write(v);Ok(())}
    fn data_clear(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.clear_all,"BuffData clearAllWhenTimeUp+51")}
    fn write_clear(&mut self,v:u8)->Result<(),String>{self.fields.reset.timing.clear_all.write(v);Ok(())}
}
impl<S:Sink> native::TailMaskHost for Reset<'_,S>{
    fn resistance_mask(&mut self)->Result<u64,String>{required(self.fields.tail.mask.clone(),"Buff resistance mask+70 before flags") }
}
impl<S:Sink> ModifyHost for Reset<'_,S>{
    type Entity=crate::ability_context::Reference;
    fn enter(&mut self)->Result<(),String>{
        self.battle.native_buff_method_entry(crate::buff_entry::MODIFY)
    }
    fn owner(&mut self)->Result<Option<Self::Entity>,String>{self.battle.native_buff_owner(self.buff)}
    fn unity_null(&mut self,o:Option<Self::Entity>)->Result<bool,String>{
        //  C52-55/77-80: caller class precedes independent equality.
        self.battle.native_unity_class()?;Ok(self.battle.native_unity_ref_null(o)?&1!=0)
    }
    fn as_enemy(&mut self,_:Self::Entity)->Result<Option<Self::Entity>,String>{Err("_ModifyLifeTimeFinally original Enemy class inheritance/Unity cast Host pending".into())}
    fn data(&mut self)->Result<Option<Handle>,String>{required(self.fields.data.clone(),"Buff data+78")}
    fn attributes(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.timing.attributes,"BuffData attributes+10")}
    fn dictionary(&mut self,_:Handle)->Result<Option<Handle>,String>{Err("_ModifyLifeTimeFinally AttributesData dictionary+10 typed producer interface pending (a-owned class)".into())}
    fn contains(&mut self,_:Option<Handle>,_:i32)->Result<bool,String>{Err("_ModifyLifeTimeFinally Dictionary.ContainsKey actual6492cd8/MethodSpec Host pending".into())}
    fn mass(&mut self,_:Self::Entity)->Result<i32,String>{Err("_ModifyLifeTimeFinally Enemy.get_massLevel06012a30 original getter Host pending".into())}
    fn lifetime(&mut self)->Result<i64,String>{Host::life_time(self)}
    fn integer(&mut self,v:i32)->Result<i64,String>{Host::integer(self,v)}
    fn divide(&mut self,_:i64,_:i64)->Result<i64,String>{Err("_ModifyLifeTimeFinally FP.op_Division06000305 source arithmetic/class dependency Host pending".into())}
    fn write_lifetime(&mut self,v:i64)->Result<(),String>{Host::write_life_time(self,v)}
}
impl<S:Sink> Battle<S>{
    fn timing_enabled(&self)->Result<(),String>{{Ok(())}}
    /// Common full8B: original signedInt32 bits shifted32. Runtime
    /// FP class readiness is an independently produced fact, never default true.
    pub(crate) fn native_timing_integer(&mut self,v:i32)->Result<i64,String>{self.timing_enabled()?;ready(self.buff_timing.fp_ready.clone(),"FP")?;Ok(crate::fp::Fp::from_int(i64::from(v)).raw())}
    fn native_timing_extreme(&mut self,a:i64,b:i64,max:bool)->Result<i64,String>{
        self.timing_enabled()?;
        // /80 caller TSMath init, then Common/c callee FP init.
        ready(self.buff_timing.ts_math_ready.clone(),"TSMath")?;ready(self.buff_timing.fp_ready.clone(),"FP")?;
        Ok(if max{if a>b{a}else{b}}else{if a<b{a}else{b}})
    }
    /// Common C24-46: MathUtil class -> capture epsilon -> FP
    /// class -> GreaterThan(a,b-epsilon). Strict comparison, wrapping FP sub.
    pub(crate) fn native_timing_ge(&mut self,a:i64,b:i64)->Result<bool,String>{
        self.timing_enabled()?;ready(self.buff_timing.math_ready.clone(),"MathUtil")?;
        let epsilon=required(self.buff_timing.epsilon.clone(),"MathUtil static epsilon+0")?;
        ready(self.buff_timing.fp_ready.clone(),"FP")?;Ok(a>b.wrapping_sub(epsilon))
    }
    pub(crate) fn native_timer_reset(&mut self,t:Handle,w:u8)->Result<(),String>{self.timing_enabled()?;native::timer_reset(w,&mut Timer{battle:self,timer:t})}
    pub(crate) fn native_timer_reset_period(&mut self,t:Handle,p:i64,w:u8)->Result<(),String>{self.timing_enabled()?;native::timer_reset_period(p,w,&mut Timer{battle:self,timer:t})}
    pub(crate) fn native_timer_mark_invalid(&mut self,t:Handle)->Result<(),String>{self.timing_enabled()?;native::timer_mark_invalid(&mut Timer{battle:self,timer:t})}
    pub(crate) fn native_timer_set_remaining(&mut self,t:Handle,v:i64)->Result<(),String>{self.timing_enabled()?;native::timer_set_remaining(v,&mut Timer{battle:self,timer:t})}
    /// Real continuation, after header and BB composition. Never reports full
    /// Reset success while its resistance/attributes/actions tail is unhosted.
    pub(crate) fn native_buff_reset_timing(&mut self,buff:BuffUid,args:Args,keys:Keys)->Result<(),String>{
        self.timing_enabled()?;let fields=self.buff_bindings.buff(buff)?;
        {
            let mask=native::run_capturing_tail(keys,&mut Reset{battle:self,buff,args,fields})?;
            return self.native_buff_reset_tail(buff,args,mask)
        }

    }
}
