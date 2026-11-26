//! C3 faction-agnostic targeting (fan content: charm / confusion /
//! fan-content friendly fire).
//!
//! Native basis: TargetOptions.Init  turns `ignoreTargetSide`
//! into side mask ALL, and BattleUtil.ConvertSideType  maps the
//! relative side 3 (BOTH_ALLY_AND_ENEMY) to same | opposite; `_excludeOwner`
//! keeps the owner out. Damage itself carries no side check. The original
//! has no buff that switches this per unit, so the flag is fan data: a
//! buff_table row with `"ignoreTargetSide": true` (from a device, an extra
//! skill's `buffs`, or any other row-built buff). While a unit holds such an
//! enabled buff, every hostile side test it owns (`target_side_matches`
//! relative 2) uses relative 3 and never matches the unit itself; heals and
//! other same-side tests (relative 1, direct side compares) are unchanged.
//! Vanilla input registers no such spec and never builds the flag vector.
use crate::battle::Battle;
use crate::event::Sink;
use crate::world::Uid;

impl<S: Sink> Battle<S> {
    /// Frame start: rebuild the per-unit flag from enabled buffs. Nothing
    /// to do until some buff spec carries the flag.
    pub(crate) fn side_any_frame(&mut self) {
        if !self.buffs.side_any {
            return;
        }
        let n = self.world.len();
        self.side_any_flags.clear();
        self.side_any_flags.resize(n, false);
        for u in 0..n as Uid {
            if self.world.alive[u as usize] && self.buffs.holds_side_any(u) {
                self.side_any_flags[u as usize] = true;
            }
        }
    }

    /// The flag of `owner` (false for vanilla input).
    #[inline]
    pub(crate) fn side_any_of(&self, owner: Uid) -> bool {
        !self.side_any_flags.is_empty() && self.side_any_flags.get(owner as usize).copied().unwrap_or(false)
    }
}
