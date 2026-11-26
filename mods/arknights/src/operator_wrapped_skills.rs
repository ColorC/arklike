//! Review round 5: operator skill prefabs whose cast ability is an
//! `ActiveAbilityWrapper` (data/operator_wrapped_skills.json, made by
//! scripts/m1_extract_operator_wrapped_skills.py from the interpreter
//! bindings and the battle buff table). The records have the shape of
//! data/predefined_prefabs.json `skills`, so the operator route shares the
//! predefined wrapped-skill compile (trap_runtime.rs `compile_wrapped_skill`).
use serde_json::Value;
use std::sync::OnceLock;

fn doc() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| {
        let d: Value = serde_json::from_str(crate::rule_data_str!("operator_wrapped_skills.json")).expect("operator wrapped skill data");
        assert_eq!(d["schema"], "ak_game.operator-wrapped-skills.v1");
        d
    })
}

/// The raw skill record of prefab `prefab_id` (`skcom_x[n]` falls back to
/// `skcom_x`, as opskill::prefab).
pub fn skill(prefab_id: &str) -> Option<&'static Value> {
    let s = &doc()["skills"];
    s.get(prefab_id).or_else(|| prefab_id.split_once('[').and_then(|(b, _)| s.get(b)))
}

/// Buff templates these skills reference that no other embedded store holds.
pub fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static TEMPLATES: OnceLock<std::collections::BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    TEMPLATES.get_or_init(|| serde_json::from_value(doc()["templates"].clone()).expect("operator wrapped skill templates")).get(key)
}

/// Every extracted skill id (census / tests).
pub fn skill_ids() -> Vec<&'static str> {
    doc()["skills"].as_object().map(|o| o.keys().map(String::as_str).collect()).unwrap_or_default()
}
