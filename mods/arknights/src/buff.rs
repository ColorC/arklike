//! Rule-pack buff specification and gamedata table builder over [`td_core::buff::BuffStore`].

use crate::attributes::{Attr, FormulaItem};
use crate::fp::Fp;

pub use td_core::buff::{
    AddOutcome,
    AttackMod, BuffInst, BuffSpecView, BuffUid, OverrideType, SourceKind, SpecId, TickOutcome,
    ABN_ALLY_TARGET_FREE, ABN_BLOCK_FREE, ABN_CAMOUFLAGE, ABN_COLD, ABN_DISABLE_COMBAT,
    ABN_DISARMED, ABN_DISARMED_ANY, ABN_DISARMED_COMBAT, ABN_ELEMENT_FREE_ALL, ABN_FEARED,
    ABN_FORCE_DISARMED, ABN_FROZEN, ABN_HEAL_FREE, ABN_HIDDEN, ABN_INVINCIBLE, ABN_INVISIBLE,
    ABN_LEVITATE, ABN_PALSY, ABN_SELECTION_ONLY, ABN_SILENCED, ABN_SKILL_NOT_ACTIVATABLE,
    ABN_SLEEP, ABN_SP_MODIFY_STOPPED, ABN_SP_RECOVER_STOPPED, ABN_STUNNED, ABN_TARGET_FREE,
    ABN_TARGET_FREE_SET, ABN_UNBALANCE_IMMUNE, ABN_UNDEADABLE, ABN_UNMOVABLE, ABN_UNMOVABLE_ANY,
    ABN_UNMOVABLE_PRIVATE,
};


/// Map extended numeric flag ids (18, 20) to status bits.
pub fn abn_from_native_c23(v: i64) -> Option<u32> {
    match v {
        18 => Some(ABN_FORCE_DISARMED),
        20 => Some(ABN_DISABLE_COMBAT),
        _ => None,
    }
}

/// Fold private unmovable bit into public `ABN_UNMOVABLE` for observable events.
pub fn abn_visible(bits: u32) -> u32 {
    if bits & ABN_UNMOVABLE_PRIVATE != 0 {
        (bits & !ABN_UNMOVABLE_PRIVATE) | ABN_UNMOVABLE
    } else {
        bits
    }
}

/// Map numeric status flag id to an immunity bit.
pub fn abn_immune_from_native(v: i64) -> Option<u32> {
    match v {
        16 => Some(ABN_FROZEN),
        _ => abn_from_native(v),
    }
}

/// Map numeric status flag id to an active status bit.
pub fn abn_from_native(v: i64) -> Option<u32> {
    match v {
        0 => Some(ABN_STUNNED),
        1 => Some(ABN_SP_RECOVER_STOPPED),
        2 => Some(ABN_TARGET_FREE),
        3 => Some(ABN_BLOCK_FREE),
        4 => Some(ABN_HIDDEN),
        5 => Some(ABN_INVINCIBLE),
        6 => Some(ABN_UNDEADABLE),
        7 => Some(ABN_HEAL_FREE),
        8 => Some(ABN_UNBALANCE_IMMUNE),
        9 => Some(ABN_INVISIBLE),
        11 => Some(ABN_DISARMED),
        12 => Some(ABN_SILENCED),
        13 => Some(ABN_UNMOVABLE),
        15 => Some(ABN_ALLY_TARGET_FREE),
        16 => Some(ABN_FROZEN),
        17 => Some(ABN_CAMOUFLAGE),
        21 => Some(ABN_ELEMENT_FREE_ALL),
        22 => Some(ABN_UNMOVABLE_PRIVATE),
        23 => Some(ABN_COLD),
        24 => Some(ABN_SKILL_NOT_ACTIVATABLE),
        25 => Some(ABN_LEVITATE),
        29 => Some(ABN_SP_MODIFY_STOPPED),
        31 => Some(ABN_DISARMED_COMBAT),
        33 => Some(ABN_FEARED),
        _ => None,
    }
}

/// Trigger-bearing part of a buff (what it does besides attribute modifiers).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    None,
    /// The owner's next normal attack becomes a skill attack; the buff is
    /// consumed by that attack.
    NextAttack(AttackMod),
    /// Every attack while the buff lasts.
    AttackModifier(AttackMod),
    /// A bound buff-template program (`template.rs`), index into `Battle::programs`.
    Template(u32),
}

#[derive(Clone, Debug)]
pub struct BuffSpec {
    /// Text/effect association; observation metadata only.
    pub evidence: Option<crate::evidence::EffectBinding>,
    /// Explicit source-empty trigger action list flag.
    pub trigger_actions_known_empty: bool,
    /// Signed trigger count, independent of a valid timer.
    pub trigger_count: Result<i32, String>,
    /// Complete original template proves ability event lists are empty.
    pub native_ability_events_empty: bool,
    pub key: String,
    /// Empty = no override group.
    pub override_key: String,
    pub override_type: OverrideType,
    /// Group stack cap; < 0 unlimited.
    pub max_stack: i32,
    pub refresh_when_stack_max: bool,
    pub clear_all_when_time_up: bool,
    /// `maxValidStackCnt`: < 0 unlimited; else cap over enabled instances of the key.
    pub max_valid_stack: i32,
    pub independent_source: bool,
    /// Per-stack modifiers (value before ProcessFinalScaler).
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub abnormal: u32,
    /// Executed abnormal immunity bits.
    pub abnormal_immune: u32,
    /// Original buff abnormalImmunes mask; Err preserves unavailable input.
    pub native_abnormal_immune: Result<i64, String>,
    /// Original direct flag / combo masks.
    pub native_abnormal_flags: Result<i64, String>,
    pub native_abnormal_combos: Result<i64, String>,
    /// Combo-immunity bitmask (`combo_immune::mask`).
    pub combo_immune: Result<u8, String>,
    /// `BuffData.priority`; < 0 = auto.
    pub priority: i64,
    /// Event dispatch priority, independent of override priority.
    pub on_event_priority: i32,
    pub event_priority_error: Option<String>,
    /// None = infinite.
    pub life: Option<Fp>,
    pub effect: Effect,
    pub source_kind: SourceKind,
    /// Node-interpreter graph of the buff template (`nodes.rs`).
    pub graph: Option<std::sync::Arc<crate::nodes::Graph>>,
    /// Lifetime 0 that finishes at the first tick.
    pub limited_zero: bool,
    /// Immediate finish flag, distinct from a zero-duration skill holder.
    pub finish_immediately: bool,
    /// Status-resistable flag.
    pub status_resistable: bool,
    /// `ignoreTargetSide: true` custom buff flag.
    pub side_any: bool,
    /// Custom row factors `[taken, dealt, heal received]`; ONE = none.
    pub fan_scale: [Fp; 3],
    /// Custom row `damageTakenFrom` filter.
    pub fan_taken_from: u8,
    /// Custom row `forbidRetreat` flag.
    pub forbid_retreat: bool,
    /// Bound from a custom row naming a template: custom event lanes run its graph.
    pub fan_row: bool,
}

impl BuffSpec {
    /// A plain spec: own key as group key, DEFAULT, one stack.
    pub fn simple(
        key: impl Into<String>,
        source_kind: SourceKind,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Self {
        let key = key.into();
        BuffSpec {
            evidence: None,
            trigger_actions_known_empty: false,
            trigger_count: Ok(0),
            native_ability_events_empty: false,
            override_key: key.clone(),
            key,
            override_type: OverrideType::Default,
            max_stack: 1,
            refresh_when_stack_max: false,
            clear_all_when_time_up: false,
            max_valid_stack: -1,
            independent_source: false,
            mods,
            abnormal: 0,
            abnormal_immune: 0,
            native_abnormal_immune: Ok(0),
            native_abnormal_flags: Ok(0),
            native_abnormal_combos: Ok(0),
            combo_immune: Ok(0),
            priority: -1,
            on_event_priority: 0,
            event_priority_error: None,
            life,
            effect: Effect::None,
            source_kind,
            graph: None,
            limited_zero: false,
            finish_immediately: false,
            status_resistable: false,
            side_any: false,
            fan_scale: [Fp::ONE; 3],
            fan_taken_from: 0,
            forbid_retreat: false,
            fan_row: false,
        }
    }

    pub fn effective_priority(&self) -> i64 {
        if self.priority >= 0 {
            return self.priority;
        }
        let sum: f64 = self.mods.iter().map(|m| m.2.to_f64()).sum();
        (sum * 1000.0).round() as i64
    }
}

impl BuffSpecView for BuffSpec {
    fn key(&self) -> &str {
        &self.key
    }
    fn override_key(&self) -> &str {
        &self.override_key
    }
    fn override_type(&self) -> OverrideType {
        self.override_type
    }
    fn max_stack(&self) -> i32 {
        self.max_stack
    }
    fn refresh_when_stack_max(&self) -> bool {
        self.refresh_when_stack_max
    }
    fn clear_all_when_time_up(&self) -> bool {
        self.clear_all_when_time_up
    }
    fn max_valid_stack(&self) -> i32 {
        self.max_valid_stack
    }
    fn independent_source(&self) -> bool {
        self.independent_source
    }
    fn mods(&self) -> &[(Attr, FormulaItem, Fp)] {
        &self.mods
    }
    fn abnormal(&self) -> u32 {
        self.abnormal
    }
    fn abnormal_immune(&self) -> u32 {
        self.abnormal_immune
    }
    fn effective_priority(&self) -> i64 {
        BuffSpec::effective_priority(self)
    }
    fn on_event_priority(&self) -> i32 {
        self.on_event_priority
    }
    fn life(&self) -> Option<Fp> {
        self.life
    }
    fn status_resistable(&self) -> bool {
        self.status_resistable
    }
    fn trigger_count(&self) -> Option<i32> {
        self.trigger_count.as_ref().ok().copied()
    }
    fn side_any(&self) -> bool {
        self.side_any
    }
    fn has_damage_scale(&self) -> bool {
        self.fan_scale != [Fp::ONE; 3]
    }
    fn forbids_retreat(&self) -> bool {
        self.forbid_retreat
    }
}

/// Rule-pack buff store backed by [`td_core::buff::BuffStore`].
pub type BuffStore = td_core::buff::BuffStore<BuffSpec>;

// ------------------------------------------------------------ buff_table ---

/// Build a spec from a `buff_table.json` entry (`BuffData` fields).
pub fn spec_from_buff_table(
    v: &serde_json::Value,
    life: Option<Fp>,
    source_kind: SourceKind,
) -> Result<BuffSpec, String> {
    spec_from_buff_table_flags(v, life, source_kind, false)
}

/// As [`spec_from_buff_table`], optionally decoding every supported status flag
/// when `fan_flags` is true.
pub fn spec_from_buff_table_flags(
    v: &serde_json::Value,
    life: Option<Fp>,
    source_kind: SourceKind,
    fan_flags: bool,
) -> Result<BuffSpec, String> {
    let key = v["buffKey"].as_str().unwrap_or("").to_string();
    let mut mods = Vec::new();
    for m in v["attributes"]["attributeModifiers"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let at = m["attributeType"].as_i64().unwrap_or(-1);
        let a = Attr::from_native(at)
            .ok_or_else(|| format!("{key}: attributeType {at} not executed"))?;
        if m["loadFromBlackboard"].as_bool() == Some(true) {
            return Err(format!(
                "{key}: loadFromBlackboard modifier needs a blackboard"
            ));
        }
        mods.push((
            a,
            FormulaItem::from_native(m["formulaItem"].as_i64().unwrap_or(0)),
            Fp::from_data(m["value"].as_f64().unwrap_or(0.0)),
        ));
    }
    let mut abnormal = 0;
    for f in v["attributes"]["abnormalFlags"]
        .as_array()
        .into_iter()
        .flatten()
    {
        match f.as_str() {
            Some("STUNNED") => abnormal |= ABN_STUNNED,
            Some(name) if fan_flags => {
                abnormal |= crate::prefab::abnormal_flag_value(name)
                    .and_then(|n| abn_from_native(n).or_else(|| abn_from_native_c23(n)))
                    .ok_or_else(|| format!("{key}: abnormal flag {name:?} not executed"))?;
            }
            other => return Err(format!("{key}: abnormal flag {other:?} not executed")),
        }
    }
    for (field, kind) in [
        ("abnormalAntis", crate::combo_immune::NativeListKind::Flags),
        (
            "abnormalCombos",
            crate::combo_immune::NativeListKind::Combos,
        ),
    ] {
        if let Some(input) = v["attributes"].get(field) {
            if crate::combo_immune::native_list_mask(input, kind)? != 0 {
                return Err(format!(
                    "{key}: abnormal antis / combos attribute/status host missing"
                ));
            }
        }
    }
    let priority_input = crate::prefab::PrefabBuff {
        key: key.clone(),
        template: v["templateKey"].as_str().unwrap_or("").to_string(),
        override_on_event_priority: match v.get("overrideOnEventPriority") {
            Some(serde_json::Value::Bool(b)) => Some(*b),
            Some(serde_json::Value::Number(n)) if n.as_i64() == Some(0) => Some(false),
            Some(serde_json::Value::Number(n)) if n.as_i64() == Some(1) => Some(true),
            _ => None,
        },
        on_event_priority: v.get("onEventPriority").cloned(),
        ..Default::default()
    };
    let event_priority = crate::component::resolve_buff_event_priority(&priority_input);
    let disable = v["disableOverride"].as_bool().unwrap_or(false);
    let ok = v["overrideKey"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(BuffSpec {
        evidence: None,
        trigger_actions_known_empty: v["templateKey"]
            .as_str()
            .is_some_and(crate::buff_key_trigger::trigger_actions_empty),
        trigger_count: Ok(crate::buff_key_trigger::table_count(v)?),
        native_ability_events_empty: false,
        override_key: if disable {
            String::new()
        } else {
            ok.unwrap_or_else(|| key.clone())
        },
        key,
        override_type: OverrideType::from_native(v["overrideType"].as_i64().unwrap_or(0)),
        max_stack: v["maxStackCnt"].as_i64().unwrap_or(1) as i32,
        refresh_when_stack_max: v["refreshRemainingTimeWhenStackMax"]
            .as_bool()
            .unwrap_or(false),
        clear_all_when_time_up: v["clearAllStackCntWhenTimeUp"]
            .as_bool()
            .unwrap_or(false),
        max_valid_stack: v["stackCap"].as_i64().map_or(-1, |n| n as i32),
        independent_source: v["independentCharacterSource"].as_bool().unwrap_or(false),
        mods,
        abnormal,
        abnormal_immune: 0,
        native_abnormal_immune: crate::abnormal::table_immune_input(&v["attributes"]),
        native_abnormal_flags: crate::abnormal::table_mask_input(
            &v["attributes"],
            "abnormalFlags",
            crate::combo_immune::NativeListKind::Flags,
        ),
        native_abnormal_combos: crate::abnormal::table_mask_input(
            &v["attributes"],
            "abnormalCombos",
            crate::combo_immune::NativeListKind::Combos,
        ),
        combo_immune: crate::combo_immune::mask(
            &v["attributes"]["abnormalComboImmunes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| x.to_string())
                .collect::<Vec<_>>(),
        ),
        priority: v["priority"].as_i64().unwrap_or(-1),
        on_event_priority: event_priority.clone().unwrap_or(0),
        event_priority_error: event_priority.err(),
        life,
        effect: Effect::None,
        source_kind,
        graph: None,
        limited_zero: false,
        finish_immediately: false,
        status_resistable: match v["statusResistable"].as_i64() {
            Some(1) | Some(-255) => true,
            Some(2) | Some(-254) | Some(258) => abnormal & ABN_STUNNED != 0,
            _ => false,
        },
        side_any: v["ignoreTargetSide"].as_bool().unwrap_or(false),
        fan_scale: crate::fan_buff::row_scales(v)
            .map_err(|e| format!("{}: {e}", v["buffKey"].as_str().unwrap_or("")))?,
        fan_taken_from: crate::fan_buff::taken_from(v)
            .map_err(|e| format!("{}: {e}", v["buffKey"].as_str().unwrap_or("")))?,
        forbid_retreat: v["forbidRetreat"].as_bool().unwrap_or(false),
        fan_row: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atk(key: &str, ot: OverrideType, v: f64, life: Option<i64>) -> BuffSpec {
        let mut s = BuffSpec::simple(
            key,
            SourceKind::Skill,
            life.map(Fp::from_int),
            vec![(Attr::Atk, FormulaItem::Multiplier, Fp::from_data(v))],
        );
        s.override_type = ot;
        s
    }

    #[test]
    fn default_group_keeps_incumbent_on_equal_priority_and_promotes_on_finish() {
        let mut st = BuffStore::default();
        let a = st.register(atk("k", OverrideType::Default, 0.2, Some(5)));
        let b = st.register(atk("k", OverrideType::Default, 0.2, Some(10)));
        let AddOutcome::New {
            uid: u1,
            enabled: true,
            ..
        } = st.add(a, 0, None)
        else {
            panic!()
        };
        let AddOutcome::New {
            uid: u2,
            enabled: false,
            ..
        } = st.add(b, 0, Some(3))
        else {
            panic!()
        };
        assert_eq!(st.owner_mods(0).count(), 1);
        assert!(st.contains_enabled_from(0, "k", None));
        assert!(!st.contains_enabled_from(0, "k", Some(3)));
        assert_eq!(st.finish(u1), Some(u2));
        assert!(st.insts[u2 as usize].enabled);
        assert!(st.contains_enabled(0, "k", None));
        assert!(!st.contains_enabled_from(0, "k", None));
        assert!(st.contains_enabled_from(0, "k", Some(3)));
    }
}
