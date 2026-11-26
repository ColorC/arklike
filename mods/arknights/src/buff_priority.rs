//! Original Buff priority entries, fixed/auto branches and setter. Every
//! child retains its own source entry and fallible original field transport.
use crate::{buff_binding::Handle,buff_reset_header::Config};
pub const CONFIG:u32=0x0600fef2;
pub const DATA:u32=0x0600fef3;
pub const SET:u32=0x0600fe2a;
pub const AUTO:u32=0x06007890;
pub trait Host{
    fn enter(&mut self,token:u32)->Result<(),String>;
    fn auto_entry(&mut self)->Result<(),String>;
    fn priority(&mut self,data:Handle)->Result<i32,String>;
    ///  ARM25e19e8..25e1c04, INLINE tail, not a new MethodDef.
    fn auto_continuation(&mut self,data:Handle)->Result<i32,String>;
    fn write_priority(&mut self,value:i32)->Result<(),String>;
}
///  exact108B/ARM41f8a30..64: own metadata/static+0, no E0;
/// raw priority's sign bit, not onEventPriority, a magic value or bool field.
pub fn is_auto(data:Handle,h:&mut impl Host)->Result<u32,String>{
    h.auto_entry()?;Ok((h.priority(data)? as u32)>>31)
}
///  exact752B/ARM25e1990..19e4/1ac8..1ae0: own entry BEFORE
/// null; independently invoke Auto getter; fixed branch FRESH +a8 load.
/// Auto=true enters the original 25e19e8 inline continuation through Host.
pub fn from_data(data:Option<Handle>,h:&mut impl Host)->Result<i32,String>{
    h.enter(DATA)?;let data=data.ok_or("Buff._CalculatePriority0600fef3 null data after own entry")?;
    if is_auto(data,h)?&1==0{h.priority(data)}else{h.auto_continuation(data)}
}
///  exact152B/loaded ARM25df650..6e8: Config is TWO captured
/// pointers; ordinary branch forwards only config.data into fef3, not self.
pub fn from_config(config:Config,h:&mut impl Host)->Result<i32,String>{
    h.enter(CONFIG)?;from_data(config.data,h)
}
///  exact140B/ARM25dbd20..d6c: independent entry/patch60, then
/// raw STR W to Buff+21c. No caller field pre-read or Boolean masking.
pub fn set(value:i32,h:&mut impl Host)->Result<(),String>{h.enter(SET)?;h.write_priority(value)}

use crate::{buff_modifier::Buffer,native_fp::{self as fp,Class}};
pub trait AutoHost:fp::Host{
    fn keys(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn empty(&mut self,keys:Option<Handle>)->Result<u32,String>;
    fn array(&mut self,kind:Buffer)->Result<Option<Handle>,String>;
    fn length(&mut self,array:Handle)->Result<u32,String>;
    fn read(&mut self,array:Handle,index:u32)->Result<i64,String>;
    fn key(&mut self,array:Handle,index:u32)->Result<Option<Handle>,String>;
    fn blackboard(&mut self)->Result<Option<Handle>,String>;
    fn integer(&mut self,value:i32)->Result<i64,String>;
    fn single(&mut self,value:f32)->Result<i64,String>;
    fn add(&mut self,left:i64,right:i64)->Result<i64,String>;
    fn multiply(&mut self,left:i64,right:i64)->Result<i64,String>;
    fn fp_default(&mut self,board:Handle,key:Option<Handle>,default:i64,warning:u8)->Result<i64,String>;
    fn abs(&mut self,value:i64)->Result<i64,String>;
    fn round(&mut self,value:i64)->Result<i32,String>;
}
fn nn(v:Option<Handle>,s:&str)->Result<Handle,String>{v.ok_or_else(||format!("Buff auto priority null {s}"))}
fn array(kind:Buffer,index:u32,h:&mut impl AutoHost)->Result<Handle,String>{
    let a=nn(h.array(kind)?,"FP array")?;if index>=h.length(a)?{return Err("Buff auto priority FP array bounds".into())}Ok(a)
}
///  full752B/ARM25e19e8..25e1c04, INLINE continuation (not a
/// fabricated MethodDef). No-key sums raw scalers/add/finalAdd, without abs.
/// Key loop reloads even the final nullable keys before rechecking length.
pub fn automatic(data:Handle,h:&mut impl AutoHost)->Result<i32,String>{
    fp::class(Class::FP,h)?;let mut total=h.integer(0)?;let keys=h.keys(data)?;
    if h.empty(keys)?&1!=0{
        for i in 0..38{
            let a=array(Buffer::Scalers,i,h)?;let b=array(Buffer::Add,i,h)?;
            // ARM25e1a5c..70: root is captured BEFORE both FP loads; class
            // state/init follows those loads. Initializer cannot reread them.
            let c=h.root(Class::FP)?;let x=h.read(a,i)?;let y=h.read(b,i)?;fp::check(c,h)?;
            let sum=h.add(x,y)?;let a=array(Buffer::FinalAdd,i,h)?;let z=h.read(a,i)?;
            let sum=h.add(sum,z)?;total=h.add(total,sum)?;
        }
    }else{
        let mut keys=nn(h.keys(data)?,"fresh keys after nonempty helper")?;let mut i=0u64;
        loop{
            let length=h.length(keys)?;
            if (i as i64)>=i64::from(length as i32){break}
            if i>=u64::from(length){return Err("Buff auto priority key array bounds".into())}
            let c=h.root(Class::FP)?;let key=h.key(keys,i as u32)?;let board=h.blackboard()?;
            fp::check(c,h)?;let zero=h.integer(0)?;
            let board=nn(board,"captured blackboard after FP zero")?;
            let value=h.fp_default(board,key,zero,1)?;
            fp::class(Class::TS,h)?;let value=h.abs(value)?;total=h.add(total,value)?;
            keys=nn(h.keys(data)?,"fresh keys after accumulation")?;i=i.wrapping_add(1);
        }
    }
    fp::class(Class::FP,h)?;let scale=h.single(f32::from_bits(0x447a0000))?;
    let value=h.multiply(total,scale)?;fp::class(Class::Math,h)?;h.round(value)
}
