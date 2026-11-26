//! Shared Buff writer adapter. Old VM Ctx values are not native instances,
//! container fields, ObjectPtrs or a complete 240-byte Snapshot transport.
use crate::{ability_context::{Guard,Id,Reference,Snapshot,Pointer,PointerHost,NativePointers,StrictPointers},battle::{Battle},buff::BuffUid,buff_actions as native,event::Sink,nodes::Ev};
use std::num::NonZeroUsize;

/// Original wrapper arguments, independently read from each full current81
/// caller in buff-actions-source.json handler_argument_census (25 methods).
/// Not the enum ordinal of the interpreter's Ev. In particular OutputDamage
/// is11 and SkillFinish20; TargetKilled9 and OwnerPostBorn35 are different.
pub(crate) fn arguments(event:Ev)->(u32,bool){
    use Ev::*;
    match event{
        OutputModifier=>(8,true),OwnerKilledByMainTarget=>(29,true),
        GameOver=>(51,true), // Buff.OnGameOver: native event0x33, owner as TARGET.
        BuffStart=>(0,true),BuffFinish=>(1,true),BuffTrigger=>(2,true),
        BuffEnable=>(24,true),BuffDisable=>(25,true),BuffLateEnable=>(32,true),OwnerKilled=>(3,true),
        AfterOutputDamage=>(21,true),OwnerBlockeeChanged=>(37,true),
        CalculateDamage=>(14,false),BeforeAttack=>(26,true),
        BeingCalculateDamage=>(73,true), // Buff.OnBeingCalculateDamage L46-48: event0x49, setMeAsTarget=true (C22, fan rows only).
        OutputAtkOrHeal=>(22,true),
        OwnerDying=>(50,true), // Buff.OnOwnerDying: actual dying owner is TARGET.
        AbilityInterrupted=>(42,true), // Buff.OnAbilityInterrupted runs0x2a with setMeAsTarget=true.
        EnterMagicCircuit=>(48,true),LeaveMagicCircuit=>(49,true),
        BeforeDirectionChange=>(67,true),DirectionChanged=>(66,true), // Buff/.
        AbilityStart=>(16,true), // Buff / PC6cfea0.
        AbilityCastOnTarget=>(19,false), // Buff.OnAbilityCastOnTarget L47-49: event0x13, setMeAsTarget=false.
        AfterAttack=>(23,true), //  L45-49, not the Rust enum ordinal.
        BeforeApplyingModifier=>(5,true),
        AppliedModifier=>(7,true),OwnerFinish=>(4,true),BeforeTrySetHpZero=>(27,true),
        OwnerBorn=>(12,true),OwnerReachExit=>(34,true),OwnerRootTileChanged=>(44,true),
        OwnerMotionModeChanged=>(59,true),PostTrySetHpZero=>(82,true),TakeDamage=>(10,true),
        OutputDamage=>(11,true),TargetKilled=>(9,false),EvadeDamage=>(15,true),
        SkillStart=>(33,true),SkillFinish=>(20,true),OwnerPostBorn=>(35,true),ApplyingModifier=>(6,true),
        ApplyingSkippedModifier=>(41,true), // Buff.OnApplyingSkippedModifier: _IsActionValid/_RunActions(0x29, 1).
        OwnerOverlapped=>(55,false), // Buff.OnOwnerOverlapped: event0x37, setMeAsTarget=false.
        BeforeTrySetEpZero=>(46,true), // Buff.OnBeforeTrySetEpZero L41-43: event0x2e, setMeAsTarget=true.
        TakeEpDamage=>(68,true), // Buff.OnTakeEPDamage: _IsActionValid/_RunActions(0x44, 1) (D1, fan rows only).
        EpBreakStart=>(69,true),EpBreakFinish=>(70,true), // Buff.OnEPBreakStart (0x45, 1) / OnEPBreakFinish (0x46, 1).
        OtherBuffStart=>(36,true),OtherResistableBuffStart=>(45,true), //  /.
    }
}

struct Pointers{native:bool}
impl PointerHost for Pointers{
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{if self.native{NativePointers.resolve(p)}else{StrictPointers.resolve(p)}}
    fn make(&mut self,r:Reference)->Result<Pointer,String>{if self.native{NativePointers.make(r)}else{StrictPointers.make(r)}}
    fn make_null(&mut self)->Result<Pointer,String>{if self.native{NativePointers.make_null()}else{StrictPointers.make_null()}}
}
struct Host<'a,S:Sink>{battle:&'a mut Battle<S>,buff:BuffUid}
impl<S:Sink> Host<'_,S>{fn pointers(&self)->Pointers{Pointers{native:true}}}
impl<S:Sink> native::ContextHost for Host<'_,S>{
    type Container=NonZeroUsize;type Context=Id;
    fn enter_buff_getter(&mut self)->Result<(),String>{Ok(())} // ordinary non-hotfix method-entry profile
    fn container(&mut self)->Result<Option<NonZeroUsize>,String>{
        self.battle.buffs.insts.get(self.buff as usize).ok_or("Buff instance logical handle missing")?;
        {
            return self.battle.buff_bindings.buff(self.buff)?.container.read().ok_or_else(||"Buff.container+10 Reset field value unproduced (0600fe5e)".into());
        }

    }
    fn container_context(&mut self,_:NonZeroUsize)->Result<Option<Id>,String>{
        //  ASM L264-273: ordinary singleton -> Controller getter.
        // There is no new/private Context and no constructor reset here.
        self.battle.ability_context.current()
    }
}
impl<S:Sink> native::Host for Host<'_,S>{
    type Context=Id;type Guard=Guard;type Entity=Reference;type Tile=Reference;
    type Actions=NonZeroUsize;type Blackboard=Option<NonZeroUsize>;type Snapshot=Snapshot;
    fn enter(&mut self)->Result<(),String>{self.battle.native_buff_method_entry(crate::buff_entry::RUN_ACTIONS)} //  ARM25e30a8..312c, own once/E0/patch658.
    fn buff_context(&mut self)->Result<Option<Id>,String>{native::context(self)}
    fn begin(&mut self,id:Id)->Result<Guard,String>{let mut p=self.pointers();self.battle.ability_context.begin(id,&mut p)}
    fn set_buff(&mut self,g:&mut Guard)->Result<(),String>{
        let mut p=self.pointers();
        // Logical identity only. Wrap must still obtain real instanceUid /
        // type / Unity state; it never converts this index to a native UID.
        self.battle.ability_context.set_buff(g,Some(Reference::Buff{instance:self.buff}),&mut p)
    }
    fn source(&mut self)->Result<Option<Reference>,String>{
        {}
        let fields=self.battle.buff_bindings.buff(self.buff)?;
        crate::buff_binding::source(fields.source,false,&mut crate::object_ptr::Missing)
    }
    fn set_source(&mut self,g:&mut Guard,r:Option<Reference>)->Result<(),String>{let mut p=self.pointers();self.battle.ability_context.set_source(g,r,&mut p)}
    fn owner(&mut self)->Result<Option<Reference>,String>{
        {}
        self.battle.native_buff_owner(self.buff)
    }
    fn set_target(&mut self,g:&mut Guard,r:Option<Reference>)->Result<(),String>{let mut p=self.pointers();self.battle.ability_context.set_target(g,r,&mut p)}
    fn alive(&mut self,_:Reference)->Result<bool,String>{Err("Buff owner virtual+3c0 slot40 Entity.get_alive override Host missing".into())}
    fn root_tile(&mut self,_:Reference)->Result<Option<Reference>,String>{Err("Buff owner virtual+480 slot52 Entity.get_rootTile override Host missing".into())}
    fn set_tile(&mut self,g:&mut Guard,r:Option<Reference>)->Result<(),String>{let mut p=self.pointers();self.battle.ability_context.set_tile(g,r,&mut p)}
    fn actions(&mut self,event:u32)->Result<Option<NonZeroUsize>,String>{self.battle.native_buff_event_actions(self.buff,event)} //  ARM25e3238..325c, same actual array as LoadActions.
    fn controller_context(&mut self)->Result<Option<Id>,String>{self.battle.ability_context.current()}
    fn snapshot(&mut self,id:Id)->Result<Snapshot,String>{let mut p=self.pointers();self.battle.ability_context.get(id)?.snapshot(&mut p)}
    fn blackboard(&mut self)->Result<Option<NonZeroUsize>,String>{
        //  original raw field+b8; known null remains a null argument.
        {return self.battle.native_buff_blackboard(self.buff)}

    }
    fn run_actions(&mut self,_:Option<NonZeroUsize>,_:i32,_:Option<NonZeroUsize>,_:&mut Snapshot)->Result<bool,String>{Err("Buff ActionUtil06018906 actual list/BB/Snapshot adapter Host missing".into())}
    fn dispose(&mut self,g:&mut Guard)->Result<(),String>{let mut p=self.pointers();self.battle.ability_context.dispose(g,&mut p)}
}
impl<S:Sink> Battle<S>{
    pub(crate) fn native_buff_run_actions(&mut self,buff:BuffUid,event:Ev)->Result<Snapshot,String>{
        {return Err("Buff writer explicit 已删除的旧路径 disabled".into());}

    }
    pub(crate) fn run_buff_event_list(&mut self,buff:BuffUid,event:Ev,cx:&crate::systems::nodes::Ctx,ops:&[crate::nodes::Op])->bool{
        {self.casting_bind_live_ability_values(buff);self.run_list(cx,ops)}
    }
    /// All existing Buff graph entry sites use the same selector. No retry
    /// through run_list on a missing native instance/snapshot dependency.
    pub(crate) fn dispatch_native_buff_actions(&mut self,buff:BuffUid,event:Ev)->bool{
        let result=self.native_buff_run_actions(buff,event);
        let error=match result{
            Err(e)=>e,
            Ok(_)=>"Buff native returned Snapshot/caller output transport Host missing".into(),
        };
        self.refuse(crate::backend::Mech::Component,format!("Buff._RunActions0600fee9 buff={buff} event={event:?}: {error}"));
        false
    }
}
