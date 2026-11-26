//! Four-layer attribute evaluation chain.
//!
//! `final = Clamp(((raw + sum(add)) * Max(0, 1 + sum(mul)) + sum(final_add)) * prod(final_scale), min, max)`
//!
//! An optional pre-battle base layer folds before the four combat layers when
//! pre-battle modifiers are present.

use crate::fp::Fp;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Attr {
    MaxHp,
    Atk,
    Def,
    MagicResistance,
    AttackSpeed,
    BaseAttackTime,
    MoveSpeed,
    BlockCnt,
    TauntLevel,
    SpRecoveryPerSec,
    AbilityRangeForwardExtend,
    OneMinusStatusResistance,
    DefPenetrate,
    HpRecoveryPerSec,
    HpRecoveryPerSecByMaxHpRatio,
    Cost,
    BaseForceLevel,
    SpRecoverRatio,
    SlowDown,
    MassLevel,
}

pub const N_ATTR: usize = 20;

pub const ALL_ATTRS: [Attr; N_ATTR] = [
    Attr::MaxHp,
    Attr::Atk,
    Attr::Def,
    Attr::MagicResistance,
    Attr::AttackSpeed,
    Attr::BaseAttackTime,
    Attr::MoveSpeed,
    Attr::BlockCnt,
    Attr::TauntLevel,
    Attr::SpRecoveryPerSec,
    Attr::AbilityRangeForwardExtend,
    Attr::OneMinusStatusResistance,
    Attr::DefPenetrate,
    Attr::HpRecoveryPerSec,
    Attr::HpRecoveryPerSecByMaxHpRatio,
    Attr::Cost,
    Attr::BaseForceLevel,
    Attr::SpRecoverRatio,
    Attr::SlowDown,
    Attr::MassLevel,
];

impl Attr {
    #[inline]
    pub fn idx(self) -> usize {
        self as usize
    }

    /// Wire numeric code for serialized attribute modifiers.
    pub fn wire_code(self) -> i64 {
        match self {
            Attr::MaxHp => 0,
            Attr::Atk => 1,
            Attr::Def => 2,
            Attr::MagicResistance => 3,
            Attr::Cost => 4,
            Attr::BlockCnt => 5,
            Attr::MoveSpeed => 6,
            Attr::AttackSpeed => 7,
            Attr::BaseAttackTime => 8,
            Attr::SpRecoveryPerSec => 14,
            Attr::SpRecoverRatio => 30,
            Attr::SlowDown => 36,
            Attr::AbilityRangeForwardExtend => 15,
            Attr::DefPenetrate => 17,
            Attr::TauntLevel => 20,
            Attr::OneMinusStatusResistance => 26,
            Attr::HpRecoveryPerSec => 13,
            Attr::HpRecoveryPerSecByMaxHpRatio => 19,
            Attr::BaseForceLevel => 24,
            Attr::MassLevel => 23,
        }
    }

    /// Decode a wire numeric code into a modifiable [`Attr`].
    pub fn from_wire_code(v: i64) -> Option<Attr> {
        if v == 36 {
            return None;
        }
        ALL_ATTRS.iter().copied().find(|a| a.wire_code() == v)
    }

    /// Compatibility alias for [`Self::wire_code`].
    #[inline]
    pub fn native(self) -> i64 {
        self.wire_code()
    }

    /// Compatibility alias for [`Self::from_wire_code`].
    #[inline]
    pub fn from_native(v: i64) -> Option<Attr> {
        Self::from_wire_code(v)
    }

    /// Canonical snake_case key for data-driven parameter lookup.
    pub fn bb_key(self) -> &'static str {
        match self {
            Attr::MaxHp => "max_hp",
            Attr::Atk => "atk",
            Attr::Def => "def",
            Attr::MagicResistance => "magic_resistance",
            Attr::Cost => "cost",
            Attr::AttackSpeed => "attack_speed",
            Attr::BaseAttackTime => "base_attack_time",
            Attr::MoveSpeed => "move_speed",
            Attr::BlockCnt => "block_cnt",
            Attr::TauntLevel => "taunt_level",
            Attr::SpRecoveryPerSec => "sp_recovery_per_sec",
            Attr::SpRecoverRatio => "sp_recover_ratio",
            Attr::SlowDown => "slow_down",
            Attr::AbilityRangeForwardExtend => "ability_range_forward_extend",
            Attr::OneMinusStatusResistance => "one_minus_status_resistance",
            Attr::DefPenetrate => "def_penetrate",
            Attr::HpRecoveryPerSec => "hp_recovery_per_sec",
            Attr::HpRecoveryPerSecByMaxHpRatio => "hp_recovery_per_sec_by_max_hp_ratio",
            Attr::BaseForceLevel => "base_force_level",
            Attr::MassLevel => "mass_level",
        }
    }

    pub fn from_bb_key(k: &str) -> Option<Attr> {
        if k == "slow_down" {
            return None;
        }
        ALL_ATTRS.iter().copied().find(|a| a.bb_key() == k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormulaItem {
    Addition = 0,
    Multiplier = 1,
    FinalAddition = 2,
    FinalScaler = 3,
    BaseAddition = 4,
    BaseMultiplier = 5,
    BaseFinalScaler = 6,
}

impl FormulaItem {
    pub fn from_wire_code(v: i64) -> FormulaItem {
        match v {
            1 => FormulaItem::Multiplier,
            2 => FormulaItem::FinalAddition,
            3 => FormulaItem::FinalScaler,
            _ => FormulaItem::Addition,
        }
    }

    #[inline]
    pub fn from_native(v: i64) -> FormulaItem {
        Self::from_wire_code(v)
    }

    pub fn name(self) -> &'static str {
        match self {
            FormulaItem::Addition => "ADDITION",
            FormulaItem::Multiplier => "MULTIPLIER",
            FormulaItem::FinalAddition => "FINAL_ADDITION",
            FormulaItem::FinalScaler => "FINAL_SCALER",
            FormulaItem::BaseAddition => "BASE_ADDITION",
            FormulaItem::BaseMultiplier => "BASE_MULTIPLIER",
            FormulaItem::BaseFinalScaler => "BASE_FINAL_SCALER",
        }
    }
}

/// Valid numeric bounds `[min, max]` for each attribute.
pub fn range(attr: Attr) -> (Fp, Fp) {
    let max = Fp::from_raw(i64::MAX);
    let min = Fp::from_raw(i64::MIN);
    match attr {
        Attr::MassLevel => (Fp::ZERO, max),
        Attr::MaxHp => (Fp::from_int(1), max),
        Attr::Atk
        | Attr::Def
        | Attr::BaseAttackTime
        | Attr::BlockCnt
        | Attr::SpRecoveryPerSec
        | Attr::SpRecoverRatio
        | Attr::HpRecoveryPerSec
        | Attr::Cost => (Fp::ZERO, max),
        Attr::MagicResistance => (Fp::ZERO, Fp::from_int(100)),
        Attr::MoveSpeed => (Fp::from_f32(0.1), max),
        Attr::AttackSpeed => (Fp::from_int(20), max),
        Attr::TauntLevel => (Fp::from_int(-2), Fp::from_int(2)),
        Attr::AbilityRangeForwardExtend | Attr::OneMinusStatusResistance | Attr::BaseForceLevel => (min, max),
        Attr::DefPenetrate | Attr::HpRecoveryPerSecByMaxHpRatio => (Fp::ZERO, Fp::ONE),
        Attr::SlowDown => (Fp::ZERO, Fp::ONE),
    }
}

/// Normalize a final-scaler modifier value: negative deltas represent `1 + v`.
pub fn process_final_scaler(v: Fp) -> Fp {
    if v >= Fp::ZERO {
        v
    } else {
        Fp::ONE + v
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Modifiers {
    addition: Fp,
    multiplier: Fp,
    final_addition: Fp,
    final_scaler: Fp,
    base: bool,
    base_addition: Fp,
    base_multiplier: Fp,
    base_final_scaler: Fp,
}

impl Default for Modifiers {
    fn default() -> Self {
        Self {
            addition: Fp::ZERO,
            multiplier: Fp::ZERO,
            final_addition: Fp::ZERO,
            final_scaler: Fp::ONE,
            base: false,
            base_addition: Fp::ZERO,
            base_multiplier: Fp::ZERO,
            base_final_scaler: Fp::ONE,
        }
    }
}

impl Modifiers {
    pub fn push(&mut self, item: FormulaItem, value: Fp) {
        match item {
            FormulaItem::Addition => self.addition += value,
            FormulaItem::Multiplier => self.multiplier += value,
            FormulaItem::FinalAddition => self.final_addition += value,
            FormulaItem::FinalScaler => self.final_scaler = self.final_scaler.mul(value),
            FormulaItem::BaseAddition => {
                self.base = true;
                self.base_addition += value;
            }
            FormulaItem::BaseMultiplier => {
                self.base = true;
                self.base_multiplier += value;
            }
            FormulaItem::BaseFinalScaler => {
                self.base = true;
                self.base_final_scaler = self.base_final_scaler.mul(value);
            }
        }
    }

    pub fn evaluate(&self, raw: Fp, attr: Attr) -> Fp {
        self.evaluate_range(raw, attr, range(attr))
    }

    fn evaluate_range(&self, raw: Fp, _attr: Attr, bounds: (Fp, Fp)) -> Fp {
        let (min, max) = bounds;
        let raw = if self.base {
            (raw + self.base_addition)
                .mul(self.base_multiplier + Fp::ONE)
                .mul(self.base_final_scaler)
                .clamp(min, max)
        } else {
            raw
        };
        let mul = (Fp::ONE + self.multiplier).max(Fp::ZERO);
        ((raw + self.addition).mul(mul) + self.final_addition)
            .mul(self.final_scaler)
            .clamp(min, max)
    }
}

/// Final value of an attribute with no active modifiers.
pub fn base(raw: Fp, attr: Attr) -> Fp {
    Modifiers::default().evaluate(raw, attr)
}

/// Raw attribute values of an entity and their cached evaluated finals.
#[derive(Clone, Copy, Debug)]
pub struct AttrSet {
    pub raw: [Fp; N_ATTR],
    pub fin: [Fp; N_ATTR],
    pub range_overrides: [Option<(Fp, Fp)>; N_ATTR],
}

impl AttrSet {
    pub fn new(mut raw: [Fp; N_ATTR]) -> Self {
        raw[Attr::OneMinusStatusResistance.idx()] = Fp::ONE;
        Self::from_prepared_raw(raw)
    }

    /// Construct from raw values that already carry every field including
    /// pre-battle `OneMinusStatusResistance` overrides.
    pub fn from_prepared_raw(raw: [Fp; N_ATTR]) -> Self {
        let mut fin = [Fp::ZERO; N_ATTR];
        for a in ALL_ATTRS {
            fin[a.idx()] = base(raw[a.idx()], a);
        }
        Self { raw, fin, range_overrides: [None; N_ATTR] }
    }

    #[inline]
    pub fn get(&self, a: Attr) -> Fp {
        self.fin[a.idx()]
    }

    /// Re-evaluate every attribute from a modifier stream `(attr, layer, value)`.
    pub fn recompute(&mut self, mods: impl Iterator<Item = (Attr, FormulaItem, Fp)>) {
        let mut m = [Modifiers::default(); N_ATTR];
        for (a, item, v) in mods {
            m[a.idx()].push(item, v);
        }
        for a in ALL_ATTRS {
            self.fin[a.idx()] = m[a.idx()].evaluate_range(
                self.raw[a.idx()],
                a,
                self.range_overrides[a.idx()].unwrap_or_else(|| range(a)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplier_layer_is_summed_not_compounded() {
        let mut m = Modifiers::default();
        m.push(FormulaItem::Multiplier, Fp::from_f32(0.2));
        m.push(FormulaItem::Multiplier, Fp::from_f32(0.2));
        let v = m.evaluate(Fp::from_int(100), Attr::Atk);
        assert!((v.to_f64() - 140.0).abs() < 1e-6);
    }

    #[test]
    fn final_scaler_compounds_and_range_clamps() {
        let mut m = Modifiers::default();
        m.push(FormulaItem::FinalScaler, Fp::from_int(2));
        m.push(FormulaItem::FinalScaler, Fp::from_int(2));
        assert_eq!(m.evaluate(Fp::from_int(10), Attr::Atk), Fp::from_int(40));
        assert_eq!(base(Fp::from_int(150), Attr::MagicResistance), Fp::from_int(100));
        assert_eq!(base(Fp::ZERO, Attr::MaxHp), Fp::from_int(1));
    }

    #[test]
    fn negative_final_scaler_is_one_plus_value() {
        let v = process_final_scaler(Fp::from_f32(-0.8));
        assert!((v.to_f64() - 0.2).abs() < 1e-6);
        assert_eq!(process_final_scaler(Fp::from_int(2)), Fp::from_int(2));
    }

    #[test]
    fn base_layer_folds_before_the_battle_layers() {
        let mut m = Modifiers::default();
        m.push(FormulaItem::BaseMultiplier, Fp::from_ratio(1, 10));
        m.push(FormulaItem::Multiplier, Fp::from_ratio(1, 10));
        let v = m.evaluate(Fp::from_int(100), Attr::Atk);
        assert!((v.to_f64() - 121.0).abs() < 1e-6, "{v:?}");
        assert_eq!(base(Fp::from_int(7), Attr::Atk), Fp::from_int(7));
    }

    #[test]
    fn wire_enum_and_bb_keys_round_trip() {
        for a in ALL_ATTRS {
            if a == Attr::SlowDown {
                assert_eq!(Attr::from_wire_code(a.wire_code()), None);
                assert_eq!(Attr::from_bb_key(a.bb_key()), None);
                continue;
            }
            assert_eq!(Attr::from_wire_code(a.wire_code()), Some(a));
            assert_eq!(Attr::from_bb_key(a.bb_key()), Some(a));
        }
    }
}
