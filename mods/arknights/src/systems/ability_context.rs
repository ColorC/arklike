//! Shared Context consumer and Controller field initializer subchain.
//! Missing ambient writer scope and nonnull ObjectPtr dependencies stay errors.
use crate::{ability_context::{Guard,Id,Reference,Snapshot,StrictPointers,NativePointers,Pointer,PointerHost},battle::Battle,event::Sink};

#[derive(Clone,Copy)]
pub(crate) enum Owner {
    Common{owner:u32,ability:usize},
    Active{owner:u32,skill:usize,input:&'static crate::active_buff_lifetime::Input},
}
impl Owner {
    fn label(self)->&'static str{match self{Self::Common{..}=>"Common",Self::Active{..}=>"ActiveBuff"}}
    fn reference(self)->Reference{match self{
        Self::Common{owner,ability}=>Reference::Ability{owner,index:ability,enemy_skill:false},
        Self::Active{owner,skill,..}=>Reference::Ability{owner,index:skill,enemy_skill:true},
    }}
}
struct ActionHost<'a,S:Sink>{battle:&'a mut Battle<S>,owner:Owner}
struct Pointers{native:bool}
impl PointerHost for Pointers{
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{
        if self.native{NativePointers.resolve(p)}else{StrictPointers.resolve(p)}
    }
    fn make(&mut self,r:Reference)->Result<Pointer,String>{
        if self.native{NativePointers.make(r)}else{StrictPointers.make(r)}
    }
    fn make_null(&mut self)->Result<Pointer,String>{
        if self.native{NativePointers.make_null()}else{StrictPointers.make_null()}
    }
}
impl<S:Sink> ActionHost<'_,S>{
    fn pointers(&self)->Pointers{Pointers{native:true}}
}
impl<S:Sink> crate::standard_actions::Host for ActionHost<'_,S>{
    type Context=Id;type Guard=Guard;type Entity=Reference;
    type Actions=std::num::NonZeroUsize;type Blackboard=Option<std::num::NonZeroUsize>;type Snapshot=Snapshot;
    fn context(&mut self)->Result<Option<Id>,String>{
        // Ability -> singleton -> Controller +88
        // (controller-context-source.asm L889-892).
        // Store.current distinguishes unproduced from a KNOWN null field.
        self.battle.ability_context.current().map_err(|e|format!("{} {e}",self.owner.label()))
    }
    fn begin_guard(&mut self,c:Id)->Result<Guard,String>{let mut p=self.pointers();self.battle.ability_context.begin(c,&mut p)}
    fn set_ability(&mut self,g:&mut Guard)->Result<(),String>{
        let mut p=self.pointers();self.battle.ability_context.set_ability(g,Some(self.owner.reference()),&mut p)
    }
    fn owner_source(&mut self)->Result<Option<Reference>,String>{
        // OnEvent ARM25572e8 uses the original +50 ObjectPtr, not the
        // live-owner predicate. Native instance-ID/Unity producers remain
        // required even after the Context methods themselves are hosted.
        {
            if let Owner::Active{owner,skill,..}=self.owner{
                let mut field=self.battle.active_buff_options.get(&(owner,skill)).map(|s|s.owner_pointer.clone())
                    .ok_or("ActiveBuff Ability owner+50 ObjectPtr field producer Host missing (0600f655)")?;
                // Actual MethodSpec is Lock, VA7af8340.
                return crate::object_ptr::lock_receiver(&mut field,&mut crate::object_ptr::Missing);
            }
        }
        Err(format!("{} Ability owner ObjectPtr/instanceID producer Host missing (7af8340)",self.owner.label()))
    }
    fn set_source(&mut self,g:&mut Guard,s:Option<Reference>)->Result<(),String>{
        let mut p=self.pointers();self.battle.ability_context.set_source(g,s,&mut p)
    }
    fn actions(&mut self,_:i32)->Result<Option<Self::Actions>,String>{
        match self.owner{
            Owner::Common{owner,ability}=>{
                let t=self.battle.comp_tpl(owner).ok_or("Common action getter owner missing")?;
                if ability>=self.battle.comp_n(t)||!matches!(self.battle.comp_ability(t,ability).kind,crate::component::CKind::CommonAnimated{..}){
                    return Err("Common concrete GetEventActions receiver missing".into());
                }
                // +5f0 slot75 -> EmptyAnimated, full120B
                // ARM2e3c770..7e8 ordinary returns its zero hotfix pointer.
                Ok(None)
            }
            Owner::Active{input,..}=>{
                if !crate::active_buff::has_plain_event_list(input){return Err("ActiveBuff concrete event getter receiver missing".into());}
                // +5f0 slot75 -> ActiveBuff, full120B
                // ARM2e5ef24..f98 ordinary likewise returns null.
                Ok(None)
            }
        }
    }
    fn snapshot(&mut self,c:Id)->Result<Snapshot,String>{let mut p=self.pointers();self.battle.ability_context.get(c)?.snapshot(&mut p)}
    fn blackboard(&mut self)->Result<Self::Blackboard,String>{Err("Native Ability.blackboard reference producer Host missing (0600f62f)".into())}
    fn run(&mut self,_:Self::Actions,_:i32,_:Self::Blackboard,_:&mut Snapshot)->Result<bool,String>{Err("Native non-null ActionUtil.RunActions concrete list Host missing (06018906)".into())}
    fn dispose(&mut self,g:&mut Guard)->Result<(),String>{let mut p=self.pointers();self.battle.ability_context.dispose(g,&mut p)}
}
struct ControllerFieldHost<'a>{store:&'a mut crate::ability_context::Store}
//  ASM L296-307: one allocation, ctor, then publication in the same
// per-Battle store consumed above. No per-ability/private Context is created.
impl crate::controller_context::Host for ControllerFieldHost<'_>{
    type Context=Id;
    fn allocate(&mut self)->Result<Option<Id>,String>{Ok(Some(self.store.allocate()))}
    fn construct(&mut self,id:Id)->Result<(),String>{self.store.get_mut(id)?.construct_in_place();Ok(())}
    fn assign_field(&mut self,id:Id)->Result<(),String>{self.store.assign_controller_field(id)}
}
impl<S:Sink> Battle<S>{
    pub(crate) fn initialize_controller_context_field(&mut self)->Result<(),String>{
        {}
        crate::controller_context::initialize(&mut ControllerFieldHost{store:&mut self.ability_context})
    }
    pub(crate) fn native_ability_event_actions(&mut self,event:i32,owner:Owner)->Result<(),String>{
        {}
        crate::standard_actions::run(event,&mut ActionHost{battle:self,owner})
    }
}
