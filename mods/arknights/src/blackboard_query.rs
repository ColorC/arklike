//! Current81 non-null Blackboard numeric queries and exact DataPair list reads.
//! Actual object cells are independent from JSON/asset/legacy BB transports.
use crate::buff_binding::{Handle,Known};
use std::collections::BTreeMap;
pub const TRY_FP:u32=0x0600786f;
pub const DEFAULT_FP:u32=0x06007877;
pub const NUMBER:u32=0x06007885;
pub const TRY_INT:u32=0x06007870;
pub const DEFAULT_INT:u32=0x06007879;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Head{pub key:Option<Handle>,pub number:u32,pub padding:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Pair{pub head:Head,pub text:Option<Handle>}
#[derive(Clone,Debug,Default)]
pub struct PairFields{
    pub key:Known<Option<Handle>>,pub number:Known<u32>,pub padding:Known<u32>,pub text:Known<Option<Handle>>,
}
#[derive(Default)]
pub struct Array{pub length:Known<u32>,pub slots:BTreeMap<i32,PairFields>}
#[derive(Default)]
pub struct Arena{
    pub once:BTreeMap<u32,Known<u8>>,pub blackboard_class:Known<Option<Handle>>,
    pub patches:BTreeMap<(Handle,u32),Known<Option<Handle>>>,
    pub get_method:Known<Option<Handle>>,pub arrays:BTreeMap<Handle,Array>,
    pub compare_once:Known<u8>, // mscorlib, separate image/once cell
    pub floor_once:Known<u8>,pub math_class:Known<Option<Handle>>,
    pub floating:crate::native_floor_int::Fields,
}
impl Arena{
    /// Registration does not allocate or zero a native array or any of its cells.
    pub fn array(&mut self,a:Handle)->&mut Array{self.arrays.entry(a).or_default()}
}
pub fn metadata_slots(t:u32)->Result<&'static [usize],String>{match t{
    TRY_FP=>Ok(&[0xc6bd430,0xc65a7e8]),DEFAULT_FP|TRY_INT|DEFAULT_INT=>Ok(&[0xc6bd430]),
    NUMBER=>Ok(&[0xc6bd430,0xc628350,0xc6ca1e0]),
    _=>Err(format!("unbound Blackboard method{t:08x}")),
}}
pub trait EntryHost{
    fn once(&mut self,t:u32)->Result<u8,String>;
    fn metadata(&mut self,slot:usize)->Result<(),String>;
    fn publish_once(&mut self,t:u32)->Result<(),String>;
    fn statics(&mut self)->Result<Option<Handle>,String>;
    fn patch(&mut self,statics:Handle,offset:u32)->Result<Option<Handle>,String>;
}
///  ARM41f65ac..5fc / C29-36 / C34-43:
/// distinct bit0 once, ordered metadata then publication; static patch loads
/// have no Blackboard E0/ClassInit call. Parent ordinary never supplies entry.
pub fn entry(t:u32,h:&mut impl EntryHost)->Result<(),String>{
    let slots=metadata_slots(t)?;
    if h.once(t)?&1==0{for &s in slots{h.metadata(s)?;}h.publish_once(t)?;}
    let statics=h.statics()?.ok_or("Blackboard original static storage+b8 null")?;
    let offset=match t{TRY_FP=>0xb0,DEFAULT_FP=>0xf0,NUMBER=>0x160,TRY_INT=>0xb8,DEFAULT_INT=>0x100,_=>unreachable!()};
    if h.patch(statics,offset)?.is_some(){return Err(format!("Blackboard method{t:08x} independent patch execution Host pending"));}
    Ok(())
}
pub trait ListHost{
    fn size(&mut self,board:Handle)->Result<i32,String>;
    fn items(&mut self,board:Handle)->Result<Option<Handle>,String>;
    fn length(&mut self,array:Handle)->Result<u32,String>;
    fn tail(&mut self,array:Handle,index:i32)->Result<Option<Handle>,String>;
    fn head(&mut self,array:Handle,index:i32)->Result<Head,String>;
}
/// mscorlib closed125098/classinst6967, exact7420e54..ebc/104B:
/// unsigned size/index BEFORE items; then array null/unsigned length; load
/// tail8 then head16. MethodInfo is passed unchanged but not read by this body.
pub fn list_get(board:Handle,index:i32,_method:Option<Handle>,h:&mut impl ListHost)->Result<Pair,String>{
    if (h.size(board)? as u32)<=index as u32{return Err("DataPair List.get_Item unsigned index/size out of range".into())}
    let a=h.items(board)?.ok_or("DataPair List.get_Item null items+10")?;
    if h.length(a)?<=index as u32{return Err("DataPair List.get_Item array index out of range".into())}
    let text=h.tail(a,index)?;let head=h.head(a,index)?;Ok(Pair{head,text})
}
pub trait Host:EntryHost+ListHost{
    fn string_empty(&mut self,s:Option<Handle>)->Result<u32,String>;
    fn get_method(&mut self)->Result<Option<Handle>,String>;
    fn compare(&mut self,left:Option<Handle>,right:Option<Handle>,ignore_case:u8)->Result<i32,String>;
    fn fp_class(&mut self)->Result<(),String>;
    fn single(&mut self,bits:u32)->Result<i64,String>;
}
pub trait CompareHost:EntryHost{
    fn compare_once(&mut self)->Result<u8,String>;
    fn publish_compare_once(&mut self)->Result<(),String>;
    fn distinct_compare(&mut self,left:Handle,right:Handle,comparison:u32)->Result<i32,String>;
}
/// mscorlib full8B masks to0/1 then enters full648B.
/// 08b9035c..390 metadata precedes 394..46c identity/null returns. Since
/// this wrapper proves comparison<=1, those branches cannot reach the
/// invalid-enum throw. Distinct non-null strings alone need literal09c4103f.
pub fn compare_bool(left:Option<Handle>,right:Option<Handle>,ignore_case:u8,h:&mut impl CompareHost)->Result<i32,String>{
    let comparison=u32::from(ignore_case&1);
    if h.compare_once()?&1==0{
        h.metadata(0xc6f7f18)?;h.metadata(0xc6ceec8)?;h.publish_compare_once()?;
    }
    if left==right{return Ok(0)}
    let Some(left)=left else{return Ok(-1)};
    let Some(right)=right else{return Ok(1)};
    h.distinct_compare(left,right,comparison)
}
fn pair(b:Handle,i:i32,h:&mut impl Host)->Result<Pair,String>{let m=h.get_method()?;list_get(b,i,m,h)}
///  C44-62 / ARM41f5f80..6044: three distinct get_Item calls
/// on a numeric hit, two on a same-key string, one on a nonmatching key.
/// The loop's fresh size load precedes W index increment; false writes +0.
pub fn number(board:Handle,key:Option<Handle>,out:&mut u32,h:&mut impl Host)->Result<u32,String>{
    entry(NUMBER,h)?;
    if h.string_empty(key)?&1==0 && h.size(board)?>0{
        let mut i=0i32;
        loop{
            let p=pair(board,i,h)?;
            if h.compare(p.head.key,key,1)?==0{
                let p=pair(board,i,h)?;
                if h.string_empty(p.text)?&1!=0{
                    let p=pair(board,i,h)?;*out=p.head.number;return Ok(1)
                }
            }
            let count=h.size(board)?;i=i.wrapping_add(1);
            if i>=count{break}
        }
    }
    *out=0;Ok(0)
}
///  exact220B/ARM41f65ec..6660. Ordinary _TryGetNumber failure
/// still converts its zero Single and writes the actual FP out. Capture bits
/// BEFORE FP class callbacks. Never pre-read/initialize the caller's out field.
pub fn try_fp(board:Handle,key:Option<Handle>,h:&mut impl Host,
    write:&mut impl FnMut(i64)->Result<(),String>)->Result<u32,String>{
    entry(TRY_FP,h)?;
    let mut bits=0u32;let found=number(board,key,&mut bits,h)?;
    h.fp_class()?;let raw=h.single(bits)?;write(raw)?;Ok(found&1)
}
///  C37-43/ARM41f6af0..b08: own entry, zero local, independent
/// TryGetFP entry; default only on false. showWarning is unused ordinarily.
pub fn fp_default(board:Handle,key:Option<Handle>,default:i64,_warning:u8,h:&mut impl Host)->Result<i64,String>{
    entry(DEFAULT_FP,h)?;let mut value=0;
    let found=try_fp(board,key,h,&mut |v|{value=v;Ok(())})?;
    Ok(if found&1!=0{value}else{default})
}
pub trait IntHost:Host{
    fn floor_once(&mut self)->Result<u8,String>;
    fn publish_floor_once(&mut self)->Result<(),String>;
    fn math_class(&mut self)->Result<(),String>;
    fn floor_i32(&mut self,bits:u32)->Result<i32,String>;
}
///  full264B/ARM41f66bc..6774. Failure writes0 without touching
/// System.Math/FP. Success first reads the inline byte, then captures Single
/// before metadata/class callbacks. This byte tests !=0, unlike own bit0 once.
pub fn try_int(board:Handle,key:Option<Handle>,h:&mut impl IntHost,
    write:&mut impl FnMut(i32)->Result<(),String>)->Result<u32,String>{
    entry(TRY_INT,h)?;let mut bits=0;
    if number(board,key,&mut bits,h)?&1==0{write(0)?;return Ok(0)}
    let once=h.floor_once()?;let captured=bits;
    if once==0{h.metadata(0xc649c08)?;h.publish_floor_once()?;}
    h.math_class()?;let value=h.floor_i32(captured)?;write(value)?;Ok(1)
}
///  C28-44/ARM41f6c1c..c64: own patch100, zero local, independent
/// TryGetInt, original default only on false; ordinary showWarning is unused.
pub fn int_default(board:Handle,key:Option<Handle>,default:i32,_warning:u8,h:&mut impl IntHost)->Result<i32,String>{
    entry(DEFAULT_INT,h)?;let mut value=0;
    let found=try_int(board,key,h,&mut |v|{value=v;Ok(())})?;
    Ok(if found&1!=0{value}else{default})
}
