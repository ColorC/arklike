//! The first two Reset field writes and their real shared readers.
//! Logical handles are not runtime addresses, Unity references or instance UIDs.
use crate::{ability_context::Reference,object_ptr::{self,Field,Receiver}};
use std::{cell::Cell,collections::BTreeMap,num::NonZeroUsize,rc::Rc};
pub type Handle=NonZeroUsize;

#[derive(Clone,Debug)]
pub struct Known<T:Copy>(Rc<Cell<Option<T>>>);
impl<T:Copy> Default for Known<T>{fn default()->Self{Self(Rc::new(Cell::new(None)))}}
impl<T:Copy> Known<T>{
    pub fn read(&self)->Option<T>{self.0.get()}
    pub fn write(&self,value:T){self.0.set(Some(value));}
}
#[derive(Clone,Default,Debug)]
pub struct Fields {
    pub data:Known<Option<Handle>>,pub container:Known<Option<Handle>>,
    pub source:Field,pub ability:Field,pub projectile:Field,
    pub actions:Known<Option<Handle>>, // actual Buff+b0; shared Load/RunActions backing.
    pub header:crate::buff_reset_header::Fields,
    pub reset:crate::buff_reset_blackboard::Fields,
    pub tail:crate::buff_reset_tail::Fields,
    pub modifier:crate::buff_modifier::Fields,
}
#[derive(Default)]
pub struct Store {
    buffs:BTreeMap<u32,Fields>,
    // These are producer interfaces for actual Entity/BuffContainer objects.
    // No constructor fills them from an interpreter UID or by_owner list.
    entity_containers:BTreeMap<u32,Known<Option<Handle>>>,
    containers:crate::buff_container::Objects,
}
impl Store {
    pub fn buff(&self,buff:u32)->Result<Fields,String>{self.buffs.get(&buff).cloned().ok_or_else(||
        "Buff.Reset0600fe5e data+78/container+10 field producer Host missing".into())}
    pub fn reset_fields(&mut self,buff:u32)->Fields{self.buffs.entry(buff).or_default().clone()}
    pub fn entity_container(&mut self,entity:u32)->Known<Option<Handle>>{self.entity_containers.entry(entity).or_default().clone()}
    pub fn container_fields(&mut self,container:Handle)->crate::buff_container::Fields{self.containers.fields(container)}
    pub fn container_owner(&mut self,container:Handle)->Known<Option<Reference>>{self.container_fields(container).owner}
}

pub trait ResetHost {
    fn enter(&mut self)->Result<(),String>;
    fn write_data(&mut self,data:Option<Handle>)->Result<(),String>;
    fn data_barrier(&mut self)->Result<(),String>;
    fn write_container(&mut self,container:Option<Handle>)->Result<(),String>;
    fn container_barrier(&mut self)->Result<(),String>;
}
///  loaded-C L93-97: data+78, barrier, container+10, barrier,
/// THEN data null check. The config is a two-word value: template, data.
/// This returns only the non-null data for the next instruction (get_key).
/// It is not a successful Reset or permission to run OnStart.
pub fn reset_binding(data:Option<Handle>,container:Option<Handle>,h:&mut impl ResetHost)->Result<Handle,String>{
    h.enter()?;h.write_data(data)?;h.data_barrier()?;
    h.write_container(container)?;h.container_barrier()?;
    data.ok_or_else(||"Buff.Reset0600fe5e null config.data after binding writes".into())
}

pub trait OwnerHost {
    fn enter(&mut self)->Result<(),String>;
    fn container(&mut self)->Result<Option<Handle>,String>;
    fn enter_container(&mut self,container:Handle)->Result<(),String>;
    fn owner(&mut self,container:Handle)->Result<Option<Reference>,String>;
}
///  on-disk C28-43 / entry-source.asm L1-32: its own entry
/// precedes container/null. full104B / ASM L33-58 has an
/// independent once/static+0 dispatch before raw owner, including null.
/// No World.alive or Unity predicate is added.
pub fn owner(h:&mut impl OwnerHost)->Result<Option<Reference>,String>{
    h.enter()?;
    let container=h.container()?.ok_or("Buff.get_owner0600fe2c null container")?;
    h.enter_container(container)?;h.owner(container)
}
struct SourceField {field:Field,name:&'static str}
impl Receiver for SourceField {
    fn object(&mut self)->Result<Option<Reference>,String>{Ok(self.field.get().ok_or_else(||format!("Buff {} ObjectPtr field producer Host missing (0600fe5e)",self.name))?.object)}
    fn cached_uid(&mut self)->Result<u32,String>{Ok(self.field.get().ok_or_else(||format!("Buff {} ObjectPtr cachedUid field producer Host missing (0600fe5e)",self.name))?.instance as u32)}
}
/// /2e current144B C L40 / ASM L311-382: Lock the actual
/// source+18 / projectile+38 field. Receiver rereads survive Host reentry.
pub fn source(field:Field,projectile:bool,h:&mut impl object_ptr::Host)->Result<Option<Reference>,String>{
    object_ptr::lock_receiver(&mut SourceField{field,name:if projectile{"projectile+38"}else{"source+18"}},h)
}
