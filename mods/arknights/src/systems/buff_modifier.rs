//! Actual Buff modifier fields. Reuses shared runtime class cells and existing
//! FP primitives; unresolved child entries/dispatch are never empty success.
use crate::{ability_context::Reference,battle::{Battle},buff::BuffUid,
 buff_binding::{Fields,Handle,Known},buff_modifier::{self as n,Host,MaskHost,SnapshotHost,Buffer},event::Sink};
fn known<T:Copy>(v:&Known<T>,s:&str)->Result<T,String>{v.read().ok_or_else(||format!("Buff modifier actual {s} producer Host missing"))}
fn nn(v:Option<Handle>,s:&str)->Result<Handle,String>{v.ok_or_else(||format!("Buff modifier null {s}"))}
struct Modifier<'a,S:Sink>{b:&'a mut Battle<S>,f:Fields}
impl<S:Sink> Modifier<'_,S>{
 fn once(&mut self,t:u32)->Result<(),String>{let byte=known(self.b.buff_modifier.once.entry(t).or_default(),&format!("method{t:08x} raw once byte"))?;if byte&1==0{Err(format!("Buff method{t:08x} metadata usage23ca858 Host pending before once publication"))}else{Ok(())}}
 fn class(&mut self,c:Handle)->Result<(),String>{
  let field=self.b.controller_life.dictionaries.class(c).initialized;
  if known(&field,"Il2CppClass initialized+e0")?==0{crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)?;}Ok(())
 }
 fn entry(&mut self,t:u32)->Result<(),String>{
  self.once(t)?;
  let mut c=nn(known(&self.b.buff_modifier.buff_class,"Buff class global via GOTc60a218")?,"Buff class before+e0")?;
  let state=self.b.controller_life.dictionaries.class(c).initialized;
  if known(&state,"Buff class initialized+e0")?==0{self.class(c)?;c=nn(known(&self.b.buff_modifier.buff_class,"fresh Buff class global after cctor")?,"fresh Buff class")?;}
  let statics=nn(known(&self.b.controller_life.dictionaries.class(c).static_fields,"Buff class static object+b8")?,"Buff static object")?;
  let offset=match t{n::LOAD=>0x660,n::FLAGS=>0x690,n::COMBOS=>0x698,n::SNAPSHOT=>0x670,
   0x0600fe33=>0xa8,0x0600fe35=>0xb8,0x0600fe37=>0xc8,0x0600fe39=>0xd8,0x0600fe3b=>0xe8,
   0x0600fe31=>0x98,0x0600fe30=>0x90,0x0600fe3c=>0xf0,_=>return Err("unbound original Buff entry".into())};
  let patch=self.b.buff_modifier.patches.get(&(statics,offset)).ok_or("Buff actual static patch cell unproduced")?;
  if known(patch,"independent static patch reference")?.is_some(){Err(format!("Buff method{t:08x} patched dispatch Host pending"))}else{Ok(())}
 }
 fn data(&mut self,d:Handle)->Result<n::Data,String>{self.b.buff_modifier.data.get(&d).cloned().ok_or("actual AttributeModifierData record unproduced".into())}
 fn item(&mut self,d:Handle)->Result<n::Item,String>{self.b.buff_modifier.items.get(&d).cloned().ok_or("actual AttributeModifier record unproduced".into())}
}
impl<S:Sink> MaskHost for Modifier<'_,S>{
 fn enter(&mut self,t:u32)->Result<(),String>{self.entry(t)}
 fn list_count(&mut self,_:Handle,_:bool)->Result<i32,String>{Err("CalcAbnormalMask/Combo actual IList interface Count root/class/vtable/callee Host pending; no Vec/source-list substitution".into())}
 fn list_item(&mut self,_:Handle,_:i32,_:bool)->Result<i32,String>{Err("CalcAbnormalMask/Combo actual IList get_Item dispatch/callee Host pending".into())}
 fn mask_index(&mut self,_:i32,_:bool)->Result<u32,String>{Err("CalcAbnormalMask/Combo actual closed enum MethodInfo argument transport Host pending".into())}
}
impl<S:Sink> Host for Modifier<'_,S>{
 fn data_list(&mut self,d:Handle,i:usize)->Result<Option<Handle>,String>{known(self.data(d)?.lists.get(i).ok_or("invalid modifier list index")?,"AttributeModifierData original mask-list reference")}
 fn write_mask(&mut self,i:usize,v:u64)->Result<(),String>{let t=*[0x0600fe33,0x0600fe35,0x0600fe37,0x0600fe39,0x0600fe3b,0x0600fe31].get(i).ok_or("invalid mask index")?;self.entry(t)?;self.f.modifier.masks[i].write(v);Ok(())}
 fn read_attribute_mask(&mut self)->Result<u64,String>{self.entry(0x0600fe30)?;known(&self.f.modifier.masks[5],"attributeMask+220")}
 fn array(&mut self,k:Buffer)->Result<Option<Handle>,String>{known(&self.f.modifier.arrays[k as usize],"Buff original FP[] field")}
 fn length(&mut self,a:Handle)->Result<u32,String>{self.b.buff_reset_tail.length(a)}
 fn read(&mut self,a:Handle,i:u32)->Result<i64,String>{self.b.buff_reset_tail.value(a,i)}
 fn store(&mut self,a:Handle,i:u32,v:i64)->Result<(),String>{self.b.buff_reset_tail.store(a,i,v)}
 fn fp_class(&mut self)->Result<(),String>{let c=nn(known(&self.b.buff_modifier.fp_class,"FP class global via GOTc65a7e8")?,"FP class before+e0")?;self.class(c)}
 fn integer(&mut self,v:i32)->Result<i64,String>{Ok(crate::fp::Fp::from_int(i64::from(v)).raw())}
 fn single(&mut self,v:f32)->Result<i64,String>{Ok(crate::buff_reset_timing::single(v))}
 fn add(&mut self,a:i64,b:i64)->Result<i64,String>{Ok(a.wrapping_add(b))}
 fn multiply(&mut self,a:i64,b:i64)->Result<i64,String>{Ok(crate::fp::Fp::from_raw(a).mul(crate::fp::Fp::from_raw(b)).raw())}
 fn process_scaler(&mut self,v:i64)->Result<i64,String>{
  self.once(n::SCALER)?;Host::fp_class(self)?;let zero=Host::integer(self,0)?;
  if v>=zero{return Ok(v)}Host::fp_class(self)?;let one=Host::integer(self,1)?;Host::add(self,one,v)
 }
 fn modifiers(&mut self,d:Handle)->Result<Option<Handle>,String>{known(&self.data(d)?.modifiers,"AttributeModifierData modifiers+38")}
 fn modifier(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{known(self.b.buff_modifier.refs.get(&a).and_then(|a|a.values.get(&i)).ok_or("actual modifier[] element cell unproduced")?,"modifier[] reference")}
 fn value(&mut self,i:Handle)->Result<f32,String>{known(&self.item(i)?.value,"AttributeModifier value+18 Single")}
 fn from_blackboard(&mut self,i:Handle)->Result<u8,String>{known(&self.item(i)?.blackboard,"AttributeModifier loadFromBlackboard+1c")}
 fn blackboard(&mut self)->Result<Option<Handle>,String>{self.entry(0x0600fe3c)?;known(&self.f.reset.blackboard,"Buff blackboard+b8")}
 fn attribute(&mut self,i:Handle)->Result<i32,String>{known(&self.item(i)?.attribute,"AttributeModifier attribute+10")}
 fn key(&mut self,_:i32)->Result<Option<Handle>,String>{Err("modifier HGString class/actual closed attribute key645ec90 Host pending".into())}
 fn try_fp(&mut self,b:Handle,k:Option<Handle>,v:&mut i64)->Result<u32,String>{self.b.native_blackboard_try_fp(b,k,v)}
 fn fetch_source(&mut self,i:Handle)->Result<u8,String>{known(&self.item(i)?.source,"AttributeModifier fetchBaseValueFromSource+1d")}
 fn formula(&mut self,i:Handle)->Result<u32,String>{known(&self.item(i)?.formula,"AttributeModifier formula+14")}
 fn lock_source(&mut self)->Result<Option<Reference>,String>{crate::object_ptr::lock_receiver(&mut self.f.source.clone(),&mut crate::object_ptr::Missing)}
 fn unity_null(&mut self,s:Option<Reference>)->Result<u32,String>{
  //  C186-189: retain caller E0, then independent Core.
  self.b.native_unity_class()?;self.b.native_unity_ref_null(s)
 }
 fn attributes(&mut self,_:Reference)->Result<Option<Handle>,String>{Err("modifier Entity.get_attributes266bee0 actual a-owned getter interface pending".into())}
 fn get_value(&mut self,_:Handle,_:i32)->Result<i64,String>{Err("modifier Attributes.GetValue25c0320 actual a-owned value interface pending".into())}
 fn enum_index(&mut self,a:i32)->Result<u32,String>{known(&self.b.buff_modifier.enum_method,"AttributeType closed enum MethodInfo via GOTc64c170")?;Ok(a as u32)}
 fn snapshot(&mut self)->Result<(),String>{n::snapshot(self)}
}
impl<S:Sink> SnapshotHost for Modifier<'_,S>{
 fn lock_source(&mut self)->Result<Option<Reference>,String>{Host::lock_source(self)}
 fn unity_nonnull(&mut self,s:Option<Reference>)->Result<u32,String>{
  //  C44-47: caller E0 and independent Core.
  self.b.native_unity_class()?;self.b.native_unity_ref_nonnull(s)
 }
 fn attributes(&mut self,s:Reference)->Result<Option<Handle>,String>{Host::attributes(self,s)}
 fn take_snapshot(&mut self,_:Option<Handle>)->Result<(),String>{Err("BuffAttribute.TakeSnapshotFromAttributes2880764 actual Buff+c0 storage/Attributes Host pending".into())}
}
impl<S:Sink> Battle<S>{
 pub(crate) fn native_buff_load_modifiers(&mut self,buff:BuffUid,data:Option<Handle>,stack:i32)->Result<(),String>{
  {}
  let f=self.buff_bindings.buff(buff)?;n::run(data,stack,&mut Modifier{b:self,f})
 }
}
