//! Native Attributes abnormal counters. Only the ordinary Buff immunity
//! and flag queries are connected here; Add/Remove dirty callbacks and combo-producing
//! gameplay still require their lifecycle hosts.

use crate::battle::Battle;
use crate::event::Sink;
use crate::world::Uid;
use serde_json::Value;

/// Buff._LoadAttributesModifier L72-73 -> _CalcAbnormalMask
/// L50-53/98-101. Preserve native indices independently of M1's lossy flag
/// projection (in particular, the existing 16/25 FROZEN projection).
pub(crate) fn immune_input(entries: &[String]) -> Result<i64, String> {
    flag_mask_input(entries, "abnormalImmunes")
}

/// Same _CalcAbnormalMask as immunity, retaining native identities.
pub(crate) fn flag_mask_input(entries: &[String], field: &str) -> Result<i64, String> {
    let values = entries.iter().map(|s| serde_json::from_str(s)
        .map_err(|e| format!("original {field} entry {s}: {e}")))
        .collect::<Result<Vec<Value>, _>>()?;
    crate::combo_immune::native_list_mask(&Value::Array(values), crate::combo_immune::NativeListKind::Flags)
}

pub(crate) fn table_immune_input(attributes: &Value) -> Result<i64, String> {
    table_mask_input(attributes, "abnormalImmunes", crate::combo_immune::NativeListKind::Flags)
}

pub(crate) fn table_mask_input(attributes: &Value, field: &str, kind: crate::combo_immune::NativeListKind) -> Result<i64, String> {
    let list = attributes.get(field).ok_or_else(|| format!("original {field} field missing"))?;
    crate::combo_immune::native_list_mask(list, kind)
}

/// ctor L54-62 allocates three short[46] arrays. These are native
/// flag indices, not compressed M1 bits. The counter loops below are the
/// independently readable static ARM64 subranges of Add/RemoveModifier;
/// their broken C switch decompilation is not treated as a complete body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeAbnormalCounters {
    flags: [i16; 46],
    immune: [i16; 46],
    anti: [i16; 46],
}

impl NativeAbnormalCounters {
    pub(crate) fn new() -> Self { Self { flags: [0; 46], immune: [0; 46], anti: [0; 46] } }

    ///  ELF25c0b64..25c0c04 / ELF25c2468..25c2508:
    /// index0..45, flags then immune then anti, wrapping STRH increment /
    /// decrement. The caller's modifier-set identity check is separate.
    fn change(&mut self, flags: i64, immune: i64, anti: i64, delta: i16) {
        for i in 0..46 {
            let bit = 1i64 << i;
            if flags & bit > 0 { self.flags[i] = self.flags[i].wrapping_add(delta); }
            if immune & bit > 0 { self.immune[i] = self.immune[i].wrapping_add(delta); }
            if anti & bit > 0 { self.anti[i] = self.anti[i].wrapping_add(delta); }
        }
    }

    pub(crate) fn push_masks(&mut self, flags: i64, immune: i64, anti: i64) { self.change(flags, immune, anti, 1); }
    pub(crate) fn pop_masks(&mut self, flags: i64, immune: i64, anti: i64) { self.change(flags, immune, anti, -1); }

    fn index(flag: i32) -> Result<usize, String> {
        if (flag as u32) < 46 { Ok(flag as usize) }
        else { Err(format!("Attributes short[46] index {flag}")) }
    }

    /// GetAbnormalImmune L32-39; GetAbnormalAnti L32-39.
    /// Signed >0, without querying direct flags or combo immunity.
    pub(crate) fn get_immune(&self, flag: i32) -> Result<bool, String> { Ok(self.immune[Self::index(flag)?] > 0) }
    pub(crate) fn get_anti(&self, flag: i32) -> Result<bool, String> { Ok(self.anti[Self::index(flag)?] > 0) }

    /// GetAbnormalFlag L35-54: ordinary immunity suppresses only
    /// direct flags; it does not suppress flags supplied by a combo.
    pub(crate) fn get_flag(&self, flag: i32, combos: &crate::combo_immune::NativeComboManager) -> Result<bool, String> {
        Ok(self.get_direct_flag(flag)? || combos.get_abnormal_flag(flag))
    }

    ///  L43-49 is a short-circuit: no combo query if this is true.
    fn get_direct_flag(&self, flag: i32) -> Result<bool, String> {
        let i = Self::index(flag)?;
        Ok(self.immune[i] <= 0 && self.flags[i] > 0)
    }
}

impl<S: Sink> Battle<S> {
    /// PC RebornState.OnEnterae75c0/OnExitae7b60 owns this modifier.
    /// get_abnormalFlagMaskae89d0 returns native bits3/5/8, immunity is0.
    pub(crate) fn reborn_state_modifier_mask(&self,owner:Uid)->u32{
        if self.reborn_state_modifiers.contains(&owner){
            crate::buff::ABN_BLOCK_FREE|crate::buff::ABN_INVINCIBLE|crate::buff::ABN_UNBALANCE_IMMUNE
        }else{0}
    }

    pub(crate) fn set_reborn_state_modifier(&mut self,owner:Uid,registered:bool){
        let changed=if registered{self.reborn_state_modifiers.insert(owner)}else{self.reborn_state_modifiers.remove(&owner)};
        if changed {let pre=self.world.attrs[owner as usize];self.recompute_attrs(owner,&pre);}
    }

    ///  L65-70 / L65-84 ->. Preserve list order:
    /// a true entry skips later entries (including invalid indices). The
    /// caller resolves null targets first; an empty list never reads Attributes.
    pub(crate) fn native_buff_any_flag(&self, owner: Uid, flags: &[i32]) -> Result<bool, String> {
        self.native_buff_any_flag_ignoring(owner,flags,46,3)
    }

    /// [STUB Attributes.GetAbnormalFlagWithImmune ] Selective
    /// target-free queries suppress one direct flag and one combo only.
    pub(crate) fn native_buff_any_flag_ignoring(&self, owner: Uid, flags: &[i32], immune_flag:i32, immune_combo:i32) -> Result<bool, String> {
        let Some(&first) = flags.first() else { return Ok(false) };
        NativeAbnormalCounters::index(first)?;
        let u = owner as usize;
        let base = self.world.state_abn.get(u).ok_or("target Attributes missing")?;
        // [STUB DisappearState.get_abnormalFlagMask ] This known
        // state contributes BLOCK_FREE(3), INVINCIBLE(5), UNBALANCE_IMMUNE(8).
        // Other non-Buff projections still need their actual source producer.
        let disappear=crate::buff::ABN_BLOCK_FREE|crate::buff::ABN_INVINCIBLE|crate::buff::ABN_UNBALANCE_IMMUNE;
        let state_mask=if *base==0 {0} else if self.world.disappeared[u] && *base==disappear {0x128}
            else {return Err("Attributes abnormal flags: state/base source counts missing".into());};
        if self.world.state_immune[u] != 0 {
            return Err("Attributes abnormal flags: state/base source counts missing".into());
        }
        let mut sources = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut counters = NativeAbnormalCounters::new();
        counters.push_masks(state_mask,0,0);
        // PC BasicSkill.get_abnormalFlagMask999110: distinct modifier identity.
        if self.basic_skill_modifier_mask(owner)!=0 {counters.push_masks(2,0,0);}
        if self.reborn_state_modifiers.contains(&owner){counters.push_masks(0x128,0,0);}
        for &uid in self.buffs.by_owner.get(u).into_iter().flatten() {
            if !seen.insert(uid) { continue; }
            let instance = self.buffs.insts.get(uid as usize).ok_or("Attributes Buff source missing")?;
            if instance.finished || !instance.enabled { continue; }
            let spec = self.buffs.specs.get(instance.spec as usize).ok_or("Attributes Buff specification missing")?;
            let present = spec.native_abnormal_flags.clone()?;
            let immune = spec.native_abnormal_immune.clone()?;
            // [STUB CheckAbnormalCombo] Sleep's gameplay projection comes
            // from its authored combo, with no direct abnormalFlags input.
            // The manager below still evaluates the exact native combo mask.
            if (present == 0 && spec.abnormal != 0 && spec.native_abnormal_combos.clone()? == 0)
                || (immune == 0 && spec.abnormal_immune != 0) {
                return Err(format!("buff {}: native abnormal input missing for nonzero projection", spec.key));
            }
            counters.push_masks(present, immune, 0);
            sources.push(spec);
        }
        let mut combo_manager = None;
        for &flag in flags {
            NativeAbnormalCounters::index(flag)?;
            let direct=counters.get_direct_flag(flag)?;
            let immune_direct=if flag==immune_flag {
                let bit=1i64<<flag;
                counters.push_masks(0,bit,0);
                let value=counters.get_direct_flag(flag)?;
                counters.pop_masks(0,bit,0);
                value
            } else {direct};
            if direct && immune_direct { return Ok(true); }
            //  L51-54: combo dependency is only consumed on this
            // branch. Do not require it ahead of a successful direct query.
            if combo_manager.is_none() {
                if self.world.combo_immune_base[u] != 0 {
                    return Err("Attributes combo flags: base source counts missing".into());
                }
                let mut manager = crate::combo_immune::NativeComboManager::new(crate::combo_immune::native_mapping()?);
                for spec in &sources {
                    manager.push_mask(spec.native_abnormal_combos.clone()?, i64::from(spec.combo_immune.clone()?));
                }
                combo_manager = Some(manager);
            }
            let manager=combo_manager.as_mut().unwrap();
            if (immune_direct || manager.get_abnormal_flag(flag))
                && (direct || manager.get_flag_ignoring_combo(flag,immune_combo)) { return Ok(true); }
        }
        Ok(false)
    }

    /// Source snapshot adapter for the existing enabled Buff collection,
    /// like the combo-immunity adapter. It does not implement Attributes'
    /// persistent modifier set, dirty callbacks or non-Buff producers.
    /// AddModifier ELF25c0914..25c0938 gates counter updates on
    /// modifier-set insertion; the same Buff UID therefore contributes once.
    pub(crate) fn native_buff_immune(&self, owner: Uid, flag: i32) -> Result<bool, String> {
        // Validate the query even when the source collection is empty.
        NativeAbnormalCounters::index(flag)?;
        let base = self.world.state_immune.get(owner as usize).ok_or("target Attributes missing")?;
        if *base != 0 {
            return Err("Attributes abnormal immunity: base source counts missing".into());
        }
        let mut counters = NativeAbnormalCounters::new();
        let mut seen = std::collections::HashSet::new();
        for &uid in self.buffs.by_owner.get(owner as usize).into_iter().flatten() {
            if !seen.insert(uid) { continue; }
            let instance = self.buffs.insts.get(uid as usize).ok_or("Attributes Buff source missing")?;
            if instance.finished || !instance.enabled { continue; }
            let spec = self.buffs.specs.get(instance.spec as usize).ok_or("Attributes Buff specification missing")?;
            let mask = spec.native_abnormal_immune.clone()?;
            // A hand-written projected immunity without its source is not a
            // proven zero mask. Never reconstruct raw indices from M1 bits.
            if mask == 0 && spec.abnormal_immune != 0 {
                return Err(format!("buff {}: native abnormalImmunes missing for nonzero projection", spec.key));
            }
            counters.push_masks(0, mask, 0);
        }
        counters.get_immune(flag)
    }
}
