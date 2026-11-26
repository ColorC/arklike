//! Actual List<GlobalBuff> fields and typed-array transport, not Vec backing.
//! Runtime class/rgctx, allocator and barriers have independent producers.
use crate::{buff_binding::{Handle,Known},controller_globals::Global,
    collection_ctor,reference_list_growth::{self as growth,Metadata}};
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]pub struct ArrayId(pub Handle);
/// Current81 ctor MethodSpec262753, class-inst10046. Exact static cctor
/// MethodSpec is absent; its reference-sharing body is not a runtime class.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Binding{pub method_spec:u32,pub class_inst:u32}
pub const BINDING:Binding=Binding{method_spec:262753,class_inst:10046};
pub const ADD_BINDING:Binding=Binding{method_spec:262754,class_inst:10046};
#[derive(Clone,Debug,Default)]pub struct List{
    pub items:Known<Option<ArrayId>>,pub size:Known<i32>,pub version:Known<u32>,
}
#[derive(Clone,Debug,Default)]pub struct ClassFields{
    pub binding:Known<Binding>,pub initialized:Known<bool>,
    pub empty:Known<Option<ArrayId>>,pub array_class:Known<Handle>,
}
#[derive(Default)]pub struct ArrayFields{
    pub class:Known<Handle>,pub length:Known<u32>,pub slots:BTreeMap<u32,Known<Option<Global>>>,
}
#[derive(Default)]pub struct Arena{
    pub list_class:Known<Handle>,pub add_method:Known<Option<Binding>>,classes:BTreeMap<Handle,ClassFields>,arrays:BTreeMap<ArrayId,ArrayFields>,
    pub items_barrier:Known<bool>,pub array_barrier:Known<bool>,
}
fn required<T:Copy>(f:Known<T>,name:&str)->Result<T,String>{f.read().ok_or_else(||format!("GlobalBuff List {name} original producer unproduced"))}
fn barrier(f:Known<bool>,name:&str)->Result<(),String>{match f.read(){Some(true)=>Ok(()),_=>Err(format!("GlobalBuff List {name} barrier Host pending"))}}
impl Arena{
    /// Registering an identity never supplies zeros, nulls or a typed class.
    pub fn class_fields(&mut self,id:Handle)->ClassFields{self.classes.entry(id).or_default().clone()}
    pub fn array_fields(&mut self,id:ArrayId)->&mut ArrayFields{self.arrays.entry(id).or_default()}
    fn class(&self,id:Handle)->Result<ClassFields,String>{
        let f=self.classes.get(&id).cloned().ok_or("GlobalBuff List actual closed class record unproduced")?;
        if required(f.binding.clone(),"closed MethodSpec")?!=BINDING{return Err("GlobalBuff List closed MethodSpec/class-inst mismatch".into())}Ok(f)
    }
    fn current_class(&self)->Result<Handle,String>{let c=required(self.list_class.clone(),"actual class/rgctx")?;self.class(c)?;Ok(c)}
    fn array(&self,id:ArrayId)->Result<&ArrayFields,String>{
        let f=self.arrays.get(&id).ok_or("GlobalBuff List actual typed array record unproduced")?;
        let c=self.current_class()?;let expected=required(self.class(c)?.array_class,"GlobalBuff[] class")?;
        if required(f.class.clone(),"actual array class")?!=expected{return Err("GlobalBuff List backing array class mismatch".into())}Ok(f)
    }
}
struct Host<'a>{list:List,arena:&'a mut Arena,captured_add:Option<Option<Binding>>}
impl collection_ctor::Host for Host<'_>{
    type Class=Handle;type Array=ArrayId;
    fn object_ctor(&mut self)->Result<(),String>{Ok(())} //mscorlib stable4B RET
    fn class(&mut self)->Result<Handle,String>{self.arena.current_class()}
    fn initialize(&mut self,c:Handle)->Result<(),String>{
        match required(self.arena.class(c)?.initialized,"class initialized+e0")?{
            true=>Ok(()),false=>collection_ctor::static_constructor(&mut Static{arena:self.arena}),
        }
    }
    fn empty(&mut self,c:Handle)->Result<Option<ArrayId>,String>{required(self.arena.class(c)?.empty,"s_emptyArray+0")}
    fn items(&mut self,a:Option<ArrayId>)->Result<(),String>{self.list.items.write(a);Ok(())}
    fn barrier(&mut self,_:Option<ArrayId>)->Result<(),String>{barrier(self.arena.items_barrier.clone(),"items")}
}
struct Static<'a>{arena:&'a mut Arena}
impl collection_ctor::StaticHost for Static<'_>{
    type Class=Handle;type ArrayClass=Handle;type Array=ArrayId;
    fn array_class(&mut self)->Result<Handle,String>{let c=self.arena.current_class()?;required(self.arena.class(c)?.array_class,"cctor actual GlobalBuff[] class")}
    fn allocate(&mut self,_:Handle,_:usize)->Result<Option<ArrayId>,String>{Err("GlobalBuff List.cctor060033a4 actual managed newarr0 allocator Host pending".into())}
    fn field_owner(&mut self)->Result<Handle,String>{self.arena.current_class()}
    fn publish(&mut self,c:Handle,a:Option<ArrayId>)->Result<(),String>{self.arena.class(c)?.empty.write(a);Ok(())}
    fn barrier(&mut self,_:Handle,_:Option<ArrayId>)->Result<(),String>{Err("GlobalBuff List.cctor static reference barrier Host pending".into())}
}
impl growth::Host for Host<'_>{
    type Array=ArrayId;type Class=Handle;type Value=Global;
    fn name(&self)->&'static str{"List<GlobalBuff>"}
    fn size(&mut self)->Result<i32,String>{required(self.list.size.clone(),"size+18")}
    fn write_size(&mut self,v:i32)->Result<(),String>{self.list.size.write(v);Ok(())}
    fn version(&mut self)->Result<u32,String>{required(self.list.version.clone(),"version+1c")}
    fn write_version(&mut self,v:u32)->Result<(),String>{self.list.version.write(v);Ok(())}
    fn items(&mut self)->Result<Option<ArrayId>,String>{required(self.list.items.clone(),"items+10")}
    fn write_items(&mut self,a:Option<ArrayId>)->Result<(),String>{self.list.items.write(a);Ok(())}
    fn length(&mut self,a:ArrayId)->Result<u32,String>{required(self.arena.array(a)?.length.clone(),"array length+18")}
    fn store(&mut self,a:ArrayId,i:i32,v:Option<Global>)->Result<(),String>{
        if i as u32>=self.length(a)?{return Err("GlobalBuff List array index out of range".into())}
        self.arena.array_fields(a).slots.entry(i as u32).or_default().write(v);Ok(())
    }
    fn barrier(&mut self,_:ArrayId,_:i32,_:Option<Global>)->Result<(),String>{barrier(self.arena.array_barrier.clone(),"array slot")}
    fn copy(&mut self,_:Option<ArrayId>,_:Option<ArrayId>,_:i32)->Result<(),String>{Err("GlobalBuff List Array.Copy actual8d7c88c reference arrays Host pending".into())}
    fn metadata(&mut self,m:Metadata)->Result<(),String>{
        if m==Metadata::AddResize && self.captured_add==Some(None){return Err("GlobalBuff List inline Add MethodInfo null before resize context".into())}
        Err(format!("GlobalBuff List {m:?} actual closed MethodInfo/rgctx resolver Host pending (0600336c/7b/5f)"))}
    fn allocate(&mut self,_:i32)->Result<Option<ArrayId>,String>{Err("GlobalBuff List actual managed array allocator Host pending".into())}
    fn class(&mut self)->Result<Handle,String>{collection_ctor::Host::class(self)}
    fn initialize(&mut self,c:Handle)->Result<(),String>{collection_ctor::Host::initialize(self,c)}
    fn empty(&mut self,c:Handle)->Result<Option<ArrayId>,String>{collection_ctor::Host::empty(self,c)}
    fn items_barrier(&mut self,a:Option<ArrayId>)->Result<(),String>{collection_ctor::Host::barrier(self,a)}
    fn inline_context(&mut self)->Result<(),String>{
        // 25b4ce4/25b4f04 load Add MethodInfo262754,
        // not a List class. It is dereferenced only on the resize branch.
        let info=required(self.arena.add_method.clone(),"inline Add MethodInfo262754")?;
        if let Some(info)=info{if info!=ADD_BINDING{return Err("GlobalBuff List inline Add MethodSpec/class-inst mismatch".into())}}
        self.captured_add=Some(info);Ok(())
    }
}
impl List{
    ///  actual71b971c ARM L6-28; writes items, never size/version.
    pub fn construct(&self,arena:&mut Arena)->Result<(),String>{collection_ctor::construct(&mut Host{list:self.clone(),arena,captured_add:None})}
    /// Controller C123-140/ C82-103 inline List.Add.
    pub fn add(&self,value:Global,arena:&mut Arena)->Result<(),String>{growth::add_inline(Some(value),&mut Host{list:self.clone(),arena,captured_add:None})}
    pub fn capacity(&self,arena:&mut Arena)->Result<i32,String>{growth::capacity(&mut Host{list:self.clone(),arena,captured_add:None})}
}
