//! AroundTargetRangedAttack serialized inputs for enemy, operator and skill compilers.
//! Runtime count/radius, next projectile key and projectile lists are not these fields.
use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Object {
    pub scope: String,
    pub prefab: String,
    pub class: String,
    pub path: String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
    pub fields: Value,
    pub base_fields: Value,
}
#[derive(Deserialize)]
struct Catalog { schema: String, objects: Vec<Object> }
fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let c: Catalog = serde_json::from_str(crate::rule_data_str!("around_target_inputs.json")).expect("around target inputs");
        assert_eq!(c.schema, "ak_game.around-target-inputs.v1");
        c
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub prefab: String,
    pub path_id: i64,
    pub component_ordinal: usize,
    /// Int32 +0x26c: default input to DoSetData L53-55, not m_projectileCnt.
    pub projectile_count: i32,
    /// Single +0x270: default input to DoSetData L58-60, not m_projectileAroundRadius.
    pub projectile_around_radius: f32,
    /// OnDetached L39 tests +0x274 before calling +0x570 -> slot67
    /// -> RangedAttack.ClearProjectile (virtual-dispatch); execution remains pending.
    pub clear_projectiles_when_detached: bool,
    /// OnCastStart L49 and OnCastOnTarget L74 test +0x275.
    pub create_new_projectile_when_cast_on_target: bool,
    /// _CalculateProjectilesStartDirection L59 tests +0x276.
    pub use_character_direction_as_forward: bool,
    /// Serialized selector dependency, not an instantiated selector.
    pub selector_reference: Option<String>,
    /// RangedAttack.GetProjectileKey L39 reads +0x210. This is not
    /// the next-key cache used by AroundTarget.GetProjectileKey L40-45.
    /// CreateAroundProjectile: +0x8a0 -> slot118 -> that override (virtual-dispatch).
    pub base_projectile_key: Option<String>,
    /// Includes complete inherited active-buff records and metadata; opaque
    /// until the base binder is restored. Loading does not apply those buffs.
    pub base_fields: Value,
}

pub(crate) fn decode(o: &Object) -> Result<Inputs, String> {
    if o.class != "AroundTargetRangedAttack" { return Err("AroundTarget wrong component class".into()); }
    if !matches!(o.scope.as_str(), "enemy" | "operator" | "skill") || o.prefab.is_empty()
        || !o.path.starts_with(&format!("{}/", o.prefab)) {
        return Err("AroundTarget invalid source identity".into());
    }
    let fields = o.fields.as_object().ok_or("AroundTarget fields object missing")?;
    let keys = ["_projectileCnt", "_projectileAroundRadius", "_clearProjectilesWhenDetached",
        "_createNewProjectileWhenCastOnTarget", "_useCharacterDirectionAsForward", "_selector", "_projectileKey"];
    if fields.len() != keys.len() || keys.iter().any(|k| !fields.contains_key(*k)) {
        return Err("AroundTarget missing/unknown member input".into());
    }
    // ctor L37 supplies defaults before deserialization; it does not
    // license filling missing extraction fields. Keep even nonpositive inputs:
    // the count>0 branch belongs to L82, after DoSetData's blackboard.
    let count = o.fields["_projectileCnt"].as_i64().and_then(|n| i32::try_from(n).ok())
        .ok_or("AroundTarget count is not Int32")?;
    let radius = o.fields["_projectileAroundRadius"].as_f64()
        .ok_or("AroundTarget radius is not Single")? as f32;
    if !radius.is_finite() { return Err("AroundTarget non-finite Single radius".into()); }
    let boolean = |key: &str| -> Result<bool, String> {
        match &o.fields[key] {
            Value::Bool(b) => Ok(*b),
            v if v.as_i64() == Some(0) => Ok(false),
            v if v.as_i64() == Some(1) => Ok(true),
            _ => Err(format!("AroundTarget {key}: bool required")),
        }
    };
    let selector = match &o.fields["_selector"] {
        Value::Null => None,
        Value::Object(m) if m.len() == 1 => Some(m.get("$ref").and_then(Value::as_str)
            .filter(|r| r.rsplit_once('#').is_some_and(|(p, c)| !p.is_empty() && !c.is_empty()))
            .ok_or("AroundTarget malformed selector reference")?.to_string()),
        _ => return Err("AroundTarget selector reference shape".into()),
    };
    let projectile = match &o.fields["_projectileKey"] {
        Value::Null => None, Value::String(s) => Some(s.clone()),
        _ => return Err("AroundTarget projectile key is not nullable string".into()),
    };
    if !o.base_fields.is_object() { return Err("AroundTarget inherited fields absent".into()); }
    Ok(Inputs { prefab: o.prefab.clone(), path_id: o.path_id, component_ordinal: o.component_ordinal,
        projectile_count: count, projectile_around_radius: radius,
        clear_projectiles_when_detached: boolean("_clearProjectilesWhenDetached")?,
        create_new_projectile_when_cast_on_target: boolean("_createNewProjectileWhenCastOnTarget")?,
        use_character_direction_as_forward: boolean("_useCharacterDirectionAsForward")?,
        selector_reference: selector, base_projectile_key: projectile, base_fields: o.base_fields.clone() })
}

pub(crate) fn resolve(objects: &[Object], scope: &str, path: &str) -> Result<Inputs, String> {
    let mut matches = objects.iter().filter(|o| o.scope == scope && o.path == path && o.class == "AroundTargetRangedAttack");
    let o = matches.next().ok_or("AroundTarget exact source object missing")?;
    if matches.next().is_some() { return Err("AroundTarget ambiguous same-path object identity".into()); }
    decode(o)
}
pub(crate) fn load(operator: bool, path: &str) -> Result<Inputs, String> {
    resolve(&catalog().objects, if operator { "operator" } else { "enemy" }, path)
}

/// Input stage for skill prefabs outside the existing executable CastSkill
/// shape. The caller still refuses their unclosed blackboard/projectile Hosts.
pub(crate) fn load_skill(prefab: &str) -> Result<std::collections::BTreeMap<String, Inputs>, String> {
    let objects = &catalog().objects;
    let exact = objects.iter().any(|o| o.scope == "skill" && o.prefab == prefab);
    // Match the existing skill asset lookup convention (opskill::prefab),
    // without substituting a skillId for the selected level's prefabId.
    let key = if exact { prefab } else { prefab.split_once('[').map_or(prefab, |(base, _)| base) };
    let mut inputs = std::collections::BTreeMap::new();
    for o in objects.iter().filter(|o| o.scope == "skill" && o.prefab == key) {
        let input = resolve(objects, "skill", &o.path)?;
        if inputs.insert(o.path.clone(), input).is_some() {
            return Err("AroundTarget duplicate skill object identity".into());
        }
    }
    if inputs.is_empty() { return Err("AroundTarget skill source objects missing".into()); }
    Ok(inputs)
}
