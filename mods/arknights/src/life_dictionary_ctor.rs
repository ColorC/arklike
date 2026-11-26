//! Actual ListDict<PlayerSide,ObscuredInt> constructors and comparer production.
//! Class/static/allocator identities are transported fields, never inferred.
use crate::{buff_binding::Handle,collection_ctor};

pub trait Host{
    fn table(&mut self,method:Handle)->Result<Handle,String>;
    fn class_table(&mut self,class:Handle)->Result<Handle,String>;
    fn entry(&mut self,table:Handle,offset:u32)->Result<Handle,String>;
    fn method_class(&mut self,method:Handle)->Result<Option<Handle>,String>;
    // Shared exact resolver already translated with Get/Set/IndexOf. The flag
    // selects the original fresh parent/table/slot read after a lazy thunk.
    fn resolve(&mut self,method:Handle,offset:u32,reload:bool)->Result<Handle,String>;
    fn class_flags(&mut self,class:Handle)->Result<u8,String>;
    fn setup_class(&mut self,class:Handle)->Result<Handle,String>;
    fn initialized(&mut self,class:Handle)->Result<i32,String>;
    fn initialize(&mut self,class:Handle)->Result<(),String>;
    fn static_reference(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn write_static_reference(&mut self,class:Handle,value:Option<Handle>)->Result<(),String>;
    fn static_barrier(&mut self,class:Handle,value:Option<Handle>)->Result<(),String>;
    fn write_items(&mut self,receiver:Option<Handle>,value:Option<Handle>)->Result<(),String>;
    fn write_equality(&mut self,receiver:Handle,value:Handle)->Result<(),String>;
    fn barrier(&mut self,receiver:Handle,offset:u32,value:Option<Handle>)->Result<(),String>;
    fn memory_barrier(&mut self)->Result<(),String>;
    fn create_comparer(&mut self,method:Handle)->Result<Option<Handle>,String>;
    fn allocate_delegate(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn dispatch_flag(&mut self)->Result<u8,String>;
    fn object_class(&mut self,object:Handle)->Result<Handle,String>;
    fn normalize_vtable(&mut self,class:Handle)->Result<(),String>;
    fn virtual_equals(&mut self,class:Handle)->Result<Option<Handle>,String>;
    fn delegate_ctor(&mut self,receiver:Handle,target:Handle,method:Option<Handle>,ctor:Handle)->Result<(),String>;
}
fn nn(value:Option<Handle>,name:&str)->Result<Handle,String>{value.ok_or_else(||format!("Life Dictionary null {name}"))}
fn class(class:Handle,h:&mut impl Host)->Result<Handle,String>{if h.class_flags(class)?&1==0{h.setup_class(class)}else{Ok(class)}}
fn initialize(class:Handle,h:&mut impl Host)->Result<(),String>{if h.initialized(class)?==0{h.initialize(class)?;}Ok(())}
fn method_class(method:Handle,h:&mut impl Host)->Result<Handle,String>{let c=nn(h.method_class(method)?,"MethodInfo+20 class")?;class(c,h)}
fn slot(method:Handle,offset:u32,h:&mut impl Host)->Result<Handle,String>{let t=h.table(method)?;h.entry(t,offset)}

/// Common actual6d52d84 full176B, dictionary-ctor-source.asm L1-44:
/// class slot60/setup/E0/cctor, fresh slot58/lazy/base ctor, fresh slot68/lazy
/// then _SetEquals. No allocation, count/version zeroing or equality default.
pub fn construct(receiver:Option<Handle>,equality:Option<Handle>,method:Handle,h:&mut impl Host)->Result<(),String>{
    let c=slot(method,0x60,h)?;let c=class(c,h)?;initialize(c,h)?;
    let base=h.resolve(method,0x58,true)?;base_list(receiver,base,h)?;
    let setter=h.resolve(method,0x68,true)?;set_equals(receiver,equality,Some(setter),h)
}
struct Base<'a,H>{receiver:Option<Handle>,method:Handle,host:&'a mut H}
impl<H:Host> collection_ctor::Host for Base<'_,H>{
    type Class=Handle;type Array=Handle;
    fn object_ctor(&mut self)->Result<(),String>{Ok(())} // mscorlib actual8d9f034 complete4B RET, L180
    fn class(&mut self)->Result<Handle,String>{let c=slot(self.method,0,self.host)?;class(c,self.host)}
    fn initialize(&mut self,c:Handle)->Result<(),String>{initialize(c,self.host)}
    fn empty(&mut self,c:Handle)->Result<Option<Handle>,String>{self.host.static_reference(c)}
    fn items(&mut self,v:Option<Handle>)->Result<(),String>{self.host.write_items(self.receiver,v)}
    fn barrier(&mut self,v:Option<Handle>)->Result<(),String>{self.host.barrier(nn(self.receiver,"base List receiver at items write")?,0x10,v)}
}
/// mscorlib actual6e432b0 full112B, L100-127. Reuse the ordinary
/// collection control: Object RET, class/check, FRESH class/flags/static+0,
/// items store then real barrier. Known null static is copied unchanged.
pub fn base_list(receiver:Option<Handle>,method:Handle,h:&mut impl Host)->Result<(),String>{
    collection_ctor::construct(&mut Base{receiver,method,host:h})
}
/// Common actual6d53768 full220B, L45-99. Nonnull equality bypasses
/// ALL metadata. Default path allocates and prepares ctor before checking the
/// captured comparer; parent and comparer class are reread at the original call.
pub fn set_equals(receiver:Option<Handle>,provided:Option<Handle>,method:Option<Handle>,h:&mut impl Host)->Result<(),String>{
    let equality=if let Some(d)=provided{d}else{
        let method=nn(method,"_SetEquals MethodInfo for default comparer")?;
        let getter=slot(method,0xa8,h)?;let comparer=get_default(getter,h)?;
        let c=slot(method,0x88,h)?;let c=class(c,h)?;
        let delegate=nn(h.allocate_delegate(c)?,"allocated Equality before ctor metadata")?;
        h.resolve(method,0xc0,false)?;
        let comparer=nn(comparer,"captured default comparer after allocation/ctor metadata")?;
        if h.dispatch_flag()?!=0{let c=h.object_class(comparer)?;h.normalize_vtable(c)?;}
        // 6d53800..18: parent.class, fresh comparer.class, parent.class.table,
        // comparer.class+1c8 method, table+c0 actual ctor argument.
        let parent=nn(h.method_class(method)?,"fresh parent class")?;
        let comparer_class=h.object_class(comparer)?;
        let table=h.class_table(parent)?;let target=h.virtual_equals(comparer_class)?;
        let ctor=h.entry(table,0xc0)?;h.delegate_ctor(delegate,comparer,target,ctor)?;delegate
    };
    let receiver=nn(receiver,"_SetEquals receiver after comparer construction")?;
    h.write_equality(receiver,equality)?;h.barrier(receiver,0x28,Some(equality))
}
fn default_owner(method:Handle,h:&mut impl Host)->Result<Handle,String>{
    let c=method_class(method,h)?;let table=h.class_table(c)?;let c=h.entry(table,0)?;class(c,h)
}
/// mscorlib actual1e1a17c full208B, L128-179: capture static+0,
/// DMB before null decision; cold CreateComparer, DMB, FRESH publish owner,
/// then FRESH barrier owner. No E0 check, extra null guard or static reread.
pub fn get_default(method:Handle,h:&mut impl Host)->Result<Option<Handle>,String>{
    let owner=default_owner(method,h)?;let value=h.static_reference(owner)?;h.memory_barrier()?;
    if value.is_some(){return Ok(value)}
    let c=method_class(method,h)?;let table=h.class_table(c)?;let create=h.entry(table,8)?;
    let value=h.create_comparer(create)?;h.memory_barrier()?;
    let owner=default_owner(method,h)?;h.write_static_reference(owner,value)?;
    let owner=default_owner(method,h)?;h.static_barrier(owner,value)?;Ok(value)
}
