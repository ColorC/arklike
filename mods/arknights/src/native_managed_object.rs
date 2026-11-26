//! Native runtime object production. Actual fields/heap nodes are independent
//! inputs; a registered logical identity never supplies zeroed native memory.
use crate::{buff_binding::Handle,life_equality::{self as eq,Code,Method}};
fn nn(v:Option<Handle>,name:&str)->Result<Handle,String>{v.ok_or_else(||format!("native ObjectNew null {name}"))}
pub trait ClassHost{
    fn flags136(&mut self,class:Handle)->Result<u8,String>;
    fn cold_metadata(&mut self,class:Handle)->Result<(),String>;
    fn error_index(&mut self,class:Handle)->Result<u32,String>;
    fn raise_type_error(&mut self,index:u32)->Result<(),String>;
    fn initialized(&mut self,class:Handle)->Result<i32,String>;
    fn cold_class_init(&mut self,class:Handle)->Result<(),String>;
    fn generic_class(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn nullable_class(&mut self,class:Handle)->Result<Option<Handle>,String>;
}
/// 23acc90 full236B: L12-70. Only its bit1 fast branch is hosted here;
/// cold lock/InitLocked23af0cc remains fallible, never an initialized tag.
pub fn metadata(class:Handle,h:&mut impl ClassHost)->Result<(),String>{
    if h.flags136(class)?&2!=0{Ok(())}else{h.cold_metadata(class)}
}
/// 2367d08 full44B L1-11: metadata first, then actual exception handle+d8;
/// normal return is the captured class, not a freshly looked-up class.
pub fn setup(class:Handle,h:&mut impl ClassHost)->Result<Handle,String>{
    metadata(class,h)?;let index=h.error_index(class)?;
    if index!=0{h.raise_type_error(index)?;return Err("native TypeSetup exception runtime unexpectedly returned".into())}Ok(class)
}
/// 23a8620 full1048B retained; L71-84 is its E0 nonzero fast return. Cold
/// thread/lock/cctor/exception runtime remains a separate pending child.
pub fn initialize(class:Handle,h:&mut impl ClassHost)->Result<(),String>{
    if h.initialized(class)?!=0{Ok(())}else{h.cold_class_init(class)}
}
/// native-object-source.asm L390-396, 23ae704 full28B: generic+60 null bypasses flags; otherwise flags136 bit3.
pub fn is_nullable(class:Handle,h:&mut impl ClassHost)->Result<bool,String>{
    if h.generic_class(class)?.is_none(){return Ok(false)}Ok(h.flags136(class)?&8!=0)
}
pub trait ObjectHost:ClassHost{
    fn descriptor(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn instance_size(&mut self,class:Handle)->Result<u32,String>;
    fn typed_gc(&mut self,size:u64,class:Handle)->Result<Option<Handle>,String>;
    fn atomic_gc(&mut self,size:u64)->Result<Option<Handle>,String>;
    fn nonreference_gc(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn write_header(&mut self,object:Option<Handle>,class:Handle)->Result<(),String>;
    fn increment_objects(&mut self)->Result<(),String>;
    fn flags137(&mut self,class:Handle)->Result<u8,String>;
    fn finalizer(&mut self,object:Option<Handle>)->Result<(),String>;
    fn tracker_flag(&mut self)->Result<u8,String>;
    fn track(&mut self,object:Option<Handle>,class:Handle)->Result<(),String>;
}
/// native-object-source.asm L333-389: 23ca96c ->238132c ->2381678 full220B.
/// Metadata, nullable
/// underlying class+40, fresh flags/descriptor BEFORE size, allocation, object
/// count, finalizer, tracker, then ClassInit. Typed allocator returning null is
/// not guarded here; atomic branch stores class before incrementing the count.
pub fn allocate(mut class:Handle,h:&mut impl ObjectHost)->Result<Option<Handle>,String>{
    metadata(class,h)?;
    if is_nullable(class,h)?{class=nn(h.nullable_class(class)?,"nullable underlying class+40 before flags136")?;}
    let object=if h.flags136(class)?&0x20==0{h.nonreference_gc(class)?}else{
        let descriptor=h.descriptor(class)?;let size=u64::from(h.instance_size(class)?);
        let object=if descriptor.is_some(){h.typed_gc(size,class)?}else{let o=h.atomic_gc(size)?;h.write_header(o,class)?;o};
        h.increment_objects()?;object
    };
    if h.flags137(class)?&2!=0{h.finalizer(object)?;}
    if h.tracker_flag()?&0x80!=0{h.track(object,class)?;}
    initialize(class,h)?;Ok(object)
}
pub trait GcHost{
    fn large_padding(&mut self)->Result<i32,String>;
    fn lock_enabled(&mut self)->Result<u32,String>;
    fn lock_word(&mut self)->Result<u64,String>;
    fn write_lock_word(&mut self,value:u64)->Result<(),String>;
    fn wait_lock(&mut self)->Result<(),String>;
    fn size_index(&mut self,size:u64)->Result<u64,String>;
    fn free_list(&mut self)->Result<Option<Handle>,String>;
    fn free_head(&mut self,table:Handle,index:u64)->Result<Option<Handle>,String>;
    fn header(&mut self,object:Handle)->Result<Option<Handle>,String>;
    fn write_free_head(&mut self,table:Handle,index:u64,next:Option<Handle>)->Result<(),String>;
    fn statistic(&mut self)->Result<u64,String>;
    fn write_statistic(&mut self,value:u64)->Result<(),String>;
    fn write_header(&mut self,object:Option<Handle>,class:Handle)->Result<(),String>;
    fn object_barrier(&mut self,object:Handle)->Result<(),String>;
    fn slow_allocate(&mut self,size:u64,class:Handle)->Result<Option<Handle>,String>;
    fn out_of_memory_callback(&mut self)->Result<Option<Code>,String>;
    fn out_of_memory(&mut self,callback:Option<Code>,size:u64)->Result<Option<Handle>,String>;
}
fn acquire(h:&mut impl GcHost)->Result<(),String>{
    if h.lock_enabled()?!=0{let old=h.lock_word()?;h.write_lock_word((old&!255)|1)?;if old&255!=0{h.wait_lock()?;}}Ok(())
}
fn release(h:&mut impl GcHost)->Result<(),String>{if h.lock_enabled()?!=0{h.write_lock_word(0)?;}Ok(())}
/// native-object-source.asm L399-484, 2419c68 full344B: original unsigned large threshold, signed LDRSW padding,
/// byte lock exchange but FULL 64-bit release; size-index free-list pop; raw
/// cece040 statistic += index<<4; class header, fresh lock flag/release, real
/// card barrier. Payload is untouched. Slow GC callbacks remain fallible.
pub fn typed_gc(size:u64,class:Handle,h:&mut impl GcHost)->Result<Option<Handle>,String>{
    let fast=size<0x800 || 0x800u64.wrapping_sub(h.large_padding()? as i64 as u64)>=size;
    acquire(h)?;
    if fast{
        let index=h.size_index(size)?;
        let table=nn(h.free_list()?,"GC free-list table at head read")?;
        if let Some(object)=h.free_head(table,index)?{
            let next=h.header(object)?;h.write_free_head(table,index,next)?;
            let stat=h.statistic()?;h.write_statistic(stat.wrapping_add(index.wrapping_shl(4)))?;
            h.write_header(Some(object),class)?;release(h)?;h.object_barrier(object)?;return Ok(Some(object))
        }
    }
    // 2419d7c..94: prelude/kind/allocate/adjust are separate pending GC work.
    let object=h.slow_allocate(size,class)?;
    if let Some(object)=object{h.write_header(Some(object),class)?;release(h)?;h.object_barrier(object)?;Ok(Some(object))}
    else{let enabled=h.lock_enabled()?;let callback=h.out_of_memory_callback()?;if enabled!=0{h.write_lock_word(0)?;}h.out_of_memory(callback,size)}
}
pub trait PointerHost{fn config_2f0(&mut self)->Result<Option<Handle>,String>;}
/// native-object-source.asm L485-499, 23ca950/23f8c30 helper then236080c: actual global
/// config+2f0 selects MethodInfo+8 when null, +58 when nonnull. It is not a
/// token lookup or permission to assume the config flag is off.
pub fn resolve_method(method:&Method,h:&mut impl PointerHost)->Result<Option<Code>,String>{
    if eq::known(&method.extra_flags,"MethodInfo flags+53")?&2==0{return eq::known(&method.pointer,"MethodInfo function+8")}
    if h.config_2f0()?.is_none(){eq::known(&method.pointer,"MethodInfo function+8 after config")}
    else{eq::known(&method.inflated_pointer,"MethodInfo function+58 after config")}
}
