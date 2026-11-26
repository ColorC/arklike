//! Serialized summon root identity. This is no ability/payload admission.
use serde_json::Value;
use std::sync::OnceLock;

fn data() -> &'static Value {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("token_native_roots.json"))
        .expect("native token root identity/scalar inputs"))
}

pub(crate) fn root(key: &str) -> Option<&'static Value> {
    data()["entities"].get(key)
}

pub(crate) fn kind(key: &str) -> Result<&'static str, String> {
    root(key).and_then(|v|v["class"].as_str())
        .ok_or_else(||format!("{key}: actual token root class source missing"))
}
