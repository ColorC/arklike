//! ListDict<PlayerSide,ObscuredInt>.Equality actual delegate fields and calls.
//! Code values are normalized current81 ELF VAs supplied by the pointer reader;
//! logical object handles never determine a native code or heap address.
use crate::buff_binding::{Handle,Known};
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Code(pub u64);
pub const STATIC_TWO:Code=Code(0x1feb670);
pub const INVOKER_TWO:Code=Code(0x1feb684);
pub const INVOKER_OTHER:Code=Code(0x1feb6cc);
pub const MULTICAST:Code=Code(0x1feb60c);
pub const PLAYER_SIDE_EQUALS:Code=Code(0x95060e4);
#[derive(Clone,Debug,Default)]pub struct Fields{
    pub base_pointer:Known<Option<Code>>,       // +10
    pub method_pointer:Known<Option<Code>>,     // +18
    pub source_target:Known<Option<Handle>>,    // +20
    pub method_info:Known<Option<Handle>>,      // +28
    pub multicast:Known<Code>,                 // +38
    pub target:Known<Option<Handle>>,           // +40
    pub source_target_slot_address:Known<u64>, // actual heap field address, not handle+20
}
#[derive(Clone,Debug,Default)]pub struct Method{
    pub pointer:Known<Option<Code>>, // MethodInfo+8
    pub inflated_pointer:Known<Option<Code>>, // actual MethodInfo+58
    pub flags:Known<u8>,             // +4c, static bit0x10
    pub parameter_count:Known<u8>,   // +52
    pub extra_flags:Known<u8>,       // +53
}
pub(crate) fn known<T:Copy>(f:&Known<T>,name:&str)->Result<T,String>{
    f.read().ok_or_else(||format!("Equality actual {name} producer Host missing"))
}
/// Runtime23ca950 ->23f8c30 full4+20B: flags53 bit1 selects a separate
/// inflated-method resolver236080c; the ordinary branch reads actual +8.
/// Evidence equality-source.asm L57-62. A token never supplies this pointer.
pub fn resolve_method(m:&Method)->Result<Option<Code>,String>{
    if known(&m.extra_flags,"MethodInfo flags+53")?&2!=0{
        return Err("Equality actual inflated-method resolver236080c Host pending".into())
    }
    known(&m.pointer,"MethodInfo function+8")
}
/// Runtime23ca8dc ->23f88d8 full24+16B: complement predicate's low bit.
/// equality-source.asm L63-72. Keep independent from flags53 and param count.
pub fn is_static(m:&Method)->Result<u32,String>{Ok(u32::from(known(&m.flags,"MethodInfo flags+4c")?&0x10!=0))}

pub trait ConstructorHost{
    fn resolve_method(&mut self,method:Option<Handle>)->Result<Option<Code>,String>;
    fn fields(&mut self,delegate:Handle)->Result<Fields,String>;
    fn barrier(&mut self,delegate:Handle,target:Option<Handle>)->Result<(),String>;
    fn parameter_count(&mut self,method:Option<Handle>)->Result<u8,String>;
    fn is_static(&mut self,method:Option<Handle>)->Result<u32,String>;
    fn extra_flags(&mut self,method:Option<Handle>)->Result<u8,String>;
}
/// Common actual89b4988 full212B, equality-source.asm L1-53.
/// Resolving the actual method precedes the first receiver write. The barrier
/// and parameter count precede target=self; instance-null failure preserves
/// that prefix. Fallback rereads both +10 and +20 after the runtime helpers.
/// The unused generated-ctor MethodInfo argument is not an added prerequisite.
pub fn construct(receiver:Option<Handle>,target:Option<Handle>,method:Option<Handle>,h:&mut impl ConstructorHost)->Result<(),String>{
    let pointer=h.resolve_method(method)?;
    let receiver=receiver.ok_or("Equality null constructor receiver at first store")?;
    let d=h.fields(receiver)?;
    d.base_pointer.write(pointer);d.method_info.write(method);d.source_target.write(target);
    h.barrier(receiver,target)?;
    let count=h.parameter_count(method)?;
    d.target.write(Some(receiver));
    let static_result=h.is_static(method)?;
    if static_result&1!=0{
        if h.extra_flags(method)?&0x10!=0{
            d.method_pointer.write(Some(if count==2{INVOKER_TWO}else{INVOKER_OTHER}));
        }else if count==2{d.method_pointer.write(Some(STATIC_TWO));}
        else{fallback(receiver,h)?;}
    }else{
        if target.is_none(){return Err("Equality instance-null target: original argument exception at89b4a44; managed exception Host pending".into())}
        fallback(receiver,h)?;
    }
    d.multicast.write(MULTICAST);Ok(())
}
fn fallback(receiver:Handle,h:&mut impl ConstructorHost)->Result<(),String>{
    let d=h.fields(receiver)?;let pointer=known(&d.base_pointer,"delegate function+10")?;
    let target=known(&d.source_target,"delegate source target+20")?;
    d.method_pointer.write(pointer);d.target.write(target);Ok(())
}
pub trait InvokeHost{
    fn base_pointer(&mut self,target:Option<Handle>)->Result<Option<Code>,String>;
    fn static_call(&mut self,code:Option<Code>,left:i32,right:i32,method:Option<Handle>)->Result<u32,String>;
}
/// Actual static-two driver1feb670 full20B, equality-source.asm L73-77:
/// read invokeTarget+10; shift W1/W2 into W0/W1; forward X3 as MethodInfo.
pub fn invoke_static_two(target:Option<Handle>,left:i32,right:i32,method:Option<Handle>,h:&mut impl InvokeHost)->Result<u32,String>{
    let pointer=h.base_pointer(target)?;h.static_call(pointer,left,right,method)
}
/// Common PlayerSideEquality.Equals actual95060e4 full12B,
/// equality-source.asm L54-56. This leaf ignores its MethodInfo argument.
pub fn player_side_equals(left:i32,right:i32)->u32{u32::from(left==right)}

#[derive(Default)]pub struct WriteBarrier{
    pub enabled:Known<u32>, // actual global cecad98; unknown is not disabled
    pub cards:BTreeMap<u32,Known<u64>>,
}
impl WriteBarrier{
    /// 23ca80c B23727a0; saved stable23727a0 B241eeac; actual241eeac full72B.
    /// equality-source.asm L142-161: nonzero flag, UBFX bits18..32, LSLV's
    /// masked six-bit shift, atomic OR into table cf144e0[index]. The arena is
    /// single-threaded (Rc<Cell>), so this read/write has no intervening writer.
    /// Unknown card words are not allocated as zero; X1 target is unused.
    pub fn apply(&mut self,slot:&Known<u64>)->Result<(),String>{
        if known(&self.enabled,"write barrier global+cecad98")?==0{return Ok(())}
        let address=known(slot,"write barrier actual field address")?;
        let index=((address>>18)&0x7fff) as u32;
        let bit=1u64<<((address>>12)&63);
        let word=self.cards.get(&index).ok_or("Equality actual GC card word producer Host missing")?;
        let old=known(word,"GC card word")?;word.write(old|bit);Ok(())
    }
}
