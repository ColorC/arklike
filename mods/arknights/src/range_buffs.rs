//! Range buffs kept on the units of a target set (review item 3): the
//! enter / leave bookkeeping shared by device `aura` buffs and enemy unit
//! rule `aura` buffs. Each caller keeps its own target selection (device
//! cells and scopes, unit rule radius and side); only "add on enter, keep
//! while inside, remove on leave" lives here.
use crate::battle::Battle;
use crate::event::Sink;
use crate::buff::{BuffUid, SpecId};
use crate::world::Uid;

/// One held range buff: (target, slot of the holder's buff list, instance).
pub(crate) type Held = (Uid, usize, BuffUid);

impl<S: Sink> Battle<S> {
    /// Keeps `spec` (slot `slot`, from `source`) on each unit of `targets`:
    /// the live instance from `old` when there is one, else a new one.
    /// The rows go into `keep`.
    pub(crate) fn range_buffs_hold(&mut self, old: &[Held], keep: &mut Vec<Held>, slot: usize, spec: SpecId, source: Uid, targets: impl IntoIterator<Item = Uid>) {
        for t in targets {
            let have = old.iter().find(|a| a.0 == t && a.1 == slot).map(|a| a.2).filter(|&b| !self.buffs.insts[b as usize].finished);
            match have {
                Some(b) => keep.push((t, slot, b)),
                None => {
                    if let Some(b) = self.add_buff(spec, t, Some(source)) {
                        keep.push((t, slot, b));
                    }
                }
            }
        }
    }

    /// Removes the instances of `old` whose (target, slot) is not in `keep`.
    pub(crate) fn range_buffs_release(&mut self, old: Vec<Held>, keep: &[Held], reason: &'static str) {
        for (t, slot, b) in old {
            if !keep.iter().any(|a| a.0 == t && a.1 == slot) && !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, reason);
            }
        }
    }
}
