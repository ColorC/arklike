//! Abnormal combo immunity (T08a).
//!
//! `Nodes.CheckAbnormalComboImmune.Execute` (+0x10 `_abnormalCombo`,
//! +0x14 `_targetType`, +0x18 `_isUnset`): the action target (+0x14) must
//! resolve, then `_isUnset != Attributes.CheckAbnormalComboImmune(target,
//! _abnormalCombo)`. `Attributes.CheckAbnormalComboImmune` is the
//! `AbnormalComboManager` at Attributes +0x50;
//! `AbnormalComboManager.CheckAbnormalComboImmune` returns
//! `short[3][combo] > 0` from the manager's query array (+0x18).
//!
//! The manager keeps three signed-short counters (`ctor` allocates
//! two `short[3]`: the combo array +0x10 and the immune/query array +0x18).
//! `PushMask(comboMask, immuneMask)` adds one to `+0x10[i]` per
//! combo bit and one to `+0x18[i]` per immune bit; `PopMask`
//! subtracts; `Reset` zeroes both; `_UpdateAbnormalCombo`
//!  folds the pushed mask (+0x20) and only the flag mask (+0x28)
//! it produces feed `GetAbnormalFlag*`. Every caller that grants a combo
//! immunity pushes its own bit (`Attributes.Reset` from the unit's
//! own data at spawn, `Attributes.AddModifier` from an attribute
//! modifier while it is attached), so the counter is "number of attached
//! sources" and `> 0` is "at least one attached source".
//!
//! T12b reconstructs signed-short counters from the existing enabled Buff
//! source view for the actual immunity query. Each source pushes its mask
//! once; repeated enum entries and stack count do not multiply that push.
//! Overflow therefore differs from the historical source-set OR. Nonzero
//! legacy inert base masks have lost their source counts and are refused.
//! attribute lifecycle hooks and SLEEP gameplay consumers remain unhosted;
//! the manager below does not itself admit them.
//!
//! `AbnormalCombo`: SLEEPING 0, SHELTERING 1, ISOLATE 2 (the serialized
//! names; `func_0x06513268` is the enum switch and the manager's arrays are
//! three entries long ).

use serde_json::Value;

use crate::battle::Battle;
use crate::event::Sink;
use crate::world::Uid;

/// SLEEPING
pub const SLEEPING: u8 = 0;
/// SHELTERING
pub const SHELTERING: u8 = 1;
/// ISOLATE
pub const ISOLATE: u8 = 2;

#[derive(Clone, Copy)]
pub(crate) enum NativeListKind { Flags, Combos }

type EnumValues = std::collections::BTreeMap<String, std::collections::BTreeMap<String, i32>>;

fn enum_values() -> Result<&'static EnumValues, String> {
    #[derive(serde::Deserialize)]
    struct Doc { schema: String, values: EnumValues }
    static E: std::sync::OnceLock<Result<EnumValues, String>> = std::sync::OnceLock::new();
    E.get_or_init(|| {
        let d: Doc = serde_json::from_str(crate::rule_data_str!("abnormal_enum_values.json"))
            .map_err(|e| format!("native abnormal enum input: {e}"))?;
        if d.schema != "ak_game.abnormal-enums.v1" {
            return Err("native abnormal enum schema mismatch".into());
        }
        Ok(d.values)
    }).as_ref().map_err(Clone::clone)
}

/// _CalcAbnormalMask/Combo/f1 L50-53/98-101. The enum bridge
/// ELF6413268 is a plain return; shift by index &63 and OR, including signed
/// Int32 bit patterns. Data names use original metadata FieldDefaultValue.
/// Producing this mask is distinct from admitting its gameplay consumers.
pub(crate) fn native_list_mask(list: &Value, kind: NativeListKind) -> Result<i64, String> {
    if list.is_null() { return Ok(0); }
    let values = list.as_array().ok_or("native abnormal input must be a list or explicit null")?;
    let name = match kind { NativeListKind::Flags => "AbnormalFlag", NativeListKind::Combos => "AbnormalCombo" };
    let names = enum_values()?.get(name).ok_or_else(|| format!("{name} defaults missing"))?;
    let mut mask = 0;
    for value in values {
        let index = match value {
            Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()),
            Value::String(s) => names.get(s).copied().or_else(|| s.parse::<i32>().ok()),
            _ => None,
        }.ok_or_else(|| format!("{name} requires a known name or Int32, got {value}"))?;
        mask |= 1i64.wrapping_shl(index as u32);
    }
    Ok(mask)
}

/// Old projections with an explicit zero combined count cannot contain any
/// anti/combo entries, so both masks are zero (/f1). For a positive
/// count, both original lists are required; never guess which list contributed.
pub(crate) fn buff_input_masks(b: &crate::prefab::PrefabBuff) -> Result<(i64, i64), String> {
    if b.abnormal_other == 0 && b.abnormal_antis.is_null() && b.abnormal_combos.is_null() {
        return Ok((0, 0));
    }
    let anti = b.abnormal_antis.as_array().ok_or("original abnormalAntis list missing or invalid")?;
    let combo = b.abnormal_combos.as_array().ok_or("original abnormalCombos list missing or invalid")?;
    if anti.len().checked_add(combo.len()) != Some(b.abnormal_other) {
        return Err("original abnormal list counts disagree with projection".into());
    }
    Ok((native_list_mask(&b.abnormal_antis, NativeListKind::Flags)?,
        native_list_mask(&b.abnormal_combos, NativeListKind::Combos)?))
}

/// Current81 cctor L34-39 -> InitializeArray field0404d20f.
/// The extractor follows the original FieldRef/RVA; no semantic flag guesses.
pub(crate) fn native_mapping() -> Result<[i64; 3], String> {
    #[derive(serde::Deserialize)]
    struct Mapping { schema: String, flags: [i64; 3] }
    static M: std::sync::OnceLock<Result<[i64; 3], String>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let d: Mapping = serde_json::from_str(crate::rule_data_str!("abnormal_combo_mapping.json"))
            .map_err(|e| format!("AbnormalComboManager initializer: {e}"))?;
        if d.schema != "ak_game.abnormal-combo-mapping.v1" {
            return Err("AbnormalComboManager initializer schema mismatch".into());
        }
        Ok(d.flags)
    }).clone()
}

/// Source field state, independent of M1's u32 gameplay flag numbering.
/// ctor L34-41 allocates two zero-initialized short[3] arrays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeComboManager {
    present: [i16; 3],
    immune: [i16; 3],
    combo_mask: i64,
    flag_mask: i64,
    mapping: [i64; 3],
}

impl NativeComboManager {
    pub(crate) fn new(mapping: [i64; 3]) -> Self {
        Self { present: [0; 3], immune: [0; 3], combo_mask: 0, flag_mask: 0, mapping }
    }

    ///  readback ASM L1-25: the current C's protected first word
    /// is corrected by two existing loaded pages; both arrays and masks clear.
    pub(crate) fn reset(&mut self) {
        self.combo_mask = 0;
        self.flag_mask = 0;
        for i in 0..3 { self.present[i] = 0; self.immune[i] = 0; }
    }

    ///  L46-72: presence must be positive and immunity nonpositive.
    /// Return true only when the cached effective combo bit changes.
    fn update_combo(&mut self, index: usize, bit: i64) -> bool {
        let part = self.combo_mask & bit;
        let next = if self.present[index] < 1 {
            if part < 1 { return false; }
            self.combo_mask.wrapping_sub(part)
        } else {
            if (part > 0) == (self.immune[index] < 1) { return false; }
            if self.immune[index] > 0 { self.combo_mask.wrapping_sub(part) }
            else { self.combo_mask | bit }
        };
        self.combo_mask = next;
        true
    }

    /// /3e L39-81: signed short stores wrap; unrelated high mask
    /// bits are ignored. Rebuild the derived flag mask once, only on change.
    fn change_mask(&mut self, present: i64, immune: i64, delta: i16) {
        let mut changed = false;
        for index in 0..3 {
            let bit = 1i64 << index;
            let p = present & bit > 0;
            let im = immune & bit > 0;
            if p { self.present[index] = self.present[index].wrapping_add(delta); }
            if im { self.immune[index] = self.immune[index].wrapping_add(delta); }
            if p || im { changed |= self.update_combo(index, bit); }
        }
        if changed { self.flag_mask = self.generate_flags(self.combo_mask); }
    }

    pub(crate) fn push_mask(&mut self, present: i64, immune: i64) { self.change_mask(present, immune, 1); }
    pub(crate) fn pop_mask(&mut self, present: i64, immune: i64) { self.change_mask(present, immune, -1); }

    ///  L37-63: union the original Int64[3] initializer entries.
    pub(crate) fn generate_flags(&self, mask: i64) -> i64 {
        let mut flags = 0;
        for index in 0..3 {
            if mask & (1i64 << index) > 0 { flags |= self.mapping[index]; }
        }
        flags
    }

    fn index(index: i32) -> Result<usize, String> {
        if (index as u32) < 3 { Ok(index as usize) }
        else { Err(format!("AbnormalComboManager short[3] index {index}")) }
    }

    ///  L38-49, raw enum bridge ELF6413268 is a plain return.
    pub(crate) fn check_immune(&self, index: i32) -> Result<bool, String> {
        Ok(self.immune[Self::index(index)?] > 0)
    }

    ///  readback ASM L26-71: read immune first, then present.
    pub(crate) fn get_combo_flag(&self, index: i32) -> Result<bool, String> {
        let i = Self::index(index)?;
        Ok(self.immune[i] <= 0 && self.present[i] > 0)
    }

    ///  L35-37: native 64-bit shift masks the index by 63.
    pub(crate) fn get_abnormal_flag(&self, index: i32) -> bool {
        self.flag_mask & 1i64.wrapping_shl(index as u32) > 0
    }

    ///  L34-45: E_NUM(3) bypasses; otherwise temporarily push
    /// immunity, query the flags, then pop it. This is not permanent removal.
    pub(crate) fn get_flag_ignoring_combo(&mut self, flag: i32, combo: i32) -> bool {
        if combo == 3 { return self.get_abnormal_flag(flag); }
        let bit = 1i64.wrapping_shl(combo as u32);
        self.push_mask(0, bit);
        let value = self.get_abnormal_flag(flag);
        self.pop_mask(0, bit);
        value
    }
}

/// `AbnormalCombo` serialized value -> index into the native `short[3]`.
pub fn value(v: &Value) -> Result<u8, String> {
    match v {
        Value::String(s) => match s.as_str() {
            "SLEEPING" => Ok(SLEEPING),
            "SHELTERING" => Ok(SHELTERING),
            "ISOLATE" => Ok(ISOLATE),
            _ => s.parse::<u8>().ok().filter(|&n| n < 3).ok_or_else(|| format!("AbnormalCombo {s}")),
        },
        Value::Number(n) => n.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|&n| n < 3).ok_or_else(|| format!("AbnormalCombo {n}")),
        other => Err(format!("AbnormalCombo {other}")),
    }
}

/// One `abnormalComboImmunes` list -> the pushed mask.
pub fn mask(entries: &[String]) -> Result<u8, String> {
    {
        let values: Vec<Value> = entries.iter().map(|e| serde_json::from_str(e)
            .map_err(|err| format!("AbnormalCombo entry {e}: {err}"))).collect::<Result<_, _>>()?;
        // Preserve the existing query host's three-entry admission contract;
        // a raw mask method supporting more Int32 values does not widen it.
        for v in &values { value(v)?; }
        return native_list_mask(&Value::Array(values), NativeListKind::Combos).map(|m| m as u8);
    }

}

impl<S: Sink> Battle<S> {
    /// The combo mask of `owner` ( `> 0` per combo): the inert
    /// predefined base entries plus every enabled buff's
    /// `abnormalComboImmunes`. A buff whose entries the extractor lost is
    /// an error, never silently zero.
    pub(crate) fn combo_immune_mask(&self, owner: Uid) -> Result<u8, String> {
        let u = owner as usize;
        let mut mask = *self.world.combo_immune_base.get(u).ok_or("target Attributes missing")?;
        {
            if mask != 0 {
                return Err("AbnormalComboManager: legacy base source counts missing".into());
            }
            let mut manager = NativeComboManager::new(native_mapping()?);
            // Source snapshot adapter for the existing enabled-Buff view.
            //  adds one per modifier source, not per list item/stack.
            for &b in self.buffs.by_owner.get(u).into_iter().flatten() {
                let i = &self.buffs.insts[b as usize];
                if i.finished || !i.enabled { continue; }
                manager.push_mask(0, i64::from(self.buffs.specs[i.spec as usize].combo_immune.clone()?));
            }
            for i in 0..3 {
                if manager.check_immune(i)? { mask |= 1 << i; }
            }
            return Ok(mask);
        }

    }
}
