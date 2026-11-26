//! Source collection items/static-array construction, not a native List/Stack
//! implementation or permission to infer count/version from an array length.
use crate::buff_binding::Known;
use std::{collections::BTreeMap,num::NonZeroUsize};

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum Element { BuffPtr,ForwardBuffEnumerator,BackwardBuffEnumerator }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { List,Stack }
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum Class { List(Element),EmptyArray(Element) }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ArrayClass(pub Element);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Id(NonZeroUsize);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ArrayId(NonZeroUsize);
#[derive(Clone,Debug)]
pub struct Object {
    pub kind:Kind,pub element:Element,pub items:Known<Option<ArrayId>>,
    pub size:Known<i32>,pub version:Known<i32>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Array {pub element:Element,pub length:usize}
#[derive(Clone,Debug,Default)]
pub struct Statics {pub empty:Known<Option<ArrayId>>,pub initialized:bool}
#[derive(Default)]
pub struct Arena {objects:Vec<Object>,arrays:Vec<Array>,statics:BTreeMap<Class,Statics>}
impl Arena {
    pub fn allocate(&mut self,kind:Kind,element:Element)->Id{
        self.objects.push(Object{kind,element,items:Known::default(),size:Known::default(),version:Known::default()});
        Id(NonZeroUsize::new(self.objects.len()).unwrap())
    }
    pub fn get(&self,id:Id)->Result<Object,String>{self.objects.get(id.0.get()-1).cloned().ok_or_else(||"native collection object identity missing".into())}
    pub fn zero_array(&mut self,element:Element)->ArrayId{
        //  actual newarr length literal0; not a replacement for an
        // unproduced existing array, ObjectPtr or collection count.
        self.arrays.push(Array{element,length:0});ArrayId(NonZeroUsize::new(self.arrays.len()).unwrap())
    }
    pub fn array(&self,id:ArrayId)->Result<Array,String>{self.arrays.get(id.0.get()-1).copied().ok_or_else(||"native collection array identity missing".into())}
    pub fn statics(&mut self,class:Class)->&mut Statics{self.statics.entry(class).or_default()}
    pub fn object_count(&self)->usize{self.objects.len()}
    pub fn array_count(&self)->usize{self.arrays.len()}
}

pub trait StaticHost {
    type Class:Copy;type ArrayClass:Copy;type Array:Copy;
    fn array_class(&mut self)->Result<Self::ArrayClass,String>;
    fn allocate(&mut self,class:Self::ArrayClass,length:usize)->Result<Option<Self::Array>,String>;
    fn field_owner(&mut self)->Result<Self::Class,String>;
    fn publish(&mut self,class:Self::Class,array:Option<Self::Array>)->Result<(),String>;
    fn barrier(&mut self,class:Self::Class,array:Option<Self::Array>)->Result<(),String>;
}
/// mscorlib, actual6f33f3c..6f33fe4 full168B (source.asm L1-42):
/// resolve array class, allocate newarr0, FRESH field owner/write, FRESH owner/
/// barrier. No null check on the returned array and no cached owner shortcut.
pub fn static_constructor<H:StaticHost>(h:&mut H)->Result<(),String>{
    let class=h.array_class()?;let array=h.allocate(class,0)?;
    let owner=h.field_owner()?;h.publish(owner,array)?;
    let owner=h.field_owner()?;h.barrier(owner,array)
}
pub trait Host {
    type Class:Copy;type Array:Copy;
    fn object_ctor(&mut self)->Result<(),String>;
    fn class(&mut self)->Result<Self::Class,String>;
    fn initialize(&mut self,class:Self::Class)->Result<(),String>;
    fn empty(&mut self,class:Self::Class)->Result<Option<Self::Array>,String>;
    fn items(&mut self,array:Option<Self::Array>)->Result<(),String>;
    fn barrier(&mut self,array:Option<Self::Array>)->Result<(),String>;
}
///  actual6f3060c full112B L43-70, shared7f3a4d4
/// full132B L71-103. Stack resolves its nested EmptyArray class; List its own
/// class. Both call Object.ctor then initialize, re-read class and raw static
/// array, write items+10/barrier, even if that static value is known null.
pub fn construct<H:Host>(h:&mut H)->Result<(),String>{
    h.object_ctor()?;let class=h.class()?;h.initialize(class)?;
    let class=h.class()?;let array=h.empty(class)?;h.items(array)?;h.barrier(array)
}
