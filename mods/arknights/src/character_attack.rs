//! Current81 Character replacement/attack control flow. Ordinary methods;
//! instance producers, Unity comparisons and shared Ability life are Hosts.
use std::{cell::Cell,rc::Rc};
use crate::ability_context::Reference;
pub(crate) type Object=Reference;

/// Character+3b8, IReplacement. Unproduced is NOT a known null reference.
/// Clones identify the same field across callbacks; no borrow spans a Host.
#[derive(Clone,Debug,Default)]
pub(crate) struct ReplacementField(Rc<Cell<Option<Option<Object>>>>);
impl ReplacementField {
    pub fn read(&self)->Result<Option<Object>,String>{self.0.get().ok_or(
        "Character+3b8 IReplacement field producer Host missing (0601284c/060128e9)".into())}
    /// Requires the actual writer/initial-field producer. M1 allocation
    /// publishes known None; successful ordinary replacement skill use
    /// publishes its logical binding. Neither implies a native instance Host.
    pub fn publish(&self,value:Option<Object>){self.0.set(Some(value));}

    ///  L45-56: provider present returns get_ability even if null.
    /// Never use a Default/S1/armed-buff substitute for this interface.
    pub fn attack(&self,h:&mut impl Host)->Result<Option<Object>,String>{
        match self.read()?{Some(p)=>h.provider_ability(p),None=>h.base_attack()}
    }
    ///  L45-56, +a80/slot148 get_combat (virtual-dispatch): SAME provider
    /// ability; only a null provider delegates to Unit.get_combat.
    pub fn combat(&self,h:&mut impl Host)->Result<Option<Object>,String>{
        match self.read()?{Some(p)=>h.provider_ability(p),None=>h.base_combat()}
    }
    ///  L47-120: test first provider trigger with Unity != null; on true,
    /// reread provider and getter. A second null is returned, not a fallback.
    pub fn trigger(&self,h:&mut impl Host)->Result<Option<Object>,String>{
        if let Some(p)=self.read()? {
            let trigger=h.provider_trigger(p)?;
            if h.unity_not_null(trigger)? {
                let p=self.read()?.ok_or("Character.get_attackTrigger provider became null")?;
                return h.provider_trigger(p);
            }
        }
        h.base_trigger()
    }
    ///  L41 raw managed-interface identity, not Unity Equals/UID/alive.
    pub fn is_current(&self,p:Option<Object>)->Result<bool,String>{Ok(self.read()?==p)}

    ///  L45-121: get old ability BEFORE clearing; clear BEFORE reading
    /// current combat/attack. Each Unity test and second getter is retained.
    /// Errors keep exactly the preceding field writes and lifecycle calls.
    pub fn clear(&self,h:&mut impl Host)->Result<(),String>{
        let Some(p)=self.read()? else{return Ok(());};
        let old=h.provider_ability(p)?;
        self.publish(None);
        let combat=self.combat(h)?;
        if h.unity_not_null(combat)? {
            let combat=self.combat(h)?.ok_or("Character.ClearReplacement null combat after Unity test")?;
            h.match_cooldown(combat,old,false)?;
        }
        let attack=self.attack(h)?;
        if h.unity_not_null(attack)? {
            let attack=self.attack(h)?.ok_or("Character.ClearReplacement null attack after Unity test")?;
            h.match_cooldown(attack,old,false)?;
        }
        if h.unity_not_null(old)? {
            h.detach(old.ok_or("Character.ClearReplacement null old ability after Unity test")?)?;
        }
        Ok(())
    }
    ///  L43-94: Clear; store supplied provider (including null); get its
    /// ability and Attach. A failing getter/Attach does not undo the store.
    pub fn register(&self,p:Option<Object>,h:&mut impl Host)->Result<(),String>{
        self.clear(h)?;self.publish(p);
        let p=p.ok_or("Character.RegisterReplacement null provider")?;
        let a=h.provider_ability(p)?.ok_or("Character.RegisterReplacement null ability")?;
        h.attach(a)
    }
    ///  L39-43: mismatching managed refs do not read ability or Clear.
    pub fn unregister(&self,p:Option<Object>,h:&mut impl Host)->Result<(),String>{
        if self.is_current(p)?{self.clear(h)?;}Ok(())
    }
    ///  L46-115 ordinary: HasAttack -> CanUseAtkOrCbt -> virtual
    /// +aa0/slot150 get_attack -> +270/slot19 get_isReady. Hook return and
    /// out bool are distinct; false hook return discards its out value.
    pub fn search(&self,h:&mut impl Host)->Result<bool,String>{
        if !h.has_attack()?{return Ok(false);}
        if !h.can_use_attack_or_combat()?{return Ok(false);}
        let a=self.attack(h)?.ok_or("Character._SearchAttackTarget null attack")?;
        if !h.is_ready(a)?{return Ok(false);}
        if let Some(p)=self.read()? {
            let (handled,found)=h.hook_search(p)?;
            if handled{return Ok(found);}
        }
        let t=self.trigger(h)?.ok_or("Character._SearchAttackTarget null trigger")?;
        // +ab0/slot151 get_attackTrigger; +210/slot13 TargetTrigger.Search.
        h.search_trigger(t,false)
    }

}

/// Methods are semantic dependencies, not guessed booleans or fake native
/// pointers. Reference is the common logical object identity type; it is
/// never a native instanceUid. Shared Ability/Unity implementations belong
/// to b, and a caller must propagate their unavailable receiver/field Host.
pub(crate) trait Host {
    fn provider_ability(&mut self,p:Object)->Result<Option<Object>,String>;
    fn provider_trigger(&mut self,p:Object)->Result<Option<Object>,String>;
    fn base_attack(&mut self)->Result<Option<Object>,String>;
    fn base_trigger(&mut self)->Result<Option<Object>,String>;
    fn base_combat(&mut self)->Result<Option<Object>,String>;
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>;
    fn attach(&mut self,a:Object)->Result<(),String>;
    fn detach(&mut self,a:Object)->Result<(),String>;
    fn match_cooldown(&mut self,a:Object,old:Option<Object>,reset_period:bool)->Result<(),String>;
    fn has_attack(&mut self)->Result<bool,String>;
    fn can_use_attack_or_combat(&mut self)->Result<bool,String>;
    fn is_ready(&mut self,a:Object)->Result<bool,String>;
    fn hook_search(&mut self,p:Object)->Result<(bool,bool),String>;
    fn search_trigger(&mut self,t:Object,force:bool)->Result<bool,String>;

}

impl<S:crate::event::Sink> crate::battle::Battle<S>{
    /// Fresh Character virtual getter for the own-class event dispatcher;
    /// never reconstruct an Ability reference from world attack timings.
    pub(crate) fn native_character_current_ability(&mut self,uid:crate::world::Uid,combat:bool)->Result<Option<Object>,String>{
        let field=self.world.character_replacement.get(uid as usize).cloned().ok_or("Character replacement field slot missing")?;
        let mut h=Runtime{battle:self,owner:uid};
        if combat {field.combat(&mut h)} else {field.attack(&mut h)}
    }
    /// Existing Character attack-enter caller only. Complete native
    /// Character/FSM/UnitMode construction remains a separate dependency.
    pub(crate) fn native_character_attack_enter(&mut self,uid:crate::world::Uid)->bool{
        let Some(field)=self.world.character_replacement.get(uid as usize).cloned() else{
            self.refuse(crate::backend::Mech::OperatorHitTiming,"Character replacement field slot missing".into());return false;
        };
        let mut h=Runtime{battle:self,owner:uid};
        let result=field.search(&mut h).and_then(|found|if found{
            // Current entry-state/firstAttack producer is not reconstructed
            // from op_state numbers. A missing value fails BEFORE _StartAttack.
            let first=h.first_attack()?;crate::character_attack_state::start(first,&mut h)
        }else{Ok(false)});
        match result{
            Ok(value)=>value,
            Err(why)=>{let id=h.battle.world.unit_meta[uid as usize].id.clone();
                h.battle.refuse(crate::backend::Mech::OperatorHitTiming,format!("{id}: {why}"));false}
        }
    }
}

/// No native receiver/field is inferred from an authored asset, armed buff,
/// shared world attack timer, UID or alive. These are PRECISE pending Hosts,
/// not missing-body claims. Publishing an initialized field does not imply
/// that its returned Ability/UnitMode or shared lifecycle has been produced.
struct Runtime<'a,S:crate::event::Sink>{battle:&'a mut crate::battle::Battle<S>,owner:crate::world::Uid}
impl<S:crate::event::Sink> Runtime<'_,S>{
    fn first_attack(&self)->Result<bool,String>{Err("AttackState.OnEnter/current native FSM firstAttack producer Host unresolved (060129aa)".into())}
    fn character_owner(&self,_:Object)->Result<crate::world::Uid,String>{
        Err("AttackState supplied Character reference -> actual runtime owner mapping Host unproduced (A8501); never assume entry owner identity".into())
    }
}
impl<S:crate::event::Sink> Host for Runtime<'_,S>{
    fn provider_ability(&mut self,_:Object)->Result<Option<Object>,String>{Err("IReplacement.get_ability concrete Skill/Talent ability-field producer Host unresolved (060129f4/06011bb7)".into())}
    fn provider_trigger(&mut self,_:Object)->Result<Option<Object>,String>{Err("IReplacement.get_trigger concrete Skill/Talent trigger-field producer Host unresolved (060129f5)".into())}
    fn base_attack(&mut self)->Result<Option<Object>,String>{Err("Unit.get_attack current UnitMode/_attack runtime instance Host unresolved (06012f04)".into())}
    fn base_combat(&mut self)->Result<Option<Object>,String>{Err("Unit.get_combat current UnitMode/_combat runtime instance Host unresolved (06012f02)".into())}
    fn base_trigger(&mut self)->Result<Option<Object>,String>{Err("Unit.get_attackTrigger current UnitMode/_attackTrigger runtime instance Host unresolved (06012f06)".into())}
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>{
        // Core complete112B: class init, CompareBaseObjects, negate.
        // Consume b's fallible Unity class/equality dependencies, not UID/alive.
        use crate::object_ptr::Host as _;
        let mut h=crate::object_ptr::Missing;h.unity_class()?;Ok(!h.unity_equal_null(o)?)
    }
    fn attach(&mut self,_:Object)->Result<(),String>{Err(format!("Character.RegisterReplacement -> Ability.Attach0600f658 concrete receiver/owner {} lifecycle Host unresolved",self.owner))}
    fn detach(&mut self,_:Object)->Result<(),String>{Err("Character.ClearReplacement -> Ability.Detach0600f659 concrete receiver lifecycle Host unresolved".into())}
    fn match_cooldown(&mut self,_:Object,_:Option<Object>,_:bool)->Result<(),String>{Err("Ability.UpdateCooldownToMatch0600f667 per-instance timer/Unity Host unresolved; world.attack timer is not that instance".into())}
    fn has_attack(&mut self)->Result<bool,String>{Err("Unit.get_hasAttack06012f05 -> UnitMode.get_hasAttack06012ffe: currentMode+200/_attack+40 runtime instance/Unity Host unresolved".into())}
    fn can_use_attack_or_combat(&mut self)->Result<bool,String>{Err("Entity.canUseAtkOrCbt06010372 actual getter/Attributes lifecycle Host unresolved".into())}
    fn is_ready(&mut self,_:Object)->Result<bool,String>{Err("Ability.get_isReady0600f63f selected-instance state Host unresolved".into())}
    fn hook_search(&mut self,_:Object)->Result<(bool,bool),String>{Err("IReplacement.TryHookSearchTarget060129f6 concrete Skill/Talent receiver Host unresolved".into())}
    fn search_trigger(&mut self,_:Object,_:bool)->Result<bool,String>{Err("TargetTrigger.Search actual selected trigger instance Host unresolved (060126e1); authored NeverTrigger is not an instance producer".into())}

}

// 假设： The original consumer now rereads StateNode.data and
// forwards each actual receiver. Concrete StateNode/class/rgctx and object
// identity producers are still missing, never inferred from this World UID.
impl<S:crate::event::Sink> crate::character_attack_state::Host for Runtime<'_,S>{
    fn prepare(&mut self)->Result<(),String>{Err("AttackState._StartAttack060129aa four metadata preparations Host unproduced (A8501)".into())}
    fn override_start(&mut self,_:bool)->Result<Option<bool>,String>{Err("AttackState._StartAttack060129aa own XLua+20 dispatch Host unproduced".into())}
    fn data(&mut self)->Result<Option<Object>,String>{Err("StateNode.get_data0600822e actual closed receiver/rgctx/field Host unproduced; consume b interface, never cache Character (A8501)".into())}
    fn mode_index(&mut self,_:Object)->Result<i32,String>{Err("Unit.get_currentModeIndex06012efc actual supplied Character receiver Host unproduced".into())}
    fn dialog_target(&mut self,_:Object)->Result<bool,String>{Err("Entity.get_isDialogTarget actual supplied Character receiver/Attributes Host unproduced".into())}
    fn attack(&mut self,_:Object)->Result<Option<Object>,String>{Err("Character.get_attack0601284c slot150 actual supplied receiver/virtual/class/patch Host unproduced".into())}
    fn before(&mut self,c:Object,a:Option<Object>,combat:bool)->Result<bool,String>{
        let owner=self.character_owner(c)?;
        crate::character_attack_events::before_runtime(self.battle,owner,a,combat)
    }
    fn mode_changed(&mut self,_:Object,_:i32)->Result<bool,String>{Err("Character.CheckModeChangeBeforeAttack0601290b actual receiver/class/XLua+6e8 Host unproduced".into())}
    fn target(&mut self)->Result<Option<Object>,String>{Err("AttackState._GetTarget native trigger/ObjectPtr target field Host unresolved".into())}
    fn allocate_callback(&mut self)->Result<Option<Object>,String>{Err("AttackState FinishCallbackDelegate managed allocation Host unproduced".into())}
    fn construct_callback(&mut self,_:Object)->Result<(),String>{Err("AttackState._OnAttackFinished060129ae delegate constructor/actual state receiver Host unproduced".into())}
    fn cast(&mut self,_:Object,_:Option<Object>,_:Object,_:bool)->Result<bool,String>{Err("Ability.CastToTarget slot33 supplied concrete receiver/native owner/Context Host unresolved; consume b interface".into())}
    fn after(&mut self,c:Object,a:Object,combat:bool,reason:i32)->Result<(),String>{
        let owner=self.character_owner(c)?;
        crate::character_attack_events::after_runtime(self.battle,owner,Some(a),combat,reason)
    }
}
