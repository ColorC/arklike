//! Character/0d dispatch. Host calls are fallible native receiver/
//! field boundaries, never synthesized skill/talent/BuffContainer success.
use crate::character_attack::Object;

pub(crate) trait Host {
    /// XLua branch: None proves no override; Some is its actual return value.
    fn override_before(&mut self,a:Option<Object>,combat:bool)->Result<Option<bool>,String>;
    /// True means the actual override handled OnAfterAttack.
    fn override_after(&mut self,a:Option<Object>,combat:bool,reason:i32)->Result<bool,String>;
    fn main_skill(&mut self)->Result<Option<Object>,String>;
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>;
    fn skill_before(&mut self,s:Object,a:Option<Object>,combat:bool)->Result<bool,String>;
    fn skill_after(&mut self,s:Object,a:Option<Object>,combat:bool,reason:i32)->Result<(),String>;
    fn controller(&mut self)->Result<Option<Object>,String>;
    fn controller_attack(&mut self,controller:Object)->Result<(),String>;
    fn current_ability(&mut self,combat:bool)->Result<Option<Object>,String>;
    /// Actual Unit.get_talents followed by the caller's shared count
    /// function. Unknown array/count is Err, not zero or an empty snapshot.
    fn talent_count(&mut self)->Result<i32,String>;
    /// Fresh Unit.get_talents and native array null/bounds checks EACH call.
    fn talent_at(&mut self,index:i32)->Result<Option<Object>,String>;
    fn current_mode(&mut self)->Result<Option<Object>,String>;
    fn root_or_valid_mode(&mut self,t:Object,mode:Option<Object>)->Result<bool,String>;
    fn talent_before(&mut self,t:Object,a:Option<Object>,combat:bool)->Result<bool,String>;
    fn talent_after(&mut self,t:Object,a:Option<Object>,combat:bool,reason:i32)->Result<(),String>;
    fn buff_container(&mut self)->Result<Option<Object>,String>;
    fn buffs_before(&mut self,container:Object)->Result<(),String>;
    fn buffs_after(&mut self,container:Object,a:Option<Object>)->Result<(),String>;
}

///  C L34-124 (SHA d453d7cc): skill receives ORIGINAL ability;
/// Controller.OnCharacterAtkOrCbt runs before a FRESH virtual getter.
/// The initial count is fixed, but both talent/array and currentMode are
/// reread in the loop, including a second array read after the predicate.
pub(crate) fn before(a:Option<Object>,combat:bool,h:&mut impl Host)->Result<bool,String>{
    if let Some(value)=h.override_before(a,combat)? {return Ok(value);}
    let skill=h.main_skill()?;
    if h.unity_not_null(skill)? {
        let skill=h.main_skill()?.ok_or("Character.OnBeforeAttack null main skill after Unity check")?;
        // +570 -> slot67 -> BasicSkill.OnBeforeAttack (virtual-dispatch).
        if !h.skill_before(skill,a,combat)? {return Ok(false);}
    }
    let controller=h.controller()?.ok_or("Character.OnBeforeAttack null BattleController")?;
    h.controller_attack(controller)?;
    // +aa0/150 attack or +a80/148 combat; don't reuse the caller's argument.
    let fresh=h.current_ability(combat)?;
    let count=h.talent_count()?;
    for i in 0..count {
        let talent=h.talent_at(i)?;
        // C L97: mode getter happens even if the talent is raw null.
        let mode=h.current_mode()?;
        let talent=talent.ok_or("Character.OnBeforeAttack null talent predicate receiver")?;
        if h.root_or_valid_mode(talent,mode)? {
            let talent=h.talent_at(i)?.ok_or("Character.OnBeforeAttack null talent callback receiver")?;
            // +2c0 -> slot24 -> BasicTalent.OnBeforeAttack.
            if !h.talent_before(talent,fresh,combat)? {return Ok(false);}
        }
    }
    let buffs=h.buff_container()?.ok_or("Character.OnBeforeAttack null BuffContainer")?;
    h.buffs_before(buffs)?;Ok(true)
}

///  C L34-98 (SHA b6e5661a): no Controller notification and no
/// fresh ability getter. Skill/talents receive the ORIGINAL ability/combat/
/// reason, then BuffContainer.OnAfterAttack receives only that ability.
pub(crate) fn after(a:Option<Object>,combat:bool,reason:i32,h:&mut impl Host)->Result<(),String>{
    if h.override_after(a,combat,reason)? {return Ok(());}
    let skill=h.main_skill()?;
    if h.unity_not_null(skill)? {
        let skill=h.main_skill()?.ok_or("Character.OnAfterAttack null main skill after Unity check")?;
        // +580 -> slot68 -> BasicSkill.OnAfterAttack (virtual-dispatch).
        h.skill_after(skill,a,combat,reason)?;
    }
    let count=h.talent_count()?;
    for i in 0..count {
        let talent=h.talent_at(i)?;
        let mode=h.current_mode()?;
        let talent=talent.ok_or("Character.OnAfterAttack null talent predicate receiver")?;
        if h.root_or_valid_mode(talent,mode)? {
            let talent=h.talent_at(i)?.ok_or("Character.OnAfterAttack null talent callback receiver")?;
            // +2d0 -> slot25 -> BasicTalent.OnAfterAttack.
            h.talent_after(talent,a,combat,reason)?;
        }
    }
    let buffs=h.buff_container()?.ok_or("Character.OnAfterAttack null BuffContainer")?;
    h.buffs_after(buffs,a)
}

pub(crate) fn before_runtime<S:crate::event::Sink>(battle:&mut crate::battle::Battle<S>,owner:crate::world::Uid,a:Option<Object>,combat:bool)->Result<bool,String>{
    {}
    before(a,combat,&mut Runtime{battle,owner})
}
pub(crate) fn after_runtime<S:crate::event::Sink>(battle:&mut crate::battle::Battle<S>,owner:crate::world::Uid,a:Option<Object>,combat:bool,reason:i32)->Result<(),String>{
    {}
    after(a,combat,reason,&mut Runtime{battle,owner})
}

/// 假设： Precise pending producers. No mainSkill=null, empty talents, fake Unity
/// identity, no-op callbacks or second b-owned lifecycle/Context is supplied.
struct Runtime<'a,S:crate::event::Sink>{battle:&'a mut crate::battle::Battle<S>,owner:crate::world::Uid}
impl<S:crate::event::Sink> Host for Runtime<'_,S>{
    fn override_before(&mut self,_:Option<Object>,_:bool)->Result<Option<bool>,String>{Err("Character.OnBeforeAttack0601290c class/XLua +6f0 dispatch state Host unproduced (A8305)".into())}
    fn override_after(&mut self,_:Option<Object>,_:bool,_:i32)->Result<bool,String>{Err("Character.OnAfterAttack0601290d class/XLua +6f8 dispatch state Host unproduced (A8305)".into())}
    fn main_skill(&mut self)->Result<Option<Object>,String>{Err("Character+3c0 mainSkill field producer Host unresolved; not replacement+3b8".into())}
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>{
        use crate::object_ptr::Host as _;
        let mut h=crate::object_ptr::Missing;h.unity_class()?;Ok(!h.unity_equal_null(o)?)
    }
    fn skill_before(&mut self,_:Object,_:Option<Object>,_:bool)->Result<bool,String>{Err("BasicSkill.OnBeforeAttack slot67 concrete main-skill receiver Host unresolved".into())}
    fn skill_after(&mut self,_:Object,_:Option<Object>,_:bool,_:i32)->Result<(),String>{Err("BasicSkill.OnAfterAttack slot68 concrete main-skill receiver Host unresolved".into())}
    fn controller(&mut self)->Result<Option<Object>,String>{Err("Character.OnBeforeAttack actual BattleController singleton receiver Host unresolved".into())}
    fn controller_attack(&mut self,_:Object)->Result<(),String>{Err("BattleController.OnCharacterAtkOrCbt0600fd06 receiver/event Host unresolved; consume b interface".into())}
    fn current_ability(&mut self,combat:bool)->Result<Option<Object>,String>{self.battle.native_character_current_ability(self.owner,combat)}
    fn talent_count(&mut self)->Result<i32,String>{Err("Unit.get_talents06012f32 actual array/shared count producer Host unresolved".into())}
    fn talent_at(&mut self,_:i32)->Result<Option<Object>,String>{Err("Unit.get_talents06012f32 fresh native array receiver/element Host unresolved".into())}
    fn current_mode(&mut self)->Result<Option<Object>,String>{Err("Unit.get_currentMode real currentMode+200 producer Host unresolved".into())}
    fn root_or_valid_mode(&mut self,_:Object,_:Option<Object>)->Result<bool,String>{Err("BasicTalent.CheckRootOrValidModeTalent06011e67 actual parent/current-mode Host unresolved".into())}
    fn talent_before(&mut self,_:Object,_:Option<Object>,_:bool)->Result<bool,String>{Err("BasicTalent.OnBeforeAttack slot24 concrete virtual receiver Host unresolved".into())}
    fn talent_after(&mut self,_:Object,_:Option<Object>,_:bool,_:i32)->Result<(),String>{Err("BasicTalent.OnAfterAttack slot25 concrete virtual receiver Host unresolved".into())}
    fn buff_container(&mut self)->Result<Option<Object>,String>{Err("Entity.get_buffContainer06010368 +168 actual field Host unresolved".into())}
    fn buffs_before(&mut self,_:Object)->Result<(),String>{Err("BuffContainer.OnBeforeAttack0600ff98 actual shared event/context Host unresolved".into())}
    fn buffs_after(&mut self,_:Object,_:Option<Object>)->Result<(),String>{Err("BuffContainer.OnAfterAttack0600ff99 actual shared event/context Host unresolved".into())}
}
