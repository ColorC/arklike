//! [STUB PropLikeEnemy] Accepted positive damage consumes one remaining hit.
use crate::{data::DamageType, fp::Fp, world::Uid};
impl<S: crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn prop_like_damage(&self, owner: Uid, amount: Fp, dtype: DamageType) -> Fp {
        if amount <= Fp::ZERO {
            return amount;
        }
        let Some(config) = self
            .comp_tpl(owner)
            .and_then(|t| self.level.enemies.get(t))
            .and_then(|t| t.comp.prop_damage.as_ref())
        else {
            return amount;
        };
        if config.mode.is_some_and(|mode| {
            !self.world.comp[owner as usize]
                .as_ref()
                .is_some_and(|c| c.mode_known && c.mode_present && c.mode == mode)
        }) {
            return amount;
        }
        if config.arts_or_true && !matches!(dtype, DamageType::Magical | DamageType::True) {
            Fp::ZERO
        } else {
            Fp::ONE
        }
    }
}
