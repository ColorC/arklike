//! Native buff templates that fan rows may name (`templateKey` on unit rule,
//! extra slot and operator buff rows) beyond the ones the extracted prefab /
//! global tables already carry: `data/fan_templates.json`, copied as authored
//! from `buff_template_data.json` (generator: line C
//! `tools/gen_fan_templates.py`). Looked up last, so a key any other table
//! knows keeps that table's entry; for the rest the template body is compiled
//! by the ordinary node interpreter, and nodes it does not run are refused
//! by name as for any other template.
use crate::prefab::TemplateInfo;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn table() -> &'static BTreeMap<String, TemplateInfo> {
    static D: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    D.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(crate::rule_data_str!("fan_templates.json")).expect("data/fan_templates.json");
        let mut out = BTreeMap::new();
        for (k, t) in v["templates"].as_object().into_iter().flatten() {
            let mut kinds = Vec::new();
            crate::prefab::node_kinds(&t["eventToActions"], &mut kinds);
            let on_event_priority = t.get("onEventPriority").cloned();
            out.insert(k.clone(), TemplateInfo { on_event_priority, kinds, body: Some(serde_json::json!({"eventToActions": t["eventToActions"]})) });
        }
        out
    })
}

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    table().get(key).or_else(|| inline_table().lock().unwrap().get(key).copied())
}

/// Template bodies written inline on fan rows (`eventToActions`, the native
/// BuffTemplate field), keyed by a digest of the body: the same body is one
/// template however many rows or battles carry it.
fn inline_table() -> &'static std::sync::Mutex<BTreeMap<String, &'static TemplateInfo>> {
    static D: OnceLock<std::sync::Mutex<BTreeMap<String, &'static TemplateInfo>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// Register an inline body; returns the template key a row names it by.
pub(crate) fn inline(event_to_actions: &serde_json::Value) -> String {
    let text = event_to_actions.to_string();
    // FNV-1a 64 over the serialized body (serde_json keeps object order).
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    let key = format!("$inline:{h:016x}");
    let mut t = inline_table().lock().unwrap();
    t.entry(key.clone()).or_insert_with(|| {
        let mut kinds = Vec::new();
        crate::prefab::node_kinds(event_to_actions, &mut kinds);
        // BuffTemplate.onEventPriority: DEFAULT, as the original relic templates carry it.
        Box::leak(Box::new(TemplateInfo { on_event_priority: Some(serde_json::json!("DEFAULT")), kinds, body: Some(serde_json::json!({"eventToActions": event_to_actions})) }))
    });
    key
}
