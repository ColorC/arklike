//! AbilityStandard.OnTick. The caller owns attachment and first-frame guards.
use crate::fp::Fp;

pub trait Host {
    fn enter(&mut self, token: u32) -> Result<(), String>;
    /// Ability.OnTick L39-50: virtual timer.Update(delta), even
    /// when ready or not casting. A missing timer/override is an error.
    fn base_tick(&mut self, delta: Fp) -> Result<(), String>;
    /// The current +100 array must be known non-null, including count0.
    fn behaviour_count(&mut self) -> Result<usize, String>;
    /// +210 -> slot13 -> concrete Behaviour.OnTick (virtual-dispatch).
    /// Null elements and unhosted overrides must propagate an error.
    fn behaviour_tick(&mut self, index: usize, delta: Fp) -> Result<(), String>;
}

///  L40-63: base FIRST, then each behaviour in increasing index
/// order. Reread the array after every callback. Keep the timer/callback
/// prefix if a later dependency fails; do not emit Stop/Finish on ready.
pub fn on_tick(delta: Fp, h: &mut impl Host) -> Result<(), String> {
    h.enter(0x0600f6c9)?;
    h.base_tick(delta)?;
    let mut index = 0;
    loop {
        if index >= h.behaviour_count()? { return Ok(()); }
        h.behaviour_tick(index, delta)?;
        index += 1;
    }
}
