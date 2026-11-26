//! Typed logical producers for the four original DoubleBufferedList children.
//! No native address/instance UID or interpreter BuffUid vector is synthesized.
use crate::{battle::{Battle},collection_ctor::{self as native,ArrayId,ArrayClass,Class,Element,Id,Kind},event::Sink};

struct Static<'a>{arena:&'a mut native::Arena,class:Class}
impl native::StaticHost for Static<'_>{
    type Class=Class;type ArrayClass=ArrayClass;type Array=ArrayId;
    fn array_class(&mut self)->Result<ArrayClass,String>{let Class::List(e)=self.class else{return Err("List.cctor wrong actual owner class".into());};Ok(ArrayClass(e))}
    fn allocate(&mut self,class:ArrayClass,n:usize)->Result<Option<ArrayId>,String>{
        if n!=0{return Err("List.cctor source only requests newarr0".into());}
        Ok(Some(self.arena.zero_array(class.0)))
    }
    fn field_owner(&mut self)->Result<Class,String>{Ok(self.class)}
    fn publish(&mut self,class:Class,a:Option<ArrayId>)->Result<(),String>{self.arena.statics(class).empty.write(a);Ok(())}
    fn barrier(&mut self,_:Class,_:Option<ArrayId>)->Result<(),String>{Ok(())} // Rust-owned graph; not native GC/ABI completion
}
struct Host<'a>{arena:&'a mut native::Arena,id:Id}
impl native::Host for Host<'_>{
    type Class=Class;type Array=ArrayId;
    fn object_ctor(&mut self)->Result<(),String>{Ok(())} // current stable4B RET
    fn class(&mut self)->Result<Class,String>{let o=self.arena.get(self.id)?;Ok(match o.kind{Kind::List=>Class::List(o.element),Kind::Stack=>Class::EmptyArray(o.element)})}
    fn initialize(&mut self,class:Class)->Result<(),String>{
        match class{
            Class::List(Element::BuffPtr)=>{
                if !self.arena.statics(class).initialized{
                    native::static_constructor(&mut Static{arena:self.arena,class})?;
                    self.arena.statics(class).initialized=true;
                }
                Ok(())
            }
            Class::List(_)=>Err("List.cctor this closed argument/body binding has not been hosted".into()),
            Class::EmptyArray(_)=>Err("Stack.ctor actual EmptyArray<T> class/rgctx/cctor Host missing; current materialized060010b9 bodies87be37c/87bd854 packed (need-bodies), no guessed empty array".into()),
        }
    }
    fn empty(&mut self,class:Class)->Result<Option<ArrayId>,String>{self.arena.statics(class).empty.read().ok_or_else(||"collection static items field producer missing".into())}
    fn items(&mut self,a:Option<ArrayId>)->Result<(),String>{self.arena.get(self.id)?.items.write(a);Ok(())}
    fn barrier(&mut self,_:Option<ArrayId>)->Result<(),String>{Ok(())}
}
impl<S:Sink> Battle<S>{
    pub(crate) fn native_construct_collection(&mut self,id:Id)->Result<(),String>{
        {}
        native::construct(&mut Host{arena:&mut self.collection_ctor_arena,id})
    }
}
