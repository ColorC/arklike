//! Native 36 shared default field, not a blanket Ability implementation.
//!
//! Current81 AttributesData ctor writes Single1 to slowDown(+2e0).
//! Reset/OverwriteAllRaw copy FieldMeta's attribute index and
//! clamped field value. A-1840 retains the unverified current specific range.
//! Until modifier and non-default producer support exists, only the ordinary
//! untouched raw=final=1 branch is callable; unknown state is an error.
use crate::attributes::{Attr, AttrSet};
use crate::battle::Battle;
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

pub fn supported_value(attributes: &AttrSet) -> Result<Fp, String> {
    let raw = attributes.raw[Attr::SlowDown.idx()];
    let value = attributes.get(Attr::SlowDown);
    if raw != Fp::ONE || value != Fp::ONE {
        return Err("native SlowDown non-default value/producer or modifier Host is not installed".into());
    }
    Ok(value)
}

/// BattleUtil.GetConvertedAnimSlowDown, no hotfix branch.
/// Original float literal bits3cf5c28f/40800000 are converted to FP before
/// clamp; do not turn this into Single arithmetic.
pub fn converted_anim(value: Fp) -> Fp {
    (Fp::ONE - (Fp::ONE - value).mul(Fp::from_f32(1.0)))
        .max(Fp::from_f32(f32::from_bits(0x3cf5c28f)))
        .min(Fp::from_f32(f32::from_bits(0x40800000)))
}

impl<S: Sink> Battle<S> {
    pub(crate) fn entity_slow_down(&self, owner: Uid) -> Result<Fp, String> {
        {}
        let attributes = self.world.attrs.get(owner as usize)
            .ok_or_else(|| "native SlowDown owner does not exist".to_string())?;
        // [STUB ba.slowdown] Literal named slowdown also feeds the existing
        // affectedBySlowDown ability clocks; unknown native36 still refuses.
        Ok(supported_value(attributes)?.mul(self.literal_field_slow_factor(owner)))
    }

    pub(crate) fn entity_anim_slow_down(&self, owner: Uid) -> Result<Fp, String> {
        Ok(converted_anim(self.entity_slow_down(owner)?))
    }
}
