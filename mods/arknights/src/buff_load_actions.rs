//! Buff's actual reference-array writes and shared event reader. A map
//! child result must come from its original method, never a projected Vec.
use crate::buff_binding::{Handle,Known};
use std::collections::BTreeMap;
pub const LOAD:u32=0x0600feee;
pub const RUN:u32=0x0600fee9;
#[derive(Clone,Debug,Default)]pub struct Slot{
    pub value:Known<Option<Handle>>,pub address:Known<u64>,
}
#[derive(Default)]pub struct Array{
    pub length:Known<u32>,pub slots:BTreeMap<u32,Slot>,
}
#[derive(Default)]pub struct Arena{arrays:BTreeMap<Handle,Array>}
impl Arena{
    /// Register original identity/fields only; no allocator, zeroed array,
    /// heap address or length is inferred from a logical handle.
    pub fn fields(&mut self,a:Handle)->&mut Array{self.arrays.entry(a).or_default()}
    pub fn length(&self,a:Handle)->Result<u32,String>{self.arrays.get(&a).and_then(|a|a.length.read()).ok_or("Buff actions actual array length+18 producer Host missing".into())}
    pub fn read(&self,a:Handle,i:u32)->Result<Option<Handle>,String>{self.arrays.get(&a).and_then(|a|a.slots.get(&i)).and_then(|s|s.value.read()).ok_or("Buff actions actual slot+20 producer Host missing".into())}
    pub fn store(&mut self,a:Handle,i:u32,v:Option<Handle>)->Result<(),String>{
        // Caller has already checked the real length. Raw STR overwrites
        // an unobserved former value; it does not initialize the GC address.
        self.arrays.get_mut(&a).ok_or("Buff actions array record missing at store")?.slots.entry(i).or_default().value.write(v);Ok(())
    }
    pub fn address(&self,a:Handle,i:u32)->Result<Known<u64>,String>{self.arrays.get(&a).and_then(|a|a.slots.get(&i)).map(|s|s.address.clone()).ok_or("Buff actions stored slot record missing before barrier".into())}
}
pub trait Reader{
    fn array(&mut self)->Result<Option<Handle>,String>;
    fn length(&mut self,array:Handle)->Result<u32,String>;
    fn read(&mut self,array:Handle,index:u32)->Result<Option<Handle>,String>;
}
///  full824B/ARM25e3238..325c: capture +b0 BEFORE enum bridge
/// 6413268 (exact RET); raw null and unsigned bounds, then reference load.
pub fn event(event:u32,h:&mut impl Reader)->Result<Option<Handle>,String>{
    let a=h.array()?.ok_or("Buff._RunActions null actions array+b0")?;
    if event>=h.length(a)?{return Err("Buff._RunActions actions array bounds".into())}h.read(a,event)
}
pub trait Host:Reader{
    fn enter(&mut self)->Result<(),String>;
    fn store(&mut self,array:Handle,index:u32,value:Option<Handle>)->Result<(),String>;
    fn barrier(&mut self,array:Handle,index:u32)->Result<(),String>;
    fn count(&mut self,map:Handle)->Result<i32,String>;
    /// Native return is X0=enum key, X1=ActionArray reference. Each call is
    /// independent; the first value and the second key are intentionally unused.
    fn pair(&mut self,map:Handle,index:i32)->Result<(u32,Option<Handle>),String>;
    fn action_array(&mut self,wrapper:Handle)->Result<Option<Handle>,String>;
    fn compatible(&mut self,value:Handle,array:Handle)->Result<bool,String>;
}
///  full488B/actions-source.asm L1-122; loaded-C L42-120.
/// Each clear reloads +b0 and its uint32 length, STR BEFORE GC barrier.
/// Null map throws only AFTER all109 clears. Parent entry cannot warm a child.
pub fn load(map:Option<Handle>,h:&mut impl Host)->Result<(),String>{
    h.enter()?;
    for i in 0..109{
        let a=h.array()?.ok_or("Buff._LoadActions null actions array during clear")?;
        if i>=h.length(a)?{return Err("Buff._LoadActions clear array bounds".into())}
        h.store(a,i,None)?;h.barrier(a,i)?;
    }
    let map=map.ok_or("Buff._LoadActions null map after109 clears")?;
    if h.count(map)?<1{return Ok(())}let mut i=0i32;
    loop{
        let a=h.array()?;let(key,_)=h.pair(map,i)?; // enum6413268 RET
        let(_,wrapper)=h.pair(map,i)?;
        let wrapper=wrapper.ok_or("Buff._LoadActions null ActionArray after second get_Item")?;
        let a=a.ok_or("Buff._LoadActions null captured output array after second get_Item")?;
        let value=h.action_array(wrapper)?;
        if let Some(v)=value{if !h.compatible(v,a)?{return Err("Buff._LoadActions array type mismatch before bounds".into())}}
        if key>=h.length(a)?{return Err("Buff._LoadActions map key outside array bounds".into())}
        h.store(a,key,value)?;h.barrier(a,key)?;
        i=i.wrapping_add(1);if i>=h.count(map)?{return Ok(())}
    }
}
