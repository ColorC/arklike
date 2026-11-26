//! Producer interfaces for the actual container caller; never called lazily
//! by AddBuff to invent Entity birth or a container from by_owner.
use crate::{ability_context::Reference,battle::{Battle},buff_binding::Handle,buff_container::{self as native,Role,Wrapper},event::Sink};

struct Setter {field:crate::buff_binding::Known<Option<Reference>>}
impl native::SetterHost for Setter{
    fn patch(&mut self,_:Option<Reference>)->Result<bool,String>{Ok(false)} // explicit ordinary/non-hotfix profile
    fn write(&mut self,r:Option<Reference>)->Result<(),String>{self.field.write(r);Ok(())}
    fn barrier(&mut self)->Result<(),String>{Ok(())} // Rust field model, not native GC/ABI completion
}
struct Host<'a,S:Sink>{battle:&'a mut Battle<S>,this:Handle,list:Option<Handle>}
impl<S:Sink> native::WrapperHost for Host<'_,S>{
    fn metadata(&mut self,_:Wrapper)->Result<(),String>{Ok(())} // current method identities verified; ordinary profile
    fn generic_base(&mut self)->Result<(),String>{
        // Actual MethodSpec c721a10 -> materialized87aa404. Cannot construct
        // the first pool from a Vec<BuffUid>, a null class or a guessed rgctx.
        native::double(self)
    }
    fn late_hook(&mut self,_:Wrapper)->Result<(),String>{Ok(())} // ordinary profile; kernel exposes independent late hooks
}
impl<S:Sink> native::DoubleHost for Host<'_,S>{
    type Object=crate::collection_ctor::Id;type Bridge=Handle;
    fn allocate(&mut self,p:native::Part)->Result<Option<Self::Object>,String>{
        {}
        use crate::collection_ctor::{Kind,Element};
        let (k,e)=match p{native::Part::ForwardPool=>(Kind::Stack,Element::ForwardBuffEnumerator),native::Part::BackwardPool=>(Kind::Stack,Element::BackwardBuffEnumerator),_=>(Kind::List,Element::BuffPtr)};
        Ok(Some(self.battle.collection_ctor_arena.allocate(k,e)))
    }
    fn construct(&mut self,p:native::Part,id:Self::Object)->Result<(),String>{self.battle.native_construct_collection(id).map_err(|e|format!("DoubleBufferedList.ctor87aa404 {p:?}: {e}"))}
    fn publish(&mut self,p:native::Part,id:Self::Object)->Result<(),String>{
        let list=self.list.ok_or("DoubleBufferedList source child this missing")?;
        self.battle.buff_container_arena.double_fields(list)?.field(p).write(Some(id));Ok(())
    }
    fn barrier(&mut self,_:native::Part)->Result<(),String>{Ok(())} // logical fields retain typed arena IDs
    fn object_ctor(&mut self)->Result<(),String>{Ok(())} // mscorlib stable4B RET, source evidence
    fn late_patch_bridge(&mut self)->Result<Option<Handle>,String>{Err("DoubleBufferedList actual initialized generic class/generic ctor XLua bridge+18 field Host missing".into())}
    fn session_start(&mut self,_:Handle)->Result<(),String>{Err("DoubleBufferedList generic ctor XLua InvokeSessionStart Host missing".into())}
    fn input_this(&mut self,_:Handle)->Result<(),String>{Err("DoubleBufferedList generic ctor XLua InParam(this) Host missing".into())}
    fn invoke(&mut self,_:Handle,_:i32)->Result<(),String>{Err("DoubleBufferedList generic ctor XLua Invoke(nRet=0) Host missing".into())}
    fn session_end(&mut self,_:Handle)->Result<(),String>{Err("DoubleBufferedList generic ctor XLua InvokeSessionEnd Host missing".into())}
}
impl<S:Sink> native::Host for Host<'_,S>{
    type Collection=Handle;
    fn metadata(&mut self)->Result<(),String>{Ok(())}
    fn allocate(&mut self,r:Role)->Result<Option<Handle>,String>{
        let id=self.battle.buff_container_arena.allocate(r);Ok(Some(id))
    }
    fn construct(&mut self,r:Role,id:Handle)->Result<(),String>{
        if self.battle.buff_container_arena.role(id)?!=r{return Err("BuffContainer child kind mismatch".into());}
        match r{
            Role::Buffs=>{self.list=Some(id);native::sorted(self)},
            Role::Overrides=>Err("BuffContainer Dictionary<string,OverrideGroup>.ctor85f157c real rgctx/default comparer Host missing (not a guessed empty map)".into()),
            Role::Uids=>Err("BuffContainer Dictionary<uint,Buff>.ctor87019c8 real rgctx/default comparer Host missing".into()),
        }
    }
    fn publish(&mut self,r:Role,id:Handle)->Result<(),String>{self.battle.buff_bindings.container_fields(self.this).collection(r).write(Some(id));Ok(())}
    fn barrier(&mut self,_:Role)->Result<(),String>{Ok(())}
    fn object_ctor(&mut self)->Result<(),String>{Ok(())} // proven Object.ctor RET, not an assumed empty callback
    fn set_owner(&mut self,r:Option<Reference>)->Result<(),String>{self.battle.native_container_set_owner(self.this,r)}
    fn late_hook(&mut self,_:Option<Reference>)->Result<(),String>{Ok(())} // explicit ordinary profile only
}
impl<S:Sink> Battle<S>{
    pub(crate) fn native_container_set_owner(&mut self,this:Handle,owner:Option<Reference>)->Result<(),String>{
        {}
        let field=self.buff_bindings.container_owner(this);native::set_owner(owner,&mut Setter{field})
    }
    /// This is the.ctor body for an independently established non-null this.
    /// It does not synthesize Entity.container, a native address or an UID.
    pub(crate) fn native_construct_buff_container(&mut self,this:Handle,owner:Option<Reference>)->Result<(),String>{
        {}
        native::construct(owner,&mut Host{battle:self,this,list:None})
    }
    ///  C L64-66 first reads +18 then GetInversedEnumerator. A null
    /// list raises; an unproduced/nonnull list cannot be presumed empty.
    pub(crate) fn native_container_check_finished(&mut self,this:Handle)->Result<(),String>{
        let list=self.buff_bindings.container_fields(this).buffs.read().ok_or(
            "BuffContainer.ctor0600ff23 sorted double-buffered list+18 field producer Host missing")?
            .ok_or("BuffContainer._CheckFinishedBuffs0600ff57 null m_buffs+18")?;
        let _=list;
        Err("BuffContainer._CheckFinishedBuffs0600ff57 actual GetInversedEnumerator/Lock/finished/override-remove Host missing (native list, not by_owner)".into())
    }
}
