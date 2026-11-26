//! Shared reference List growth; actual classes/arrays/rgctx remain Host inputs.
//! current81 mscorlib /6b/6c/7b, global-list-source.asm.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Metadata{AddResize,ResizeContext,EnsureCapacity,SetCapacity,AllocateArray}
pub(crate) trait Host{
    type Array:Copy;type Class:Copy;type Value:Copy;
    fn name(&self)->&'static str;
    fn size(&mut self)->Result<i32,String>;
    fn write_size(&mut self,size:i32)->Result<(),String>;
    fn version(&mut self)->Result<u32,String>;
    fn write_version(&mut self,version:u32)->Result<(),String>;
    fn items(&mut self)->Result<Option<Self::Array>,String>;
    fn write_items(&mut self,array:Option<Self::Array>)->Result<(),String>;
    fn length(&mut self,array:Self::Array)->Result<u32,String>;
    fn store(&mut self,array:Self::Array,index:i32,value:Option<Self::Value>)->Result<(),String>;
    fn barrier(&mut self,array:Self::Array,index:i32,value:Option<Self::Value>)->Result<(),String>;
    fn copy(&mut self,source:Option<Self::Array>,destination:Option<Self::Array>,count:i32)->Result<(),String>;
    fn metadata(&mut self,which:Metadata)->Result<(),String>;
    fn allocate(&mut self,length:i32)->Result<Option<Self::Array>,String>;
    fn class(&mut self)->Result<Self::Class,String>;
    fn initialize(&mut self,class:Self::Class)->Result<(),String>;
    fn empty(&mut self,class:Self::Class)->Result<Option<Self::Array>,String>;
    fn items_barrier(&mut self,array:Option<Self::Array>)->Result<(),String>;
    /// Controller's two inlined Add bodies load Add MethodInfo before STR version.
    fn inline_context(&mut self)->Result<(),String>;
}
fn array<H:Host>(h:&mut H)->Result<H::Array,String>{h.items()?.ok_or_else(||format!("{} null backing array",h.name()))}
///  VA71b9b14 ARM L2-7: raw backing null check, then length.
pub(crate) fn capacity(h:&mut impl Host)->Result<i32,String>{let a=array(h)?;Ok(h.length(a)? as i32)}
///  VA71b9b30 ARM L4-69: signed size check precedes backing;
/// allocation -> fresh size/source -> Copy -> publish/barrier. Known-null
/// allocator return is passed through to Copy, never replaced by an array.
pub(crate) fn set_capacity(value:i32,h:&mut impl Host)->Result<(),String>{
    if h.size()?>value{return Err(format!("{} capacity less than size (0600335f)",h.name()))}
    if capacity(h)?==value{return Ok(())}
    let next=if value>0{
        h.metadata(Metadata::AllocateArray)?;let next=h.allocate(value)?;
        let size=h.size()?;if size>0{let old=h.items()?;h.copy(old,next,size)?;}
        next
    }else{let c=h.class()?;h.initialize(c)?;let c=h.class()?;h.empty(c)?};
    h.write_items(next)?;h.items_barrier(next)
}
///  VA71ba8b8 ARM L3-37: signed early-out, then uint32 double/
/// unsigned clamp to literal0x7fefffff (empty literal4), signed max(min).
pub(crate) fn ensure_capacity(min:i32,h:&mut impl Host)->Result<(),String>{
    let a=array(h)?;let length=h.length(a)?;
    if (length as i32)>=min{return Ok(())}
    let grown=if length==0{4}else{length.wrapping_mul(2).min(0x7fefffff)};
    let next=(grown as i32).max(min);h.metadata(Metadata::SetCapacity)?;set_capacity(next,h)
}
fn add_impl<H:Host>(value:Option<H::Value>,inline:bool,h:&mut H)->Result<(),String>{
    let version=h.version()?;let a=h.items()?;
    if inline{h.inline_context()?;}
    h.write_version(version.wrapping_add(1))?;
    let a=a.ok_or_else(||format!("{}.Add null backing after version increment",h.name()))?;
    let size=h.size()?;
    if (size as u32)<h.length(a)?{
        h.write_size(size.wrapping_add(1))?;h.store(a,size,value)?;h.barrier(a,size,value)
    }else{h.metadata(Metadata::AddResize)?;add_with_resize(value,h)}
}
///  VA71b9fb0 ARM L3-38: read version/items, then increment
/// version before null/size/len. Fast path publishes size before slot/barrier.
pub(crate) fn add<H:Host>(value:Option<H::Value>,h:&mut H)->Result<(),String>{add_impl(value,false,h)}
/// Controller ARM25b4cd4..4d18 /25b4efc..4f3c:
/// identical List algorithm, with original Add MethodInfo load before version.
pub(crate) fn add_inline<H:Host>(value:Option<H::Value>,h:&mut H)->Result<(),String>{add_impl(value,true,h)}
///  VA71ba048 ARM L4-36: context -> capture size -> Ensure
/// MethodInfo -> EnsureCapacity -> read items BEFORE size write -> bounds/
/// store/barrier. No version increment in this child.
pub(crate) fn add_with_resize<H:Host>(value:Option<H::Value>,h:&mut H)->Result<(),String>{
    h.metadata(Metadata::ResizeContext)?;let size=h.size()?;
    h.metadata(Metadata::EnsureCapacity)?;let next=size.wrapping_add(1);
    ensure_capacity(next,h)?;
    let a=h.items()?;h.write_size(next)?;
    let a=a.ok_or_else(||format!("{}.AddWithResize null backing after size write",h.name()))?;
    if size as u32>=h.length(a)?{return Err(format!("{} array index out of range",h.name()))}
    h.store(a,size,value)?;h.barrier(a,size,value)
}
