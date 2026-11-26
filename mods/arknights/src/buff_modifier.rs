//! Current81 Buff modifier production, exact1496B, not the1140B C header.
//! Actual fields/arrays and each child entry remain independently fallible.
use crate::{ability_context::Reference,buff_binding::{Handle,Known}};
use std::collections::BTreeMap;
pub const LOAD:u32=0x0600feea;pub const FLAGS:u32=0x0600fef0;pub const COMBOS:u32=0x0600fef1;
pub const SNAPSHOT:u32=0x0600feec;pub const SCALER:u32=0x06006d84;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]#[repr(usize)]pub enum Buffer{Scalers,FinalAdd,Add,FinalScale}
impl Buffer{pub fn offset(self)->u32{match self{Self::Scalers=>0x50,Self::FinalAdd=>0x58,Self::Add=>0x48,Self::FinalScale=>0x60}}}
#[derive(Clone,Debug,Default)]pub struct Fields{pub arrays:[Known<Option<Handle>>;4],pub masks:[Known<u64>;6]}
// masks0..4 are228/230/238/240/248, masks5 is attributeMask220.
#[derive(Clone,Debug,Default)]pub struct Data{pub lists:[Known<Option<Handle>>;5],pub modifiers:Known<Option<Handle>>}
#[derive(Clone,Debug,Default)]pub struct Item{pub attribute:Known<i32>,pub formula:Known<u32>,pub value:Known<f32>,pub blackboard:Known<u8>,pub source:Known<u8>}
#[derive(Default)]pub struct Refs{pub values:BTreeMap<u32,Known<Option<Handle>>>}
#[derive(Default)]pub struct Arena{
 pub data:BTreeMap<Handle,Data>,pub items:BTreeMap<Handle,Item>,pub refs:BTreeMap<Handle,Refs>,
 // Shared original Buff/Timer entry namespace: raw once bytes and actual
 // class/static cells. Modifier/owner/timing adapters use these same cells.
 pub once:BTreeMap<u32,Known<u8>>,pub buff_class:Known<Option<Handle>>,pub container_class:Known<Option<Handle>>,pub fp_class:Known<Option<Handle>>,
 pub data_class:Known<Option<Handle>>, // BuffData GOTc6d2b08, not Buff class.
 pub fp:crate::native_fp::Arena,pub priority_keys_method:Known<Option<Handle>>, // cb24320, exact String spec277547.
 pub patches:BTreeMap<(Handle,u32),Known<Option<Handle>>>,pub enum_method:Known<Option<Handle>>,
}
impl Arena{pub fn data_fields(&mut self,id:Handle)->Data{self.data.entry(id).or_default().clone()}pub fn item(&mut self,id:Handle)->Item{self.items.entry(id).or_default().clone()}}
pub trait MaskHost{
 fn enter(&mut self,token:u32)->Result<(),String>;
 fn list_count(&mut self,list:Handle,combo:bool)->Result<i32,String>;
 fn list_item(&mut self,list:Handle,index:i32,combo:bool)->Result<i32,String>;
 fn mask_index(&mut self,value:i32,combo:bool)->Result<u32,String>;
}
/// /f1 full516B each: own entry even for null, fresh signed Count
/// before each get, original enum bridge RET then LSL X masks low6 bits.
pub fn mask(list:Option<Handle>,combo:bool,h:&mut impl MaskHost)->Result<u64,String>{
 h.enter(if combo{COMBOS}else{FLAGS})?;let Some(list)=list else{return Ok(0)};let mut i=0i32;let mut result=0;
 loop{if i>=h.list_count(list,combo)?{return Ok(result)}let v=h.list_item(list,i,combo)?;let bit=h.mask_index(v,combo)?;result|=1u64.wrapping_shl(bit);i=i.wrapping_add(1);}
}
pub trait Host:MaskHost{
 fn data_list(&mut self,data:Handle,index:usize)->Result<Option<Handle>,String>;
 fn write_mask(&mut self,index:usize,value:u64)->Result<(),String>;
 fn read_attribute_mask(&mut self)->Result<u64,String>;
 fn array(&mut self,kind:Buffer)->Result<Option<Handle>,String>;
 fn length(&mut self,array:Handle)->Result<u32,String>;
 fn read(&mut self,array:Handle,index:u32)->Result<i64,String>;
 fn store(&mut self,array:Handle,index:u32,value:i64)->Result<(),String>;
 fn fp_class(&mut self)->Result<(),String>;
 fn integer(&mut self,value:i32)->Result<i64,String>;
 fn single(&mut self,value:f32)->Result<i64,String>;
 fn add(&mut self,a:i64,b:i64)->Result<i64,String>;
 fn multiply(&mut self,a:i64,b:i64)->Result<i64,String>;
 fn process_scaler(&mut self,value:i64)->Result<i64,String>;
 fn modifiers(&mut self,data:Handle)->Result<Option<Handle>,String>;
 fn modifier(&mut self,array:Handle,index:u32)->Result<Option<Handle>,String>;
 fn value(&mut self,item:Handle)->Result<f32,String>;
 fn from_blackboard(&mut self,item:Handle)->Result<u8,String>;
 fn blackboard(&mut self)->Result<Option<Handle>,String>;
 fn attribute(&mut self,item:Handle)->Result<i32,String>;
 fn key(&mut self,attribute:i32)->Result<Option<Handle>,String>;
 fn try_fp(&mut self,board:Handle,key:Option<Handle>,out:&mut i64)->Result<u32,String>;
 fn fetch_source(&mut self,item:Handle)->Result<u8,String>;
 fn formula(&mut self,item:Handle)->Result<u32,String>;
 fn lock_source(&mut self)->Result<Option<Reference>,String>;
 fn unity_null(&mut self,source:Option<Reference>)->Result<u32,String>;
 fn attributes(&mut self,source:Reference)->Result<Option<Handle>,String>;
 fn get_value(&mut self,attributes:Handle,attribute:i32)->Result<i64,String>;
 fn enum_index(&mut self,attribute:i32)->Result<u32,String>;
 fn snapshot(&mut self)->Result<(),String>;
}
fn nn(v:Option<Handle>,s:&str)->Result<Handle,String>{v.ok_or_else(||format!("Buff modifier null {s}"))}
fn bounds(a:Option<Handle>,i:u32,h:&mut impl Host)->Result<Handle,String>{let a=nn(a,"FP array after conversion/index")?;if i>=h.length(a)?{return Err("Buff modifier FP array bounds".into())}Ok(a)}
/// 25deffc..25df0b0:38 iterations, order50/58/48/60, capture each array
/// before conversion; FP class checked only before first zero in each round.
pub fn clear_buffers(h:&mut impl Host)->Result<(),String>{
 for i in 0..38{for kind in [Buffer::Scalers,Buffer::FinalAdd,Buffer::Add,Buffer::FinalScale]{
  let a=h.array(kind)?;if kind==Buffer::Scalers{h.fp_class()?;}
  let v=if kind==Buffer::FinalScale{h.single(1.0)?}else{h.integer(0)?};
  let a=bounds(a,i,h)?;h.store(a,i,v)?;
 }}Ok(())
}
fn accumulate(a:Option<Handle>,item:Handle,value:i64,h:&mut impl Host)->Result<(),String>{
 let attr=h.attribute(item)?;let i=h.enum_index(attr)?;let a=bounds(a,i,h)?;
 let old=h.read(a,i)?;h.fp_class()?;let v=h.add(old,value)?;h.store(a,i,v)
}
/// 1496B, buff-modifier-source.asm. Loaded table99df7fc=00/2c/37/40
/// and99df800=23/00/3c/02 select these exact basic blocks. Unknown formula
/// >3 still performs fetch-source dependencies then marks the attribute dirty.
pub fn run(data:Option<Handle>,stack:i32,h:&mut impl Host)->Result<(),String>{
 h.enter(LOAD)?;let data=nn(data,"AttributeModifierData")?;
 for i in 0..5{let list=h.data_list(data,i)?;let m=mask(list,i>=3,h)?;h.write_mask(i,m)?;}
 h.write_mask(5,0)?;clear_buffers(h)?;
 let Some(mut array)=h.modifiers(data)? else{return h.snapshot()};let mut index=0u64;
 loop{
  let n=h.length(array)?;let i=index as u32;
  if i as i32>=n as i32{break}
  if i>=n{return Err("Buff modifier reference array bounds".into())}
  let item=nn(h.modifier(array,i)?,"AttributeModifier element")?;
  let v=h.value(item)?;h.fp_class()?;let mut value=h.single(v)?;
  if h.from_blackboard(item)?!=0{
   let board=h.blackboard()?;let attr=h.attribute(item)?;let key=h.key(attr)?;
   let board=nn(board,"blackboard after key conversion")?;
   let found=h.try_fp(board,key,&mut value)?;
   if found&1==0{let v=h.value(item)?;h.fp_class()?;value=h.single(v)?;}
  }
  h.fp_class()?;let count=h.integer(stack)?;value=h.multiply(value,count)?;
  let fetch=h.fetch_source(item)?;let formula=h.formula(item)?;
  if fetch!=0{
   let source=h.lock_source()?;
   if h.unity_null(source)?&1!=0{
    index=index.wrapping_add(1);array=nn(h.modifiers(data)?,"fresh modifier array after skipped source")?;continue
   }
   let source=source.ok_or("Buff modifier raw null source after Unity false")?;
   let attrs=nn(h.attributes(source)?,"source Attributes")?;
   let attr=h.attribute(item)?;let source_value=h.get_value(attrs,attr)?;
   if formula<=3{
    value=match formula{
     0|2=>{h.fp_class()?;h.add(source_value,value)?},
     1=>{h.fp_class()?;h.multiply(source_value,value)?},
     3=>{let scale=h.process_scaler(value)?;h.fp_class()?;h.multiply(source_value,scale)?},_=>unreachable!()
    };
    let kind=if formula<2{Buffer::Scalers}else{Buffer::FinalAdd};let a=h.array(kind)?;accumulate(a,item,value,h)?;
   }
  }else if formula<=3{
   if formula==3{
    // 25df2c4..320: attribute then captured array BEFORE enum conversion;
    // old element BEFORE ProcessFinalScaler and fresh FP class callbacks.
    let attr=h.attribute(item)?;let a=h.array(Buffer::FinalScale)?;let i=h.enum_index(attr)?;
    let a=bounds(a,i,h)?;let old=h.read(a,i)?;let scale=h.process_scaler(value)?;
    h.fp_class()?;let v=h.multiply(old,scale)?;h.store(a,i,v)?;
   }else{
    let kind=match formula{0=>Buffer::Scalers,1=>Buffer::Add,2=>Buffer::FinalAdd,_=>unreachable!()};
    let a=h.array(kind)?;accumulate(a,item,value,h)?;
   }
  }
  let old=h.read_attribute_mask()?;let attr=h.attribute(item)?;let i=h.enum_index(attr)?;
  h.write_mask(5,old|1u64.wrapping_shl(i))?;
  index=index.wrapping_add(1);array=nn(h.modifiers(data)?,"fresh modifier array after processed item")?;
 }
 h.snapshot()
}
pub trait SnapshotHost:MaskHost{
 fn lock_source(&mut self)->Result<Option<Reference>,String>;
 fn unity_nonnull(&mut self,s:Option<Reference>)->Result<u32,String>;
 fn attributes(&mut self,s:Reference)->Result<Option<Handle>,String>;
 fn take_snapshot(&mut self,attributes:Option<Handle>)->Result<(),String>;
}
/// 260B: independent entry, ObjectPtr.Lock, Unity inequality. A null
/// Attributes result is passed to BuffAttribute child, not guarded here.
pub fn snapshot(h:&mut impl SnapshotHost)->Result<(),String>{
 h.enter(SNAPSHOT)?;let source=h.lock_source()?;if h.unity_nonnull(source)?&1==0{return Ok(())}
 let source=source.ok_or("Buff snapshot raw null source after Unity true")?;
 let attributes=h.attributes(source)?;h.take_snapshot(attributes)
}
