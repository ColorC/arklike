//! AbilityStandard.OnEvent's true-action branch, including guard cleanup.

pub trait Host {
    type Context: Copy;
    type Guard;
    type Entity;
    type Actions;
    type Blackboard;
    type Snapshot;
    fn context(&mut self) -> Result<Option<Self::Context>, String>;
    fn begin_guard(&mut self, context: Self::Context) -> Result<Self::Guard, String>;
    fn set_ability(&mut self, guard: &mut Self::Guard) -> Result<(), String>;
    /// Resolve the original ability's owner ObjectPtr. Known null is a
    /// valid source value; unknown does not become null or owner.isAlive.
    fn owner_source(&mut self) -> Result<Option<Self::Entity>, String>;
    fn set_source(&mut self, guard: &mut Self::Guard, source: Option<Self::Entity>) -> Result<(), String>;
    fn actions(&mut self, event: i32) -> Result<Option<Self::Actions>, String>;
    fn snapshot(&mut self, context: Self::Context) -> Result<Self::Snapshot, String>;
    fn blackboard(&mut self) -> Result<Self::Blackboard, String>;
    fn run(&mut self, actions: Self::Actions, action_type: i32,
        blackboard: Self::Blackboard, snapshot: &mut Self::Snapshot) -> Result<bool, String>;
    fn dispose(&mut self, guard: &mut Self::Guard) -> Result<(), String>;
}

///  L48-69 / ARM25572b8..2557384: a null action list still
/// requires Context, DuplicateAll, ability/source writes and Dispose.
/// Non-null (even empty) lists reread Context, snapshot, then blackboard/run.
pub fn run(event: i32, h: &mut impl Host) -> Result<(), String> {
    let context=h.context()?.ok_or("Standard.OnEvent null Context before BeginChangeGard")?;
    // Begin is outside the protected region. A partial DuplicateAll failure
    // does not invent a successful guard or a matching PopAll.
    let mut guard=h.begin_guard(context)?;
    let result=(||{
        h.set_ability(&mut guard)?;
        let source=h.owner_source()?;
        h.set_source(&mut guard,source)?;
        if let Some(actions)=h.actions(event)? {
            let context=h.context()?.ok_or("Standard.OnEvent null Context before TakeSnapshot")?;
            let mut snapshot=h.snapshot(context)?;
            let board=h.blackboard()?;
            //  returns bool; OnEvent ignores it, including false.
            h.run(actions,2,board,&mut snapshot)?;
        }
        Ok(())
    })();
    // Full616B FDE/LSDA: protected calls25572d0..255737c land at
    // 2557408..2557420; cleanup calls Dispose at2557444/2557468 before
    // rethrow/resume. Ordinary Dispose2557384 itself is outside that region.
    // Attempt it once after a body Err, and propagate a cleanup failure.
    match h.dispose(&mut guard) { Ok(())=>result, Err(why)=>Err(why) }
}

/// Actual adapters have not constructed BattleController.m_context and its
/// ten typed stacks. Keep that producer unknown; never allocate an empty
/// substitute or treat null GetEventActions as permission to skip it.
pub struct UnboundContext { pub caller: &'static str }
impl UnboundContext {
    fn missing(&self,what:&str)->String{format!("{} {what} Host missing",self.caller)}
}
impl Host for UnboundContext {
    type Context=std::num::NonZeroUsize;
    type Guard=std::num::NonZeroUsize;
    type Entity=std::num::NonZeroUsize;
    type Actions=std::num::NonZeroUsize;
    type Blackboard=Option<std::num::NonZeroUsize>;
    type Snapshot=[u8;240];
    fn context(&mut self)->Result<Option<Self::Context>,String>{Err(self.missing(
        "Ability.get_context BattleController.m_context/Context ten-stack producer (0600f636/0600fbff/0601009d)"))}
    fn begin_guard(&mut self,_:Self::Context)->Result<Self::Guard,String>{Err(self.missing("Context.BeginChangeGard/_DuplicateAll (0601009b/9d)"))}
    fn set_ability(&mut self,_:&mut Self::Guard)->Result<(),String>{Err(self.missing("ChangeGuard.set_ability/typed stack (060100b2)"))}
    fn owner_source(&mut self)->Result<Option<Self::Entity>,String>{Err(self.missing("Ability owner ObjectPtr implicit (0600f6b2 ARM25572f0)"))}
    fn set_source(&mut self,_:&mut Self::Guard,_:Option<Self::Entity>)->Result<(),String>{Err(self.missing("ChangeGuard.set_source/typed stack (060100ac)"))}
    fn actions(&mut self,_:i32)->Result<Option<Self::Actions>,String>{Err(self.missing("concrete GetEventActions virtual receiver"))}
    fn snapshot(&mut self,_:Self::Context)->Result<Self::Snapshot,String>{Err(self.missing("Context.TakeSnapshot ten typed stacks (0601009a)"))}
    fn blackboard(&mut self)->Result<Self::Blackboard,String>{Err(self.missing("Ability.blackboard native reference (0600f62f)"))}
    fn run(&mut self,_:Self::Actions,_:i32,_:Self::Blackboard,_:&mut Self::Snapshot)->Result<bool,String>{Err(self.missing("ActionUtil.RunActions concrete list/context"))}
    fn dispose(&mut self,_:&mut Self::Guard)->Result<(),String>{Err(self.missing("ChangeGuard.Dispose/_PopAll ten typed stacks (060100bf/9e)"))}
}
