//! Current81 Common.dll FP methods. Each method owns its metadata byte;
//! constants are reads from actual static storage, not mathematical defaults.
use crate::buff_binding::{Handle,Known};
use std::collections::BTreeMap;
pub const ROUND_INT:u32=0x0600027c;pub const ROUND:u32=0x060002f9;
pub const AS_INT:u32=0x06000324;pub const ABS:u32=0x060002f5;pub const TS_ABS:u32=0x0600034b;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Class{FP,Math,TS}
#[derive(Default)]pub struct Arena{
    // Common.dll namespace, independent from rule engine Buff/Timer bytes.
    pub once:BTreeMap<u32,Known<u8>>,pub math:Known<Option<Handle>>,pub ts:Known<Option<Handle>>,
    pub values:BTreeMap<(Handle,u32),Known<i64>>,
}
pub trait Host{
    fn once(&mut self,token:u32)->Result<u8,String>;
    fn metadata(&mut self,slot:usize)->Result<(),String>;
    fn publish_once(&mut self,token:u32)->Result<(),String>;
    fn root(&mut self,class:Class)->Result<Option<Handle>,String>;
    fn initialized(&mut self,class:Handle)->Result<i32,String>;
    fn initialize(&mut self,class:Handle)->Result<(),String>;
    fn statics(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn value(&mut self,statics:Handle,offset:u32)->Result<i64,String>;
}
pub fn enter(t:u32,h:&mut impl Host)->Result<(),String>{
    if ![ROUND_INT,ROUND,AS_INT,ABS,TS_ABS].contains(&t){return Err("unbound Common FP method".into())}
    if h.once(t)?&1==0{h.metadata(0xc65a7e8)?;h.publish_once(t)?;}Ok(())
}
pub fn check(c:Option<Handle>,h:&mut impl Host)->Result<(),String>{
    let c=c.ok_or("original FP dependency null class at E0")?;
    if h.initialized(c)?==0{h.initialize(c)?;}Ok(())
}
pub fn class(k:Class,h:&mut impl Host)->Result<(),String>{let c=h.root(k)?;check(c,h)}
fn constant(offset:u32,h:&mut impl Host)->Result<i64,String>{
    let mut c=h.root(Class::FP)?.ok_or("FP null class before static constant E0")?;
    if h.initialized(c)?==0{h.initialize(c)?;c=h.root(Class::FP)?.ok_or("FP fresh class null after initializer")?;}
    let s=h.statics(c)?.ok_or("FP original static storage+b8 null")?;h.value(s,offset)
}
/// Common full156B/ARM9512b54..bf0: initial class even below
/// half; ties depend on raw bit32. Only the up branch rereads class/ONE+20.
pub fn round(v:i64,h:&mut impl Host)->Result<i64,String>{
    enter(ROUND,h)?;class(Class::FP,h)?;let fraction=v as u32;let mut r=v&!0xffff_ffffi64;
    if fraction>=0x8000_0000 && (fraction!=0x8000_0000 || v&(1i64<<32)!=0){r=r.wrapping_add(constant(0x20,h)?);}Ok(r)
}
/// Common full88B/ARM9511f1c..30: class root, THEN receiver raw
/// load, THEN E0/init. Captured raw survives initializer reentry; no f64 cast.
pub fn as_int(read:&mut impl FnMut()->Result<i64,String>,h:&mut impl Host)->Result<i32,String>{
    enter(AS_INT,h)?;let c=h.root(Class::FP)?;let raw=read()?;check(c,h)?;Ok(((raw as u64)>>32)as u32 as i32)
}
/// Common current120B/ARM950ef40..fb8, current G3F81 C L27-46:
/// own metadata/class, independent Round, store local, independent AsInt.
pub fn round_to_int(v:i64,h:&mut impl Host)->Result<i32,String>{
    enter(ROUND_INT,h)?;class(Class::FP,h)?;let r=round(v,h)?;as_int(&mut ||Ok(r),h)
}
/// Common full116B/ARM9512a60..ad4: metadata always; normal
/// CNEG needs no class. MIN reads actual static MaxValue+10 after fresh init.
pub fn abs(v:i64,h:&mut impl Host)->Result<i64,String>{
    enter(ABS,h)?;if v==i64::MIN{constant(0x10,h)}else{Ok(if v<0{-v}else{v})}
}
/// Common full84B/ARM9515994..59e8: own once/FP class then
/// tail call independent FP.Abs. Caller TSMath class is a separate obligation.
pub fn ts_abs(v:i64,h:&mut impl Host)->Result<i64,String>{enter(TS_ABS,h)?;class(Class::FP,h)?;abs(v,h)}
