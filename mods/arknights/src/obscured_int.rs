//! Current81 ObscuredInt value-copy boundary used by Controller life fields.
//! Twenty original bytes travel intact; unknown values are not Value::zero.
//! ASM lines below refer to out/T15b/controller-life-source.asm (SHA in JSON).
use crate::buff_binding::Handle;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Value(pub [u8;20]);
impl Value{
    /// Only original zero-initialized locals/default(T), never field fallback.
    pub fn zero()->Self{Self([0;20])}
    pub fn word(&self,offset:usize)->i32{i32::from_le_bytes(self.0[offset..offset+4].try_into().unwrap())}
    pub fn set_word(&mut self,offset:usize,v:i32){self.0[offset..offset+4].copy_from_slice(&v.to_le_bytes());}
}
pub trait Host{
    fn metadata(&mut self,token:u32)->Result<(),String>;
    fn class(&mut self)->Result<(),String>;
    fn crypto_key(&mut self)->Result<i32,String>;
    fn write_crypto_key(&mut self,value:i32)->Result<(),String>;
    fn detector_running(&mut self)->Result<u32,String>;
    fn detection_metadata(&mut self)->Result<(),String>;
    fn detector_instance(&mut self)->Result<Option<Handle>,String>;
    fn cheating_detected(&mut self,instance:Handle)->Result<(),String>;
}
/// ThirdParty/88 ASM L2414-2465, current104B at9441e24/9441ee4: only key0
/// reads class/static key. Bitwise i32 XOR, not an arithmetic approximation.
pub fn crypt(value:i32,key:i32,decrypt:bool,h:&mut impl Host)->Result<i32,String>{
    h.metadata(if decrypt{0x06002f88}else{0x06002f86})?;
    let key=if key==0{h.class()?;h.crypto_key()?}else{key};Ok(value^key)
}
///  ASM L2392-2413/current88B/9441d70..1dc8: independent class check before
/// calling the two-argument Encrypt with the original literal key0.
pub fn encrypt(value:i32,h:&mut impl Host)->Result<i32,String>{
    h.metadata(0x06002f85)?;h.class()?;crypt(value,0,false,h)
}
///  current152B, C29-45: key write precedes child Encrypt;
/// hidden write precedes detector query. This is a local value receiver.
pub fn construct(value:&mut Value,input:i32,h:&mut impl Host)->Result<(),String>{
    h.metadata(0x06002f83)?;h.class()?;
    value.set_word(0,h.crypto_key()?);
    value.set_word(4,encrypt(input,h)?);
    let active=(h.detector_running()?&1) as u8;
    value.0[16]=active;value.set_word(12,if active!=0{input}else{0});value.0[8]=1;Ok(())
}
///  ASM L2534-2538/current20B: zero20-byte return local, then ctor. A failed
/// constructor does not publish its partial local to the caller's dictionary.
pub fn from_i32(input:i32,h:&mut impl Host)->Result<Value,String>{
    let mut value=Value::zero();construct(&mut value,input,h)?;Ok(value)
}
///  current272B, C31-68: supports the by-value local that the
/// Controller actually passes, not arbitrary aliased managed-field receivers.
pub fn decrypt_local(value:&mut Value,h:&mut impl Host)->Result<i32,String>{
    h.metadata(0x06002f8e)?;
    if value.0[8]==0{
        h.class()?;value.set_word(0,h.crypto_key()?);
        value.set_word(4,encrypt(0,h)?);
        value.set_word(12,0);value.0[16]=0;value.0[8]=1;return Ok(0)
    }
    let key=value.word(0);let hidden=value.word(4);h.class()?;
    let result=crypt(hidden,key,true,h)?;
    let running=h.detector_running()?&1!=0;
    if running && value.0[16]!=0 && result!=value.word(12){
        h.detection_metadata()?;
        let detector=h.detector_instance()?.ok_or("ObscuredInt.InternalDecrypt06002f8e null detector singleton+8")?;
        h.cheating_detected(detector)?;
    }
    Ok(result)
}
///  C L26-33/current84B: own metadata/class checks, then decrypt a COPY.
pub fn to_i32(mut value:Value,h:&mut impl Host)->Result<i32,String>{
    h.metadata(0x06002f90)?;h.class()?;decrypt_local(&mut value,h)
}
///  ASM L2560-2579/current80B/9442c24..2c74, MOV/MOVK at2c58/5c prove
/// literal0x6c81c. This body does not mark a CLR class initialized.
pub fn static_constructor(h:&mut impl Host)->Result<(),String>{h.metadata(0x06002fa0)?;h.write_crypto_key(0x6c81c)}
