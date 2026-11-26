//! AbilityStandard.OnEvent control flow; context/actions remain fallible.

pub trait Host {
    fn enter(&mut self) -> Result<(), String>;
    ///  L48-65: context/get guard, ability/source writes, virtual
    /// actions, optional snapshot/blackboard/run, then guard disposal.
    /// A known null action list does NOT skip context/guard production.
    fn run_actions(&mut self, event: i32) -> Result<(), String>;
    /// Read the current +100 array every time; null is Err, not count0.
    fn behaviour_count(&mut self) -> Result<usize, String>;
    /// +1e0 -> slot10 -> concrete Behaviour.OnEvent (virtual-dispatch).
    /// A null element or an unhosted concrete callback must return Err.
    fn behaviour_event(&mut self, index: usize, event: i32) -> Result<(), String>;
}

///  L48-90: optional actions BEFORE behaviours. false skips only
/// actions; each callback is followed by another array/count read. Even an
/// initially empty array must be known non-null. Keep callback effects on Err.
pub fn dispatch(event: i32, run_action: bool, h: &mut impl Host) -> Result<(), String> {
    h.enter()?;
    if run_action { h.run_actions(event)?; }
    let mut index = 0;
    loop {
        if index >= h.behaviour_count()? { return Ok(()); }
        h.behaviour_event(index, event)?;
        index += 1;
    }
}
