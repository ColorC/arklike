//! BuffContainer construction, distinct from Entity's constructor/birth order.
use crate::{ability_context::Reference,buff_binding::{Handle,Known}};
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Role { Buffs,Overrides,Uids }
pub const ORDER:[Role;3]=[Role::Buffs,Role::Overrides,Role::Uids];
#[derive(Clone,Debug,Default)]
pub struct Fields {
    pub owner:Known<Option<Reference>>,
    pub buffs:Known<Option<Handle>>,pub overrides:Known<Option<Handle>>,pub uids:Known<Option<Handle>>,
}
impl Fields {
    pub fn collection(&self,r:Role)->Known<Option<Handle>>{match r{Role::Buffs=>self.buffs.clone(),Role::Overrides=>self.overrides.clone(),Role::Uids=>self.uids.clone()}}
}
/// Allocations retained across failed constructors; handles never become UID.
#[derive(Clone,Debug,Default)]
pub struct DoubleFields {
    pub forward:Known<Option<crate::collection_ctor::Id>>,pub backward:Known<Option<crate::collection_ctor::Id>>,
    pub live:Known<Option<crate::collection_ctor::Id>>,pub cache:Known<Option<crate::collection_ctor::Id>>,
}
impl DoubleFields {
    pub fn field(&self,p:Part)->Known<Option<crate::collection_ctor::Id>>{match p{Part::ForwardPool=>self.forward.clone(),Part::BackwardPool=>self.backward.clone(),Part::LiveList=>self.live.clone(),Part::CacheList=>self.cache.clone()}}
}
struct Object {role:Role,double:DoubleFields}
#[derive(Default)]
pub struct Arena {objects:Vec<Object>}
impl Arena {
    pub fn allocate(&mut self,r:Role)->Handle{self.objects.push(Object{role:r,double:DoubleFields::default()});Handle::new(self.objects.len()).unwrap()}
    pub fn role(&self,id:Handle)->Result<Role,String>{self.objects.get(id.get()-1).map(|o|o.role).ok_or_else(||"native container collection identity unproduced".into())}
    pub fn double_fields(&self,id:Handle)->Result<DoubleFields,String>{let o=self.objects.get(id.get()-1).ok_or("native sorted list identity unproduced")?;if o.role!=Role::Buffs{return Err("native sorted list receiver type mismatch".into());}Ok(o.double.clone())}
    pub fn len(&self)->usize{self.objects.len()}
}

pub trait Host {
    type Collection:Copy;
    fn metadata(&mut self)->Result<(),String>;
    fn allocate(&mut self,role:Role)->Result<Option<Self::Collection>,String>;
    fn construct(&mut self,role:Role,collection:Self::Collection)->Result<(),String>;
    fn publish(&mut self,role:Role,collection:Self::Collection)->Result<(),String>;
    fn barrier(&mut self,role:Role)->Result<(),String>;
    fn object_ctor(&mut self)->Result<(),String>;
    fn set_owner(&mut self,owner:Option<Reference>)->Result<(),String>;
    fn late_hook(&mut self,owner:Option<Reference>)->Result<(),String>;
}
///  C L37-65 / buff-container-source.asm L1-91, full364B:
/// metadata; allocate/construct/publish/barrier +18,+20,+28; base Object ctor;
/// owner setter; only THEN consult the constructor's patch hook at static+38.
/// Never publishes a failed child or rolls back earlier writes on later error.
pub fn construct<H:Host>(owner:Option<Reference>,h:&mut H)->Result<(),String>{
    h.metadata()?;
    for role in ORDER{
        let collection=h.allocate(role)?.ok_or_else(||format!("BuffContainer.ctor0600ff23 {role:?} allocation null"))?;
        h.construct(role,collection)?;
        h.publish(role,collection)?;
        h.barrier(role)?;
    }
    h.object_ctor()?;h.set_owner(owner)?;h.late_hook(owner)
}

pub trait SetterHost {
    /// True means the actual setter patch handled the whole method.
    fn patch(&mut self,owner:Option<Reference>)->Result<bool,String>;
    fn write(&mut self,owner:Option<Reference>)->Result<(),String>;
    fn barrier(&mut self)->Result<(),String>;
}
///  current132B ASM L155-187/C L37-38: independent EARLY patch;
/// ordinary raw write owner+10 then barrier. It is neither ObjectPtr nor Unity.
pub fn set_owner(owner:Option<Reference>,h:&mut impl SetterHost)->Result<(),String>{
    if h.patch(owner)?{return Ok(());}
    h.write(owner)?;h.barrier()
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Wrapper { Double,Sorted }
pub trait WrapperHost {
    fn metadata(&mut self,kind:Wrapper)->Result<(),String>;
    fn generic_base(&mut self)->Result<(),String>;
    fn late_hook(&mut self,kind:Wrapper)->Result<(),String>;
}
///  full108B L92-118 and full144B L119-154:
/// both patch hooks are late, and the inner hook completes before the outer.
pub fn sorted(h:&mut impl WrapperHost)->Result<(),String>{
    h.metadata(Wrapper::Sorted)?;
    h.metadata(Wrapper::Double)?;h.generic_base()?;h.late_hook(Wrapper::Double)?;
    h.late_hook(Wrapper::Sorted)
}

/// Only the generic base's original constructor control, no empty-list alias.
/// VA87aa404 full592B ASM L188-335: two iterator pools(+28/+30), Object ctor,
/// two lists(+10/+18), then the generic ctor late XLua bridge/session calls.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Part {ForwardPool,BackwardPool,LiveList,CacheList}
pub trait DoubleHost {
    type Object:Copy;
    type Bridge:Copy;
    fn allocate(&mut self,part:Part)->Result<Option<Self::Object>,String>;
    fn construct(&mut self,part:Part,object:Self::Object)->Result<(),String>;
    fn publish(&mut self,part:Part,object:Self::Object)->Result<(),String>;
    fn barrier(&mut self,part:Part)->Result<(),String>;
    fn object_ctor(&mut self)->Result<(),String>;
    /// Generic _c__Hotfix0_ctor bridge at static+18, not an object pool.
    /// Unknown class state is not a known null bridge.
    fn late_patch_bridge(&mut self)->Result<Option<Self::Bridge>,String>;
    fn session_start(&mut self,bridge:Self::Bridge)->Result<(),String>;
    fn input_this(&mut self,bridge:Self::Bridge)->Result<(),String>;
    fn invoke(&mut self,bridge:Self::Bridge,n_ret:i32)->Result<(),String>;
    fn session_end(&mut self,bridge:Self::Bridge)->Result<(),String>;
}
pub fn double<H:DoubleHost>(h:&mut H)->Result<(),String>{
    for part in [Part::ForwardPool,Part::BackwardPool,Part::LiveList,Part::CacheList]{
        if part==Part::LiveList{h.object_ctor()?;}
        let object=h.allocate(part)?.ok_or_else(||format!("DoubleBufferedList.ctor87aa404 {part:?} allocation null"))?;
        h.construct(part,object)?;h.publish(part,object)?;h.barrier(part)?;
    }
    if let Some(bridge)=h.late_patch_bridge()?{h.session_start(bridge)?;h.input_this(bridge)?;h.invoke(bridge,0)?;h.session_end(bridge)?;}
    Ok(())
}

/// Namespace for field records; merely accessing an unproduced record does not
/// allocate a native instance, publish Entity.container or seed null fields.
#[derive(Default)]
pub struct Objects {records:BTreeMap<Handle,Fields>}
impl Objects {
    pub fn fields(&mut self,id:Handle)->Fields{self.records.entry(id).or_default().clone()}
}
