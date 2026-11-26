//! Current81 AttackState._StartAttack consumer. StateNode and
//! Character/Ability implementations are supplied by their real Hosts.
use crate::character_attack::Object;

pub(crate) trait Host {
    ///  L33-38: the four method metadata preparations.
    fn prepare(&mut self)->Result<(),String>;
    /// L40-43: this method's own XLua +20; None proves no override.
    fn override_start(&mut self,first:bool)->Result<Option<bool>,String>;
    /// Each call is StateNode<...>.get_data at the SAME state
    /// receiver/closed MethodInfo, with its own class/rgctx requirements.
    /// This consumer does not implement that b-owned generic method.
    fn data(&mut self)->Result<Option<Object>,String>;
    fn mode_index(&mut self,character:Object)->Result<i32,String>;
    fn dialog_target(&mut self,character:Object)->Result<bool,String>;
    /// Actual virtual getter on the supplied receiver, including its own
    /// patch/class/override dispatch. No captured ReplacementField.
    fn attack(&mut self,character:Object)->Result<Option<Object>,String>;
    fn before(&mut self,character:Object,a:Option<Object>,combat:bool)->Result<bool,String>;
    /// Calls Character.CheckModeChangeBeforeAttack, INCLUDING its
    /// independent XLua+6e8/class gate; not an inline ordinary-only compare.
    fn mode_changed(&mut self,character:Object,old:i32)->Result<bool,String>;
    fn target(&mut self)->Result<Option<Object>,String>;
    fn allocate_callback(&mut self)->Result<Option<Object>,String>;
    /// Original delegate target is this AttackState, not a Character.
    fn construct_callback(&mut self,callback:Object)->Result<(),String>;
    fn cast(&mut self,a:Object,t:Option<Object>,callback:Object,first:bool)->Result<bool,String>;
    fn after(&mut self,character:Object,a:Object,combat:bool,reason:i32)->Result<(),String>;
}

fn nonnull(data:Option<Object>)->Result<Object,String>{
    data.ok_or("AttackState._StartAttack060129aa null StateNode.data Character".into())
}

pub(crate) fn start(first:bool,h:&mut impl Host)->Result<bool,String>{
    h.prepare()?;
    if let Some(value)=h.override_start(first)?{return Ok(value);}
    //  L45-56: independent reads for mode and dialog receivers.
    let character=nonnull(h.data()?)?;
    let mode=h.mode_index(character)?;
    let character=nonnull(h.data()?)?;
    if h.dialog_target(character)?{return Ok(false);}
    // L58-68: capture before receiver, then RE-READ getter receiver. The
    // getter/null/dispatch failure precedes the captured-before null check.
    let before_character=h.data()?;
    let getter_character=nonnull(h.data()?)?;
    // +0xaa0 -> slot150 -> Character.get_attack (virtual-dispatch).
    let before_ability=h.attack(getter_character)?;
    let before_character=nonnull(before_character)?;
    if !h.before(before_character,before_ability,false)?{return Ok(false);}
    // L72-75: fresh data AFTER callbacks; callee retains its own dispatch.
    let character=nonnull(h.data()?)?;
    if h.mode_changed(character,mode)?{return Ok(true);}
    // L77-88: target precedes fresh data/getter; allocate+construct the
    // delegate even if the returned attack is null. Keep failure prefixes.
    let target=h.target()?;
    let character=nonnull(h.data()?)?;
    let a=h.attack(character)?;
    let callback=h.allocate_callback()?.ok_or("AttackState._StartAttack null finish callback allocation")?;
    h.construct_callback(callback)?;
    let a=a.ok_or("AttackState._StartAttack null attack")?;
    // +0x350 -> slot33 -> Ability.CastToTarget; concrete override
    // AbilityStandard (virtual-dispatch). Real dispatch stays in the Host.
    if h.cast(a,target,callback,first)?{return Ok(true);}
    // L95-99: false cast reads data a SEVENTH time, retains casted ability.
    let character=nonnull(h.data()?)?;
    h.after(character,a,false,1)?;
    Ok(false)
}
