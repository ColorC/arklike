//! C20 (`1`): operator skill begin-animation (chant) lengths
//! (`data/skill_begin_anim.json`, `tools/extract_skill_begin_anim.py` over
//! the bindings mirror: animator key -> clip length per skeleton set).
//!
//! `BasicSkill.PlayBeginAnimation` d__241: the owner plays the
//! skill's begin animation at speed 1 and the skill waits
//! `AsyncUtil.WaitForFixedSeconds(length)` before `BasicSkill.DoStartSkill`;
//! a length <= 0 (GetAnimationTime fails: no animator key, no clip) starts
//! at once.

use crate::fp::Fp;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Key {
    front: Option<f64>,
    #[serde(default)]
    back: Option<Option<f64>>,
}

#[derive(Deserialize)]
struct Unit {
    keys: BTreeMap<String, Key>,
    #[serde(default)]
    refused: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawFile {
    units: BTreeMap<String, Unit>,
}


fn data() -> &'static BTreeMap<String, Unit> {
    static D: OnceLock<BTreeMap<String, Unit>> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str::<RawFile>(crate::rule_data_str!("skill_begin_anim.json")).expect("skill_begin_anim.json").units)
}

/// The chant length of animator key `key` of operator `char_id` (`back`:
/// the back skeleton, the owner facing up 假设：). Ok(None): no
/// wait; Err: the length is not determined by the data.
pub fn chant(char_id: &str, key: &str, back: bool) -> Result<Option<Fp>, String> {
    if key.is_empty() {
        return Ok(None);
    }
    let Some(u) = data().get(char_id) else { return Err(format!("{char_id}: skeleton not in the mirror")) };
    if let Some(why) = u.refused.get(key) {
        return Err(format!("{char_id}:{key}: {why}"));
    }
    let Some(k) = u.keys.get(key) else { return Ok(None) };
    let v = if back { k.back.unwrap_or(k.front) } else { k.front };
    Ok(v.filter(|x| *x > 0.0).map(Fp::from_data))
}
