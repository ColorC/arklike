//! Shared current81 ObjectPtr control flow. Runtime dependencies remain fallible.
use crate::ability_context::{Pointer,Reference};
use std::{cell::Cell,rc::Rc};

///  ASM L619-625 (object-ptr-source.asm): stable logical owner+50
/// field, not a cached copy or a native address.
/// Clones refer to the same field so callbacks/class init can change what
/// later LDRs observe. None is unproduced, distinct from a known null value.
#[derive(Clone,Debug,Default)]
pub struct Field(Rc<Cell<Option<Pointer>>>);
impl Field {
    pub fn get(&self)->Option<Pointer>{self.0.get()}
    pub fn publish(&self,p:Pointer){self.0.set(Some(p));}
    pub fn unproduce(&self){self.0.set(None);}
}
pub trait Receiver {
    fn object(&mut self)->Result<Option<Reference>,String>;
    fn cached_uid(&mut self)->Result<u32,String>;
}
impl Receiver for Field {
    fn object(&mut self)->Result<Option<Reference>,String>{Ok(self.get().ok_or("Ability owner+50 ObjectPtr field producer Host missing (0600f655)")?.object)}
    fn cached_uid(&mut self)->Result<u32,String>{Ok(self.get().ok_or("Ability owner+58 cachedUid field producer Host missing (0600f655)")?.instance as u32)}
}
struct ValueReceiver(Pointer);
impl Receiver for ValueReceiver {
    fn object(&mut self)->Result<Option<Reference>,String>{Ok(self.0.object)}
    fn cached_uid(&mut self)->Result<u32,String>{Ok(self.0.instance as u32)}
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Prepare { ImplicitClass, LockClass, WrapRgctx }

pub trait Host {
    /// Each wrapper's original generic class/rgctx request, not permission
    /// to inherit an ordinary or initialized state from its caller.
    fn prepare(&mut self,method:Prepare)->Result<(),String>;
    /// Actual runtime class dispatch (+11c fast table / interface fallback)
    /// and the selected getter, including that getter's own patch boundary.
    /// A World UID, alive flag or a guessed seed cannot supply this value.
    fn instance_uid(&mut self,object:Reference)->Result<u32,String>;
    /// ObjectExtensions has a real cctor (Common, reflection field).
    fn object_extensions_class(&mut self)->Result<(),String>;
    fn is_unity_object(&mut self,object:Reference)->Result<bool,String>;
    fn unity_class(&mut self)->Result<(),String>;
    /// The independent op_Equality/CompareBaseObjects chain.
    fn unity_equal_null(&mut self,object:Option<Reference>)->Result<bool,String>;
}

/// Common ASM L439-504 / ARM94fdee4..94fdfbc: actual null
/// returns true, non-Unity returns false. The second type/cast query and
/// Unity class initialization occur only after the first successful test.
pub fn destroyed_or_null(object:Option<Reference>,h:&mut impl Host)->Result<bool,String>{
    let Some(object)=object else{return Ok(true);};
    if !h.is_unity_object(object)?{return Ok(false);}
    h.unity_class()?;
    let cast=if h.is_unity_object(object)?{Some(object)}else{None};
    h.unity_equal_null(cast)
}

///  ASM L1-253, shared VA7af7f4c/ARM7af7f84..7af8068. First validate
/// the live instance UID; then publish obj; only finally write cachedUid.
/// Errors preserve writes already made to this exact output value.
pub fn construct(out:&mut Pointer,object:Option<Reference>,h:&mut impl Host)->Result<(),String>{
    if let Some(object)=object {
        if h.instance_uid(object)? != 0 {
            out.object=Some(object);
            h.object_extensions_class()?;
            let uid=if destroyed_or_null(Some(object),h)?{0}else{h.instance_uid(object)?};
            out.instance=uid as i32;
            return Ok(());
        }
    }
    out.object=None;out.instance=0;Ok(())
}

///  ASM L254-387, VA7af7d34/ARM7af7d6c..7af7f44: initialization
/// precedes even the null test; compare the current raw UInt32 UID.
pub fn is_valid(pointer:Pointer,h:&mut impl Host)->Result<bool,String>{
    is_valid_receiver(&mut ValueReceiver(pointer),h)
}
pub fn is_valid_receiver(r:&mut impl Receiver,h:&mut impl Host)->Result<bool,String>{
    h.object_extensions_class()?;
    if destroyed_or_null(r.object()?,h)?{return Ok(false);}
    // 7af7d98 rereads obj AFTER IsDestroyedOrNull; 7af7f2c reads the
    // cached UID AFTER the independent getter. Reentry can change either.
    let object=r.object()?.ok_or("ObjectPtr.get_isValid null after destruction check")?;
    let uid=h.instance_uid(object)?;
    Ok(uid == r.cached_uid()?)
}

///  ASM L403-418, materialized VA7af858c full64B: zero local, prepare generic
/// class, construct local, return both words. Caller field is not this local.
pub fn from_object(object:Option<Reference>,h:&mut impl Host)->Result<Pointer,String>{
    let mut out=Pointer{object:None,instance:0};
    h.prepare(Prepare::ImplicitClass)?;
    construct(&mut out,object,h)?;Ok(out)
}

///  ASM L419-438, materialized VA64b8ccc full80B: resolve method rgctx before
/// constructing its separate zero local. ContextPtrStack.Push calls Wrap,
/// whereas Ability.DoSetData calls op_Implicit above.
pub fn wrap(object:Option<Reference>,h:&mut impl Host)->Result<Pointer,String>{
    h.prepare(Prepare::WrapRgctx)?;
    let mut out=Pointer{object:None,instance:0};construct(&mut out,object,h)?;Ok(out)
}

///  ASM L388-402, Lock, NOT op_Explicit: actual MethodSpec at GOT c732d58
/// resolves to shared VA7af8340. ARM7af8340..7af8378 prepares its generic
/// class, validates, and returns obj only on success.
pub fn lock(pointer:Pointer,h:&mut impl Host)->Result<Option<Reference>,String>{
    lock_receiver(&mut ValueReceiver(pointer),h)
}
pub fn lock_receiver(r:&mut impl Receiver,h:&mut impl Host)->Result<Option<Reference>,String>{
    h.prepare(Prepare::LockClass)?;
    // 7af8368 rereads obj once more AFTER successful validation.
    if is_valid_receiver(r,h)?{r.object()}else{Ok(None)}
}

/// Production boundary while native object/class initialization producers
/// are absent. No successful default for non-null objects or class init.
pub struct Missing;
impl Host for Missing {
    fn prepare(&mut self,method:Prepare)->Result<(),String>{Err(format!(
        "ObjectPtr {method:?} native generic class/rgctx Host missing (06005984/87/89); instanceID/Unity fields cannot come from UID"))}
    fn instance_uid(&mut self,_:Reference)->Result<u32,String>{Err(
        "ObjectPtr native instanceUid runtime type/getter/field producer Host missing (BObject0600fdf6/Ability0600f629)".into())}
    fn object_extensions_class(&mut self)->Result<(),String>{Err("ObjectPtr ObjectExtensions.cctor reflection Host missing (Common060000cf)".into())}
    fn is_unity_object(&mut self,_:Reference)->Result<bool,String>{Err("ObjectPtr actual Unity type coverage Host missing (Common060000c9)".into())}
    fn unity_class(&mut self)->Result<(),String>{Err("ObjectPtr UnityEngine.Object class initialization Host missing".into())}
    fn unity_equal_null(&mut self,_:Option<Reference>)->Result<bool,String>{Err("ObjectPtr UnityEngine.Object.op_Equality Host missing (Core06000a80)".into())}
}
