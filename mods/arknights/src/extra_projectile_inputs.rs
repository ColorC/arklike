//! GetProjectileActions L40-51: select action sources for an event.
//! The selection is not a live action list. The base list producer, ActionArray
//! deserializer, AddRange and owner preprocessing remain separate dependencies.
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

pub const CLASS: &str = "RangedAttackWithExtraActions";
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Object {
    pub scope: String,
    pub prefab: String,
    pub path: String,
    pub class: String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
    pub fields: Value,
}
#[derive(Deserialize)]
struct Catalog { schema: String, objects: Vec<Object> }
fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let c: Catalog = serde_json::from_str(crate::rule_data_str!("extra_projectile_inputs.json")).expect("extra projectile inputs");
        assert_eq!(c.schema, "ak_game.extra-projectile-inputs.v1");
        c
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub scope: String,
    pub prefab: String,
    pub path_id: i64,
    pub component_ordinal: usize,
    pub action_event: i32,
    pub overwrite_ability_actions: bool,
    /// Raw serialized ActionArray, NOT its live m_actions field. A null
    /// wrapper is distinct from a wrapper containing an empty serialized list.
    pub actions: Option<Arc<Value>>,
}

/// Dependency order is base first, extra second ( L43-48).
/// Even neither selected does not bypass the preprocessing call at L55:
/// +0x560 -> slot66 -> Ability.PreprocessActionsForProjectile (virtual-dispatch).
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub include_base_actions: bool,
    pub extra_array: Option<Arc<Value>>,
}
impl Inputs {
    pub fn select_event(&self, event: i32) -> Result<Selection, String> {
        //  L43: only event0 and !overwrite read base m_actions+200.
        let include_base_actions = event == 0 && !self.overwrite_ability_actions;
        //  L46-48: do not touch the nullable ActionArray+270 on
        // a nonmatching event. On a match the wrapper itself must exist.
        let extra_array = if event == self.action_event {
            Some(self.actions.clone().ok_or("RangedExtra matching event has null ActionArray (060162fe L47)")?)
        } else { None };
        Ok(Selection { include_base_actions, extra_array })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub input: Inputs,
    /// Event0 and the configured event are the two distinct predicates in
    /// . Other events select neither; no event is renamed to a hit.
    pub selections: BTreeMap<i32, Selection>,
}
impl Plan {
    fn new(input: Inputs) -> Result<Self, String> {
        let mut selections = BTreeMap::new();
        for event in [0, input.action_event] {
            selections.insert(event, input.select_event(event)?);
        }
        Ok(Self { input, selections })
    }
}

pub(crate) fn decode(o: &Object) -> Result<Inputs, String> {
    if o.class != CLASS { return Err("RangedExtra wrong component class".into()); }
    if !["enemies", "operators", "skills", "equips", "tokens", "traps", "tiles", "projectiles", "globalbuffs"].contains(&o.scope.as_str())
        || o.prefab.is_empty() || !(o.path == o.prefab || o.path.starts_with(&format!("{}/", o.prefab))) {
        return Err("RangedExtra invalid source identity".into());
    }
    let fields = o.fields.as_object().ok_or("RangedExtra fields missing")?;
    if fields.len() != 3 || ["_actionEvent", "_overwriteAbilityActions", "_actions"].iter().any(|k| !fields.contains_key(*k)) {
        return Err("RangedExtra missing/unknown member input".into());
    }
    // ctor L37 sets event2 before deserialization; missing source
    // fields are errors, not permission to insert that constructor default.
    let event = o.fields["_actionEvent"].as_i64().and_then(|n| i32::try_from(n).ok())
        .ok_or("RangedExtra action event is not Int32")?;
    let overwrite = match &o.fields["_overwriteAbilityActions"] {
        Value::Bool(b) => *b,
        v if v.as_i64() == Some(0) => false,
        v if v.as_i64() == Some(1) => true,
        _ => return Err("RangedExtra overwrite flag is not bool".into()),
    };
    let actions = match &o.fields["_actions"] {
        Value::Null => None,
        Value::Object(m) if m.len() == 2
            && m.get("SerializedState").is_some_and(|v| v.is_string() || v.is_null())
            && m.get("SerializedObjectReferences").is_some_and(|v| v.is_array() || v.is_null()) => {
                // Retain nested $type/$ref, duplicates, nulls and object refs.
                // Interpreting SerializedState as live nodes is a later Host.
                Some(Arc::new(o.fields["_actions"].clone()))
            }
        _ => return Err("RangedExtra serialized ActionArray shape missing".into()),
    };
    Ok(Inputs { scope: o.scope.clone(), prefab: o.prefab.clone(), path_id: o.path_id,
        component_ordinal: o.component_ordinal, action_event: event,
        overwrite_ability_actions: overwrite, actions })
}

pub(crate) fn resolve(objects: &[Object], path: &str) -> Result<Plan, String> {
    let mut found = objects.iter().filter(|o| o.path == path && o.class == CLASS);
    let o = found.next().ok_or("RangedExtra exact source object missing")?;
    if found.next().is_some() { return Err("RangedExtra ambiguous source object identity".into()); }
    Plan::new(decode(o)?)
}
pub(crate) fn load(path: &str) -> Result<Plan, String> { resolve(&catalog().objects, path) }

pub(crate) fn load_skill(prefab: &str) -> Result<BTreeMap<String, Plan>, String> {
    let objects = &catalog().objects;
    let key = if objects.iter().any(|o| o.scope == "skills" && o.prefab == prefab) { prefab }
        else { prefab.split_once('[').map_or(prefab, |(base, _)| base) };
    let mut plans = BTreeMap::new();
    for o in objects.iter().filter(|o| o.scope == "skills" && o.prefab == key) {
        plans.insert(o.path.clone(), resolve(objects, &o.path)?);
    }
    if plans.is_empty() { return Err("RangedExtra skill source objects missing".into()); }
    Ok(plans)
}
