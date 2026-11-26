//! Current81 per-method entry controls. A parent's ordinary dispatch never
//! supplies the once byte, class or static patch cell of a child method.
use crate::buff_binding::Handle;

pub const OWNER:u32=0x0600fe2c;
pub const CONTAINER_OWNER:u32=0x0600ff1c;
pub const MODIFY:u32=0x0600feed;
pub const TRIGGERABLE:u32=0x0600fe4e;
pub const RESET:u32=0x0600657a;
pub const RESET_PERIOD:u32=0x0600657b;
pub const INVALID:u32=0x0600657e;
pub const REMAINING:u32=0x06006580;
pub const PRIORITY_CONFIG:u32=0x0600fef2;
pub const PRIORITY_DATA:u32=0x0600fef3;
pub const PRIORITY_SET:u32=0x0600fe2a;
// /fee9 actions-source.asm: independent once bytes and patch cells.
pub const LOAD_ACTIONS:u32=0x0600feee;pub const RUN_ACTIONS:u32=0x0600fee9;

// These are actual GOT slot addresses, not resolved metadata/class values.
// entry-source.asm L1-58/59-201/202-329/330-365, exact original ARM64.
pub fn metadata_slots(token:u32)->Result<&'static [usize],String>{
    match token{
        OWNER|TRIGGERABLE|PRIORITY_CONFIG|PRIORITY_SET=>Ok(&[0xc60a218]),
        CONTAINER_OWNER=>Ok(&[0xc727b80]),
        MODIFY=>Ok(&[0xc60a218,0xc6d4358,0xc71ec88,0xc65a7e8,0xc6a0560]),
        RESET|INVALID=>Ok(&[0xc65a7e8]),
        RESET_PERIOD=>Ok(&[0xc65a7e8,0xc5fdfb0]),
        REMAINING=>Ok(&[0xc5fdfb0]),
        //  ARM25e194c..1984: all five before once publication.
        PRIORITY_DATA=>Ok(&[0xc60a218,0xc6b23c0,0xc65a7e8,0xc63e100,0xc5fdfb0]),
        LOAD_ACTIONS=>Ok(&[0xc639cb8,0xc63d070,0xc60a218,0xc6aa5a8,0xc719d60,0xc66d638]),
        RUN_ACTIONS=>Ok(&[0xc60a218,0xc6aa5a8,0xc6ae750]),
        _=>Err(format!("unbound original method entry{token:08x}")),
    }
}
pub trait OnceHost{
    fn once(&mut self,token:u32)->Result<u8,String>;
    fn metadata(&mut self,got_slot:usize)->Result<(),String>;
    fn publish_once(&mut self,token:u32,value:u8)->Result<(),String>;
}
///  C31-35, 7b C35-40, 7e C31-35, 80 C31-35;
///  C28-31, feed C35-42, fe4e C31-35; ff1c ARM25dbe78..98.
/// Only bit0 skips resolution. Publication follows every metadata call;
/// failure/reentry retains each completed call, without an invented busy bit.
pub fn once(token:u32,h:&mut impl OnceHost)->Result<(),String>{
    let slots=metadata_slots(token)?;
    if h.once(token)?&1==0{
        for &slot in slots{h.metadata(slot)?;}
        h.publish_once(token,1)?;
    }
    Ok(())
}
pub trait PropertyHost:OnceHost{
    fn class(&mut self,container:bool)->Result<Option<Handle>,String>;
    fn initialized(&mut self,class:Handle)->Result<i32,String>;
    fn initialize(&mut self,class:Handle)->Result<(),String>;
    fn statics(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn patch(&mut self,statics:Handle,offset:u32)->Result<Option<Handle>,String>;
}
///  C32-43/ARM25dbe1c..4c: class/E0, fresh root after
/// ClassInit, static+70, then dispatch. C43-50 uses +678;
///  C36-44 uses +180. ARM25dbe9c..bc instead
/// reads its own class/static+0 without an E0 check. No receiver fields
/// may be read until this method's own entry has completed.
pub fn property(token:u32,h:&mut impl PropertyHost)->Result<(),String>{
    let (container,offset)=match token{
        OWNER=>(false,0x70),CONTAINER_OWNER=>(true,0),
        MODIFY=>(false,0x678),TRIGGERABLE=>(false,0x180),
        // /3 and independently check Buff E0/static patch.
        PRIORITY_CONFIG=>(false,0x6a0),PRIORITY_DATA=>(false,0x6a8),PRIORITY_SET=>(false,0x60),
        LOAD_ACTIONS=>(false,0x680),RUN_ACTIONS=>(false,0x658),
        _=>return Err(format!("unbound original property{token:08x}")),
    };
    once(token,h)?;
    let mut class=h.class(container)?.ok_or("original property class global null")?;
    if !container && h.initialized(class)?==0{
        h.initialize(class)?;
        class=h.class(false)?.ok_or("original property fresh class global null")?;
    }
    let statics=h.statics(class)?.ok_or("original property static storage+b8 null")?;
    if h.patch(statics,offset)?.is_some(){
        return Err(format!("method{token:08x} independent patched dispatch Host pending"));
    }
    Ok(())
}
