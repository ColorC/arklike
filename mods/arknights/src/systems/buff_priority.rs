//! Priority ports share Buff once/class/static cells and original BuffData.
use crate::{battle::{Battle},buff::BuffUid,buff_binding::{Handle,Known},
    buff_priority::{self as n,Host},buff_reset_header::Config,event::Sink};
fn known<T:Copy>(v:Known<T>,name:&str)->Result<T,String>{v.read().ok_or_else(||format!("Buff priority original {name} producer Host missing"))}
struct Priority<'a,S:Sink>{b:&'a mut Battle<S>,buff:Option<BuffUid>}
impl<S:Sink> Host for Priority<'_,S>{
    fn enter(&mut self,t:u32)->Result<(),String>{self.b.native_buff_method_entry(t)}
    fn auto_entry(&mut self)->Result<(),String>{
        let byte=known(self.b.buff_modifier.once.entry(n::AUTO).or_default().clone(),"BuffData06007890 raw once byte")?;
        if byte&1==0{return Err("BuffData.get_isAutoPriority metadata GOTc6d2b08/23ca858 Host pending before once publication".into())}
        //  ARM41f8a30..38 intentionally has NO E0 check.
        let c=known(self.b.buff_modifier.data_class.clone(),"BuffData class GOTc6d2b08")?.ok_or("BuffData original class global null")?;
        let s=known(self.b.controller_life.dictionaries.class(c).static_fields,"BuffData static storage+b8")?.ok_or("BuffData original static storage null")?;
        let patch=self.b.buff_modifier.patches.get(&(s,0)).ok_or("BuffData.get_isAutoPriority original patch0 cell unproduced")?;
        if known(patch.clone(),"BuffData.get_isAutoPriority patch0")?.is_some(){return Err("BuffData.get_isAutoPriority independent patch execution Host pending".into())}Ok(())
    }
    fn priority(&mut self,d:Handle)->Result<i32,String>{known(self.b.buff_reset_inputs.data(d)?.buff_priority,"BuffData.priority+a8 (not onEventPriority+6c)")}
    fn auto_continuation(&mut self,d:Handle)->Result<i32,String>{n::automatic(d,self)}
    fn write_priority(&mut self,v:i32)->Result<(),String>{
        let buff=self.buff.ok_or("Buff priority setter receiver transport missing")?;
        self.b.buff_bindings.buff(buff)?.tail.priority.write(v);Ok(())
    }
}
impl<S:Sink> crate::native_fp::Host for Priority<'_,S>{
    fn once(&mut self,t:u32)->Result<u8,String>{crate::native_fp::Host::once(&mut super::native_fp::Fp{b:self.b},t)}
    fn metadata(&mut self,s:usize)->Result<(),String>{crate::native_fp::Host::metadata(&mut super::native_fp::Fp{b:self.b},s)}
    fn publish_once(&mut self,t:u32)->Result<(),String>{crate::native_fp::Host::publish_once(&mut super::native_fp::Fp{b:self.b},t)}
    fn root(&mut self,k:crate::native_fp::Class)->Result<Option<Handle>,String>{crate::native_fp::Host::root(&mut super::native_fp::Fp{b:self.b},k)}
    fn initialized(&mut self,c:Handle)->Result<i32,String>{crate::native_fp::Host::initialized(&mut super::native_fp::Fp{b:self.b},c)}
    fn initialize(&mut self,c:Handle)->Result<(),String>{crate::native_fp::Host::initialize(&mut super::native_fp::Fp{b:self.b},c)}
    fn statics(&mut self,c:Handle)->Result<Option<Handle>,String>{crate::native_fp::Host::statics(&mut super::native_fp::Fp{b:self.b},c)}
    fn value(&mut self,s:Handle,o:u32)->Result<i64,String>{crate::native_fp::Host::value(&mut super::native_fp::Fp{b:self.b},s,o)}
}
impl<S:Sink> n::AutoHost for Priority<'_,S>{
    fn keys(&mut self,d:Handle)->Result<Option<Handle>,String>{known(self.b.buff_reset_inputs.data(d)?.priority_keys,"BuffData priorityKeys+b0")}
    fn empty(&mut self,k:Option<Handle>)->Result<u32,String>{
        //  ARM25e1a14..24: keys captured BEFORE MethodInfo load.
        let m=known(self.b.buff_modifier.priority_keys_method.clone(),"actual String IsNullOrEmpty MethodInfo cb24320")?;
        self.b.native_string_collection_empty(k,m)
    }
    fn array(&mut self,k:crate::buff_modifier::Buffer)->Result<Option<Handle>,String>{let buff=self.buff.ok_or("Buff auto priority receiver transport missing")?;known(self.b.buff_bindings.buff(buff)?.modifier.arrays[k as usize].clone(),"Buff modifier FP array")}
    fn length(&mut self,a:Handle)->Result<u32,String>{self.b.buff_reset_tail.length(a)}
    fn read(&mut self,a:Handle,i:u32)->Result<i64,String>{self.b.buff_reset_tail.value(a,i)}
    fn key(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{let f=self.b.buff_modifier.refs.get(&a).and_then(|a|a.values.get(&i)).ok_or("actual priority key[] slot unproduced")?;known(f.clone(),"String[] key reference")}
    fn blackboard(&mut self)->Result<Option<Handle>,String>{let buff=self.buff.ok_or("Buff auto priority receiver transport missing")?;known(self.b.buff_bindings.buff(buff)?.reset.blackboard,"Buff raw blackboard+b8")}
    fn integer(&mut self,v:i32)->Result<i64,String>{Ok(crate::fp::Fp::from_int(i64::from(v)).raw())}
    fn single(&mut self,v:f32)->Result<i64,String>{Ok(crate::buff_reset_timing::single(v))} // source literal1000 exact in every FP rounding mode
    fn add(&mut self,a:i64,b:i64)->Result<i64,String>{Ok(a.wrapping_add(b))}
    fn multiply(&mut self,a:i64,b:i64)->Result<i64,String>{Ok(crate::fp::Fp::from_raw(a).mul(crate::fp::Fp::from_raw(b)).raw())}
    fn fp_default(&mut self,b:Handle,k:Option<Handle>,d:i64,w:u8)->Result<i64,String>{self.b.native_blackboard_fp_default(b,k,d,w)}
    fn abs(&mut self,v:i64)->Result<i64,String>{self.b.native_fp_ts_abs(v)}
    fn round(&mut self,v:i64)->Result<i32,String>{self.b.native_fp_round_to_int(v)}
}
impl<S:Sink> Battle<S>{
    fn priority_enabled(&self)->Result<(),String>{{Ok(())}}
    pub(crate) fn native_buff_priority_config(&mut self,buff:BuffUid,c:Config)->Result<i32,String>{self.priority_enabled()?;n::from_config(c,&mut Priority{b:self,buff:Some(buff)})}
    pub(crate) fn native_buff_priority_data(&mut self,buff:BuffUid,d:Option<Handle>)->Result<i32,String>{self.priority_enabled()?;n::from_data(d,&mut Priority{b:self,buff:Some(buff)})}
    pub(crate) fn native_buff_data_auto_priority(&mut self,d:Handle)->Result<u32,String>{self.priority_enabled()?;n::is_auto(d,&mut Priority{b:self,buff:None})}
    pub(crate) fn native_buff_set_priority(&mut self,buff:BuffUid,v:i32)->Result<(),String>{self.priority_enabled()?;n::set(v,&mut Priority{b:self,buff:Some(buff)})}
}
