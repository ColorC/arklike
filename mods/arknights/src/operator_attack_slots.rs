//! Character attack search's NeverTrigger branch, with exact authored slots.
//! This does not implement the remaining trigger classes or CastToTarget.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Object {
    pub path: String,
    pub class: String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Mode {
    #[serde(rename = "mode_node")]
    pub source: Object,
    pub attack: Option<Object>,
    pub combat: Option<Object>,
    pub attack_trigger: Option<Object>,
}

#[derive(Deserialize)]
struct Catalog { schema: String, units: BTreeMap<String, Vec<Mode>> }

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let c: Catalog = serde_json::from_str(crate::rule_data_str!("operator_attack_slots.json")).expect("operator attack slots");
        assert_eq!(c.schema, "ak_game.operator-attack-slots.v1");
        c
    })
}

pub(crate) fn modes(unit: &str) -> Option<&'static [Mode]> {
    catalog().units.get(unit).map(Vec::as_slice)
}

///  L112-120: +0xab0 -> slot151 -> Character.get_attackTrigger
///  (virtual-dispatch), then +0x210 -> slot13 -> NeverTrigger.Search.
/// Ordinary Search: CBZ x0 at reaches RET without a
/// write to x0, so a null hotfix pointer is also the false return. The C at
/// L29-38 has a wrong void return type; this proof uses the existing bytes.
/// A replacement/provider is a separate producer, never implicitly ignored.
pub(crate) fn never_search(mode: &Mode, replacement: bool) -> Result<bool, String> {
    let Some(trigger) = mode.attack_trigger.as_ref().filter(|t| t.class == "NeverTrigger") else {
        return Ok(false);
    };
    if mode.attack.is_none() {
        return Err(format!("{}: NeverTrigger without actual attack object", trigger.path));
    }
    if replacement {
        return Err(format!("{}: Character06012851 replacement trigger producer pending", trigger.path));
    }
    if mode.combat.is_some() {
        return Err(format!("{}: independent combat slot search Host pending", trigger.path));
    }
    Ok(true)
}

/// A known affected owner with an absent/unknown mode must not silently use
/// Default or borrow a skill mode. Unaffected owners keep their existing Host.
pub(crate) fn suppress_search(unit: &str, mode: Option<usize>, replacement: bool) -> Result<bool, String> {
    let Some(modes) = modes(unit) else { return Ok(false) };
    let index = mode.ok_or_else(|| format!("{unit}: native current mode is unknown"))?;
    let input = modes.get(index).ok_or_else(|| format!("{unit}: native mode {index} outside authored array"))?;
    never_search(input, replacement)
}
