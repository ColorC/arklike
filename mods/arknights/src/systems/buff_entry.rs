//! Buff and Timer original entry adapters. Shared Buff class/patch cells are
//! the same records already consumed by modifiers, not another warm profile.
use crate::{ability_context::Reference,battle::{Battle},buff::BuffUid,
    buff_binding::{self,Handle,Known},buff_entry::{self as n,OnceHost,PropertyHost},event::Sink};
fn known<T:Copy>(v:Known<T>,name:&str)->Result<T,String>{
    v.read().ok_or_else(||format!("original {name} producer Host missing"))
}
struct Entry<'a,S:Sink>{b:&'a mut Battle<S>}
impl<S:Sink> OnceHost for Entry<'_,S>{
    fn once(&mut self,t:u32)->Result<u8,String>{
        known(self.b.buff_modifier.once.entry(t).or_default().clone(),&format!("method{t:08x} raw once byte"))
    }
    fn metadata(&mut self,slot:usize)->Result<(),String>{
        Err(format!("original metadata GOT{slot:x} usage23ca858 Host pending before once publication"))
    }
    fn publish_once(&mut self,t:u32,v:u8)->Result<(),String>{
        self.b.buff_modifier.once.entry(t).or_default().write(v);Ok(())
    }
}
impl<S:Sink> PropertyHost for Entry<'_,S>{
    fn class(&mut self,container:bool)->Result<Option<Handle>,String>{
        let f=if container{self.b.buff_modifier.container_class.clone()}else{self.b.buff_modifier.buff_class.clone()};
        known(f,if container{"BuffContainer class GOTc727b80"}else{"Buff class GOTc60a218"})
    }
    fn initialized(&mut self,c:Handle)->Result<i32,String>{
        known(self.b.controller_life.dictionaries.class(c).initialized,"Il2CppClass initialized+e0")
    }
    fn initialize(&mut self,c:Handle)->Result<(),String>{
        crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)
    }
    fn statics(&mut self,c:Handle)->Result<Option<Handle>,String>{
        known(self.b.controller_life.dictionaries.class(c).static_fields,"Il2CppClass static storage+b8")
    }
    fn patch(&mut self,s:Handle,o:u32)->Result<Option<Handle>,String>{
        let cell=self.b.buff_modifier.patches.get(&(s,o)).ok_or("original independent static patch cell unproduced")?;
        known(cell.clone(),"independent static patch reference")
    }
}
struct Owner<'a,S:Sink>{b:&'a mut Battle<S>,buff:BuffUid}
impl<S:Sink> buff_binding::OwnerHost for Owner<'_,S>{
    fn enter(&mut self)->Result<(),String>{self.b.native_buff_method_entry(n::OWNER)}
    fn container(&mut self)->Result<Option<Handle>,String>{
        known(self.b.buff_bindings.buff(self.buff)?.container,"Buff container+10")
    }
    fn enter_container(&mut self,_:Handle)->Result<(),String>{self.b.native_buff_method_entry(n::CONTAINER_OWNER)}
    fn owner(&mut self,c:Handle)->Result<Option<Reference>,String>{
        known(self.b.buff_bindings.container_owner(c),"BuffContainer raw owner+10")
    }
}
impl<S:Sink> Battle<S>{
    pub(crate) fn native_buff_method_entry(&mut self,token:u32)->Result<(),String>{n::property(token,&mut Entry{b:self})}
    pub(crate) fn native_timer_method_entry(&mut self,token:u32)->Result<(),String>{n::once(token,&mut Entry{b:self})}
    pub(crate) fn native_buff_owner(&mut self,buff:BuffUid)->Result<Option<Reference>,String>{
        buff_binding::owner(&mut Owner{b:self,buff})
    }
    ///  full104B: same original getter for both Buff.get_owner and
    /// NewBuff. The latter already captured its own container receiver.
    pub(crate) fn native_container_owner(&mut self,c:Handle)->Result<Option<Reference>,String>{
        self.native_buff_method_entry(n::CONTAINER_OWNER)?;
        known(self.buff_bindings.container_owner(c),"BuffContainer raw owner+10")
    }
    pub(crate) fn native_buff_set_triggerable(&mut self,buff:BuffUid,v:u8)->Result<(),String>{
        {}
        self.native_buff_method_entry(n::TRIGGERABLE)?;
        //  on-disk C45-46/ARM25dd148..14c, after independent entry.
        self.buff_bindings.buff(buff)?.reset.timing.triggerable.write(v&1);Ok(())
    }
}
