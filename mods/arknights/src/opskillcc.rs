//! C10-O skill hit crowd control (backend `OperatorSkillHitCc`): the buffs a
//! skill's attack carries onto the hit target (`_activeBuffs` of the skill
//! prefab's attack ability for next-attack skills, of the operator prefab's
//! skill mode attack for duration skills) and the skill prefab's
//! `BuffAfterAffecting` buffs (on the owner when the skill ends).
//!
//! `data/skill_hit_buffs.json` is made by
//! `m1run --extract-skill-hit-buffs <skills.json> <out>`.
//! Only the shapes M1 runs are named plainly: buff_table `sluggish` / `stun`
//! (`loadFromDB` 1) and an inline `stun` (abnormalFlags [STUNNED] only, no
//! modifiers), template "" / `empty`; anything else is kept as `!<buffKey>`
//! so the skill refuses. The buff life is the skill blackboard value of the
//! buff key (`sluggish`, `stun`; duration skills `attack@<key>`) 假设：
//!
//!.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// One buff entry as M1 names it (module doc).
pub fn buff_entry(b: &Value) -> String {
    let key = b["buffKey"].as_str().unwrap_or("");
    let tpl = b["templateKey"].as_str().unwrap_or("");
    let a = &b["attributes"];
    let empty = |k: &str| a[k].as_array().map_or(true, |x| x.is_empty());
    let db = b["loadFromDB"].as_i64() == Some(1);
    let ok = (tpl.is_empty() || tpl == "empty")
        && match key {
            "sluggish" => db,
            "stun" => db || (a["abnormalFlags"] == json!([0]) && empty("attributeModifiers") && empty("abnormalCombos") && empty("abnormalImmunes") && empty("abnormalAntis")),
            _ => false,
        };
    if ok {
        key.to_string()
    } else {
        format!("!{key}")
    }
}

pub fn buff_list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(buff_entry).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillPrefabBuffs {
    /// `_activeBuffs` of the skill prefab's attack abilities.
    pub attack: Vec<String>,
    /// `BuffAfterAffecting._buffs`.
    pub after: Vec<String>,
}

pub fn extract(skills_json: &Value) -> BTreeMap<String, SkillPrefabBuffs> {
    let mut out = BTreeMap::new();
    let ents = if skills_json["entities"].is_object() { &skills_json["entities"] } else { skills_json };
    for (id, e) in ents.as_object().into_iter().flatten() {
        let mut s = SkillPrefabBuffs::default();
        for c in e["components"].as_array().into_iter().flatten() {
            match c["class"].as_str().unwrap_or("") {
                "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack" => s.attack.extend(buff_list(&c["fields"]["_activeBuffs"])),
                "BuffAfterAffecting" => s.after.extend(buff_list(&c["fields"]["_buffs"])),
                _ => {}
            }
        }
        if !s.attack.is_empty() || !s.after.is_empty() {
            out.insert(id.clone(), s);
        }
    }
    out
}


pub fn get(skill_id: &str) -> Option<&'static SkillPrefabBuffs> {
    static M: std::sync::OnceLock<BTreeMap<String, SkillPrefabBuffs>> = std::sync::OnceLock::new();
    M.get_or_init(|| serde_json::from_str(crate::rule_data_str!("skill_hit_buffs.json")).expect("data/skill_hit_buffs.json")).get(skill_id)
}
