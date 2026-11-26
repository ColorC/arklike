//! Shared native typed-GC slow control. All referenced memory remains actual
//! projected cells; external collector/OS/stack children fail until hosted.
use crate::buff_binding::Handle;
fn nn(v:Option<Handle>,s:&str)->Result<Handle,String>{v.ok_or_else(||format!("native GC slow null {s}"))}
pub trait Host{
    fn epoch(&mut self)->Result<u64,String>;
    fn observed_epoch(&mut self)->Result<u64,String>;
    fn write_observed_epoch(&mut self,v:u64)->Result<(),String>;
    fn collection_enabled(&mut self)->Result<u32,String>;
    fn lock_enabled(&mut self)->Result<u32,String>;
    fn lock_word(&mut self)->Result<u64,String>;
    fn write_lock_word(&mut self,v:u64)->Result<(),String>;
    fn wait_lock(&mut self)->Result<(),String>;
    fn collect_before_allocation(&mut self)->Result<(),String>;
    fn typed_kind(&mut self)->Result<i32,String>;
    fn large_padding(&mut self)->Result<i32,String>;
    fn size_index(&mut self,size:u64)->Result<u64,String>;
    fn kind_table(&mut self,kind:i32)->Result<Option<Handle>,String>;
    fn free_head(&mut self,table:Handle,index:u64)->Result<Option<Handle>,String>;
    fn header(&mut self,object:Handle)->Result<Option<Handle>,String>;
    fn write_free_head(&mut self,table:Handle,index:u64,next:Option<Handle>)->Result<(),String>;
    fn clear_header(&mut self,object:Handle)->Result<(),String>;
    fn statistic(&mut self)->Result<u64,String>;
    fn write_statistic(&mut self,v:u64)->Result<(),String>;
    fn auxiliary(&mut self,kind:i32)->Result<Option<Handle>,String>;
    fn allocate_auxiliary(&mut self,bytes:u64)->Result<Option<Handle>,String>;
    fn clear_auxiliary(&mut self,object:Handle,bytes:u64)->Result<(),String>;
    fn write_auxiliary(&mut self,kind:i32,object:Handle)->Result<(),String>;
    fn refill(&mut self,index:u64,kind:i32)->Result<Option<Handle>,String>;
    fn grow_size_map(&mut self,size:u64)->Result<(),String>;
    fn collect_small(&mut self)->Result<(),String>;
    fn allocate_large(&mut self,size:u64,kind:i32,flags:u32)->Result<Option<Handle>,String>;
    fn stack_counter(&mut self)->Result<u32,String>;
    fn write_stack_counter(&mut self,v:u32)->Result<(),String>;
    fn adjust_frame_pointer(&mut self)->Result<u64,String>;
    fn clear_stack(&mut self,object:Option<Handle>,limit:u64)->Result<Option<Handle>,String>;
}
fn release(h:&mut impl Host)->Result<(),String>{if h.lock_enabled()?!=0{h.write_lock_word(0)?;}Ok(())}
fn acquire(h:&mut impl Host)->Result<(),String>{if h.lock_enabled()?!=0{let old=h.lock_word()?;h.write_lock_word((old&!255)|1)?;if old&255!=0{h.wait_lock()?;}}Ok(())}
/// native-gc-slow-source.asm: 2419dc0 full132B L87-119. Capture epoch for comparison,
/// release before collector; reacquire with a FRESH enable flag; only then
/// store a FRESH epoch into cecbec8. Unknown/failed children keep the prefix.
pub fn prelude(h:&mut impl Host)->Result<(),String>{
    let epoch=h.epoch()?;let seen=h.observed_epoch()?;
    if epoch==seen||h.collection_enabled()?==0{return Ok(())}
    release(h)?;h.collect_before_allocation()?;acquire(h)?;
    let epoch=h.epoch()?;h.write_observed_epoch(epoch)
}
fn pop(object:Handle,table:Handle,index:u64,h:&mut impl Host)->Result<Option<Handle>,String>{
    let next=h.header(object)?;h.write_free_head(table,index,next)?;
    h.clear_header(object)?;
    let stat=h.statistic()?;h.write_statistic(stat.wrapping_add(index.wrapping_shl(4)))?;Ok(Some(object))
}
/// 2419e9c full392B L120-217. Signed kind selects its actual 32B descriptor. A small
/// free-list pop clears header BEFORE statistic, unlike typed_gc's fast path.
/// Empty-list refill writes the originally captured head entry. Index-zero
/// collection/growth refreshes map and kind table exactly at the source loop.
pub fn allocate(size:u64,kind:i32,h:&mut impl Host)->Result<Option<Handle>,String>{
    if size>=0x800{
        let padding=h.large_padding()? as i64 as u64;
        if 0x800u64.wrapping_sub(padding)<size{
            let (sum,carry)=padding.overflowing_add(size);
            let object=h.allocate_large(if carry{u64::MAX}else{sum},kind,0)?;
            if object.is_some(){let stat=h.statistic()?;h.write_statistic(stat.wrapping_add(size))?;}
            return Ok(object)
        }
    }
    let mut index=h.size_index(size)?;
    let mut table=nn(h.kind_table(kind)?,"kind free-list at head read")?;
    if let Some(object)=h.free_head(table,index)?{return pop(object,table,index,h)}
    if index==0{
        if h.collection_enabled()?==0{
            release(h)?;h.collect_small()?;acquire(h)?;
            index=h.size_index(size)?;
            if index!=0{
                table=nn(h.kind_table(kind)?,"fresh kind table after small collection")?;
                if let Some(object)=h.free_head(table,index)?{return pop(object,table,index,h)}
            }
        }
        if index==0{
            h.grow_size_map(size)?;index=h.size_index(size)?;
            table=nn(h.kind_table(kind)?,"fresh kind table after size-map growth")?;
            if let Some(object)=h.free_head(table,index)?{return pop(object,table,index,h)}
            // Source 2419fd8 -> 2419f68, including a still-zero index.
        }
    }
    if h.auxiliary(kind)?.is_none(){
        let Some(aux)=h.allocate_auxiliary(0x408)? else{return Ok(None)};
        h.clear_auxiliary(aux,0x408)?;h.write_auxiliary(kind,aux)?;
    }
    let Some(object)=h.refill(index,kind)? else{return Ok(None)};
    pop(object,table,index,h)
}
/// 2419e44 full88B L218-239: W counter/product wrap, unsigned threshold, then the
/// original frame-relative aligned stack limit. 2424d10 is a real fallible
/// stack-clear child, not a tag or no-op callback; its return is propagated.
pub fn adjust(object:Option<Handle>,h:&mut impl Host)->Result<Option<Handle>,String>{
    let counter=h.stack_counter()?.wrapping_add(1);
    h.write_stack_counter(counter)?;
    if counter.wrapping_mul(0xc4ec4ec5)<=0x13b13b13{
        let frame=h.adjust_frame_pointer()?;
        h.clear_stack(object,frame.wrapping_sub(0x4000)&!15)
    }else{Ok(object)}
}
/// Controller -> ObjectNew -> typed GC2419c68 at2419d7c..d90:
/// prelude, FRESH kind, allocate, adjust, then the caller's header/unlock/card.
pub fn typed_slow(size:u64,h:&mut impl Host)->Result<Option<Handle>,String>{
    prelude(h)?;let kind=h.typed_kind()?;let object=allocate(size,kind,h)?;adjust(object,h)
}
