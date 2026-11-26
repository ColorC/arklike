//! T13a native Modifier.SourceAttackType carrier. Unknown is represented by
//! Option::None, distinct from the authored NONE (zero) value. Dynamic
//! ApplyDamage and cached/live source selection still need their own Hosts.

use serde_json::Value;

/// Modifier.get_isCancelled, recovered current81 ARM264B:
/// 0283eeb8..bc reads deltaType; zero returns true without reading value.
/// Otherwise 0283eedc/ef0c calls get_value/MathUtil.IsZero.
/// `zero_delta` is precisely the getter's ==0 predicate, not cancelReason.
pub(crate) fn modifier_is_cancelled<E>(zero_delta:bool,read_value:impl FnOnce()->Result<crate::fp::Fp,E>)->Result<bool,E> {
    if zero_delta {return Ok(true);}
    // Reuse the shared current81 MathUtil epsilon. FP.Abs preserves native
    // unchecked Int64 arithmetic, including the minimum raw value.
    Ok(read_value()?.abs().raw()<crate::enemy_sm::IS_ZERO_RAW)
}

/// DamageTypeMask and DamageType enum defaults are extracted alongside
/// SourceAttackType; mask values are not the ordinal values of DamageType.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageMask(u32);

impl DamageMask {
    pub fn parse(value: &Value) -> Result<Self, String> {
        if let Some(bits) = value.as_u64() {
            if bits & !62 == 0 { return Ok(Self(bits as u32)); }
        } else if let Some(names) = value.as_str() {
            let mut bits = 0;
            for name in names.split(',').map(str::trim) {
                bits |= match name {
                    "NONE" => 0, "PHYSICAL" => 2, "MAGICAL" => 4, "PURE" => 8,
                    "HEAL" | "ANY_HEAL" => 16, "ELEMENT" => 32,
                    "ANY_ATTACK" => 46, "PHYSICAL_AND_MAGICAL" => 6,
                    "ANY_ATTACK_EXCEPT_ELEMENT" => 14,
                    _ => return Err(format!("unknown DamageTypeMask {value}")),
                };
            }
            return Ok(Self(bits));
        }
        Err(format!("unknown DamageTypeMask {value}"))
    }

    ///  L94-102 -> Common.dll L27:
    /// IndexBelongToBinaryMask(index,mask) = (1 << (index & 31)) & mask != 0.
    /// M1 HP packets currently represent only these four native enum members.
    pub fn contains(self, dtype: crate::data::DamageType) -> bool {
        let index = match dtype {
            crate::data::DamageType::Physical => 1u32,
            crate::data::DamageType::Magical => 2,
            crate::data::DamageType::True => 3,
            crate::data::DamageType::Heal => 4,
            crate::data::DamageType::Elemental => 5,
        };
        self.0 & (1 << (index & 31)) != 0
    }
}

/// Current81 FieldDefaultValue evidence: data/source_attack_type.json.
/// Modifier.set_attackType L43 and get_attackType L43
/// store/read the same unboxed int32 field at +0x64 (boxed +0x74).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceAttackType(i32);

impl SourceAttackType {
    pub const NONE: Self = Self(0);
    pub const NORMAL: Self = Self(1);
    pub const SPLASH: Self = Self(2);
    pub const BUFF: Self = Self(4);
    pub const ADDITION: Self = Self(8);

    pub fn bits(self) -> i32 { self.0 }

    pub fn parse(value: &Value) -> Result<Self, String> {
        if let Some(bits) = value.as_i64() {
            if (0..=15).contains(&bits) { return Ok(Self(bits as i32)); }
        } else if let Some(names) = value.as_str() {
            let mut bits = 0;
            for name in names.split(',').map(str::trim) {
                bits |= match name {
                    "NONE" => 0, "NORMAL" => 1, "SPLASH" => 2,
                    "BUFF" => 4, "ADDITION" => 8,
                    _ => return Err(format!("unknown SourceAttackType {value}")),
                };
            }
            return Ok(Self(bits));
        }
        Err(format!("unknown SourceAttackType {value}"))
    }

    /// FilterDamageModifer.Execute L70-78 tests ALL requested bits;
    /// it is neither equality nor nonempty intersection. NONE matches any
    /// known attack type; an unknown producer must not become NONE/NORMAL.
    pub fn filter(self, actual: Option<Self>) -> Result<bool, String> {
        let actual = actual.ok_or("FilterDamageModifer attackType producer Host missing (06011542/06018378)")?;
        Ok(actual.0 & self.0 == self.0)
    }
}
