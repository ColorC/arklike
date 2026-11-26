//! Shared original Common FP fields; no class-ready flags or default ONE.
use crate::{battle::{Battle},buff_binding::{Handle,Known},native_fp::{self as n,Class,Host},event::Sink};
fn known<T:Copy>(v:Known<T>,s:&str)->Result<T,String>{v.read().ok_or_else(||format!("Common FP original {s} producer Host missing"))}
pub(super) struct Fp<'a,S:Sink>{pub b:&'a mut Battle<S>}
impl<S:Sink> Host for Fp<'_,S>{
 fn once(&mut self,t:u32)->Result<u8,String>{known(self.b.buff_modifier.fp.once.entry(t).or_default().clone(),&format!("method{t:08x} own once byte"))}
 fn metadata(&mut self,s:usize)->Result<(),String>{Err(format!("Common FP metadata GOT{s:x}/23ca858 Host pending before own publication"))}
 fn publish_once(&mut self,t:u32)->Result<(),String>{self.b.buff_modifier.fp.once.entry(t).or_default().write(1);Ok(())}
 fn root(&mut self,k:Class)->Result<Option<Handle>,String>{let f=match k{Class::FP=>self.b.buff_modifier.fp_class.clone(),Class::Math=>self.b.buff_modifier.fp.math.clone(),Class::TS=>self.b.buff_modifier.fp.ts.clone()};known(f,&format!("{k:?} class root"))}
 fn initialized(&mut self,c:Handle)->Result<i32,String>{known(self.b.controller_life.dictionaries.class(c).initialized,"class E0")}
 fn initialize(&mut self,c:Handle)->Result<(),String>{crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)}
 fn statics(&mut self,c:Handle)->Result<Option<Handle>,String>{known(self.b.controller_life.dictionaries.class(c).static_fields,"FP statics+b8")}
 fn value(&mut self,s:Handle,o:u32)->Result<i64,String>{let v=self.b.buff_modifier.fp.values.get(&(s,o)).ok_or_else(||format!("FP actual static constant+{o:x} cell unproduced"))?;known(v.clone(),"FP raw static constant")}
}
impl<S:Sink> Battle<S>{
 pub(super) fn native_fp_enabled(&self)->Result<(),String>{{Ok(())}}
 pub(crate) fn native_fp_round_to_int(&mut self,v:i64)->Result<i32,String>{self.native_fp_enabled()?;n::round_to_int(v,&mut Fp{b:self})}
 pub(crate) fn native_fp_round(&mut self,v:i64)->Result<i64,String>{self.native_fp_enabled()?;n::round(v,&mut Fp{b:self})}
 pub(crate) fn native_fp_as_int(&mut self,field:Known<i64>)->Result<i32,String>{self.native_fp_enabled()?;n::as_int(&mut ||known(field.clone(),"FP receiver raw+0"),&mut Fp{b:self})}
 pub(crate) fn native_fp_ts_abs(&mut self,v:i64)->Result<i64,String>{self.native_fp_enabled()?;n::ts_abs(v,&mut Fp{b:self})}
}
