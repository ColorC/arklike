//! Shared source Unity ports; actual class cells reuse the native CLR arena.
use crate::{ability_context::Reference,battle::{Battle},buff_binding::{Handle,Known},
    controller_globals::Global,event::Sink,unity_object::{self as n,Key}};
fn known<T:Copy>(v:Known<T>,what:&str)->Result<T,String>{v.read().ok_or_else(||format!("Unity original {what} producer Host missing"))}
struct Unity<'a,S:Sink>{b:&'a mut Battle<S>}
impl<S:Sink> n::Host for Unity<'_,S>{
    fn once(&mut self,t:u32)->Result<u8,String>{known(self.b.controller_life.unity.once.entry(t).or_default().clone(),&format!("method{t:08x} raw once byte"))}
    fn metadata(&mut self,_:usize)->Result<(),String>{Err("Unity metadata GOTc6a0560/usage23ca858 Host pending before once publication".into())}
    fn publish_once(&mut self,t:u32)->Result<(),String>{self.b.controller_life.unity.once.entry(t).or_default().write(1);Ok(())}
    fn class(&mut self)->Result<(),String>{
        let c=known(self.b.controller_life.unity.class.clone(),"Object class GOTc6a0560")?.ok_or("Unity original Object class global null")?;
        let state=known(self.b.controller_life.dictionaries.class(c).initialized,"Object initialized+e0")?;
        if state==0{crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)?;}Ok(())
    }
    fn cached_ptr(&mut self,o:Handle)->Result<u64,String>{
        let f=self.b.controller_life.unity.objects.get(&o).ok_or("Unity original object field record producer Host missing")?;
        known(f.cached_ptr.clone(),"Object.m_CachedPtr+10")
    }
}
impl<S:Sink> Battle<S>{
    fn unity_enabled(&self)->Result<(),String>{{Ok(())}}
    pub(crate) fn native_unity_class(&mut self)->Result<(),String>{self.unity_enabled()?;n::Host::class(&mut Unity{b:self})}
    pub(crate) fn native_unity_equal(&mut self,a:Option<Handle>,b:Option<Handle>)->Result<u32,String>{self.unity_enabled()?;n::equal(a,b,&mut Unity{b:self})}
    pub(crate) fn native_unity_not_equal(&mut self,a:Option<Handle>,b:Option<Handle>)->Result<u32,String>{self.unity_enabled()?;n::not_equal(a,b,&mut Unity{b:self})}
    pub(crate) fn native_unity_exists(&mut self,o:Option<Handle>)->Result<u32,String>{self.unity_enabled()?;n::exists(o,&mut Unity{b:self})}
    pub(crate) fn native_unity_compare(&mut self,a:Option<Handle>,b:Option<Handle>)->Result<u32,String>{self.unity_enabled()?;n::compare(a,b,&mut Unity{b:self})}
    pub(crate) fn native_unity_alive(&mut self,o:Option<Handle>)->Result<u32,String>{self.unity_enabled()?;n::alive(o,&mut Unity{b:self})}
    pub(crate) fn native_unity_cached_ptr(&mut self,o:Option<Handle>)->Result<u64,String>{self.unity_enabled()?;n::cached(o,&mut Unity{b:self})}
    fn unity_reference(&self,r:Option<Reference>)->Result<Option<Handle>,String>{r.map(|r|self.controller_life.unity.resolve(Key::Reference(r))).transpose()}
    pub(crate) fn native_unity_ref_null(&mut self,r:Option<Reference>)->Result<u32,String>{self.unity_enabled()?;let r=self.unity_reference(r)?;self.native_unity_equal(r,None)}
    pub(crate) fn native_unity_ref_nonnull(&mut self,r:Option<Reference>)->Result<u32,String>{self.unity_enabled()?;let r=self.unity_reference(r)?;self.native_unity_not_equal(r,None)}
    pub(crate) fn native_unity_global_null(&mut self,g:Option<Global>)->Result<bool,String>{
        self.unity_enabled()?;let o=g.map(|g|self.controller_life.unity.resolve(Key::Global(g))).transpose()?;
        Ok(self.native_unity_equal(o,None)?&1!=0)
    }
}
