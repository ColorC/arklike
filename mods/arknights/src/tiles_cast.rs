//! CastTile configuration compiler only; no timer, targeting or execution.
//!
//! Source references supplied by the root session (current rule-spec):
//! CastTile.Init, OnTrigger, _TryCastOnTarget,
//! _TryFindExtraTargets; UniformRandomTrigger.Init
//! (min/max default field +0x30), MoveNext (randomImp.Range(float)).
//! These references describe the intended consumer, not implemented runtime.

use crate::data::Tile;
use crate::nodes::Op;
use crate::tiles::TileAsset;
use serde_json::Value;

#[derive(Clone, Debug)]
pub(crate) struct CastPlan {
    pub actions: Vec<Op>,
    pub on_trigger: Vec<Op>,
    pub to_slot: Vec<Op>,
    pub extra_radius: f64,
    pub only_combat_enemy: bool,
    pub cd_min: f32,
    pub cd_max: f32,
    /// Original float value; negative values are retained, never frames.
    pub pre_delay: f32,
}

fn boolean(value: &Value, key: &str) -> Result<bool, String> {
    value[key]
        .as_bool()
        .or_else(||match value[key].as_i64(){Some(0)=>Some(false),Some(1)=>Some(true),_=>None})
        .ok_or_else(|| format!("CastTile {key}: required boolean"))
}

fn require_flag(value: &Value, key: &str, expected: bool) -> Result<(), String> {
    if boolean(value, key)? != expected {
        return Err(format!("CastTile {key}: only {expected} supported"));
    }
    Ok(())
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    value[key]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("CastTile {key}: required finite number"))
}

fn single(value: f64, field: &str, positive: bool) -> Result<f32, String> {
    let result = value as f32;
    if !value.is_finite() || !result.is_finite() || (positive && result <= 0.0) {
        return Err(format!(
            "CastTile {field}: {}float32 required, got {value:?}",
            if positive {
                "finite positive "
            } else {
                "finite "
            }
        ));
    }
    Ok(result)
}

/// Compile all three lists atomically into a plan, using the caller's existing
/// tiles::Compile scope. The caller owns the CAST (16) gate; no Legacy state is
/// installed here, and prefab default_blackboard is never merged into TileData.
pub(crate) fn compile(tile: &Tile, asset: &TileAsset) -> Result<CastPlan, String> {
    if asset.class != "CastTile" {
        return Err(format!("CastTile class required, got {}", asset.class));
    }
    let expected = ["CastTile", "PhysicsRange", "UniformRandomTrigger"];
    if asset.classes.len() != expected.len()
        || expected
            .iter()
            .any(|name| asset.classes.iter().filter(|c| c.as_str() == *name).count() != 1)
    {
        return Err("CastTile requires exactly CastTile/PhysicsRange/UniformRandomTrigger".into());
    }
    if !asset.enabled {
        return Err("CastTile enabled=true required".into());
    }
    if asset.map_layer != 0 {
        return Err(format!(
            "CastTile map_layer=0 required, got {}",
            asset.map_layer
        ));
    }
    let cast = &asset.cast;
    if !cast.is_object() {
        return Err("CastTile cast: required object".into());
    }
    for key in ["actions", "on_trigger", "to_slot"] {
        if !cast[key].is_array() {
            return Err(format!("CastTile {key}: required array"));
        }
    }
    require_flag(cast, "geometry_supported", true)?;
    require_flag(cast, "range_extendable", false)?;
    require_flag(cast, "range_use_bb_id", false)?;
    // Do not truncate fractional values, coerce strings, or infer a limit.
    if number(cast, "max_count")? != -1.0 {
        return Err("CastTile max_count: only original value -1 supported".into());
    }
    let extra_radius = number(cast, "extra_radius")?;
    if extra_radius < 0.0 {
        return Err("CastTile extra_radius: nonnegative number required".into());
    }
    let only_combat_enemy = boolean(cast, "only_combat_enemy")?;
    let uniform = &cast["uniform"];
    if !uniform.is_object() {
        return Err("CastTile uniform: required object".into());
    }
    require_flag(uniform, "enabled", true)?;
    let pre_delay = single(number(uniform, "pre_delay")?, "uniform.pre_delay", false)?;
    let default_interval = single(
        number(uniform, "default_interval")?,
        "uniform.default_interval",
        true,
    )?;

    // Preserve the stored numeric values. No missing numeric lookup becomes 0.
    // Reject nonfinite entries before a downstream node could mask them.
    for (key, value, _) in &tile.blackboard {
        if !value.is_finite() {
            return Err(format!("CastTile blackboard {key}: nonfinite number"));
        }
    }
    let entry = |key: &str| {
        tile.blackboard
            .iter()
            .find(|e| e.0.eq_ignore_ascii_case(key))
    };
    let bb = |key: &str| entry(key).map(|e| e.1);
    let bb_str = |key: &str| entry(key).and_then(|e| e.2.clone());
    let interval = |key: &str| -> Result<f32, String> {
        match entry(key) {
            None => Ok(default_interval),
            Some((_, value, None)) => single(*value, key, true),
            Some(_) => Err(format!(
                "CastTile blackboard {key}: numeric interval required"
            )),
        }
    };
    // Init reads native Single values before Mathf.Max, preserving float32
    // rounding. Invalid inputs are rejected before max can hide them.
    if let Some((_,value,text))=entry("max_cnt") {
        if text.is_some()||*value!=-1.0 {return Err("CastTile max_cnt override: finite trigger limit Host not installed".into());}
    }
    if let Some(value)=bb("range_radius") {
        if value as f32!=extra_radius as f32 {return Err("CastTile range_radius override differs from original collider".into());}
    }
    if bb_str("range_id").is_some_and(|v|!v.is_empty()) {return Err("CastTile range_id override not installed for PhysicsRange".into());}
    let cd_min = interval("cd_min")?;
    let cd_max = cd_min.max(interval("cd_max")?);

    // Non-buff Cx is provided by the shared tile-action compiler. A failure in
    // any list returns no CastPlan; no partial plan escapes to the consumer.
    let actions = crate::nodes::compile_tile_actions(&cast["actions"], &bb, &bb_str)
        .map_err(|e| format!("CastTile actions: {e}"))?;
    let on_trigger = crate::nodes::compile_tile_actions(&cast["on_trigger"], &bb, &bb_str)
        .map_err(|e| format!("CastTile on_trigger: {e}"))?;
    let to_slot = crate::nodes::compile_tile_actions(&cast["to_slot"], &bb, &bb_str)
        .map_err(|e| format!("CastTile to_slot: {e}"))?;

    Ok(CastPlan {
        actions,
        on_trigger,
        to_slot,
        extra_radius,
        only_combat_enemy,
        cd_min,
        cd_max,
        pre_delay,
    })
}

/// Original current81 root circles of the exact eight-level enemy inventory.
/// No block radius, halfBodyWidth or missing-asset fallback supplies geometry.
pub(crate) fn enemy_radius(key:&str)->Result<f64,String> {
    use std::sync::OnceLock;
    static TABLE:OnceLock<Value>=OnceLock::new();
    let table=TABLE.get_or_init(||serde_json::from_str(crate::rule_data_str!("tile_cast_enemy_collisions.json")).expect("current enemy collision facts"));
    let a=&table["entities"][key];
    if a["status"].as_str()!=Some("ok")||a["class"].as_str()!=Some("CircleCollider2D") {return Err(format!("CastTile enemy {key}: original root circle missing/unsupported"));}
    for k in ["enabled","is_trigger","active","parentless"] {
        if a[k].as_bool()!=Some(true){return Err(format!("CastTile enemy {key}: collider {k}"));}
    }
    if a["collider_count"].as_u64()!=Some(1)||a["layer"].as_u64()!=Some(9) {return Err(format!("CastTile enemy {key}: root layer/count"));}
    for (k,axes,expected) in [("offset",&["x","y"][..],0.0),("scale",&["x","y","z"][..],1.0),("rotation",&["x","y","z"][..],0.0)] {
        for axis in axes {if a[k][*axis].as_f64()!=Some(expected){return Err(format!("CastTile enemy {key}: collider {k}.{axis}"));}}
    }
    if a["rotation"]["w"].as_f64()!=Some(1.0){return Err(format!("CastTile enemy {key}: collider rotation.w"));}
    a["radius"].as_f64().filter(|r|r.is_finite()&&*r>0.0).ok_or_else(||format!("CastTile enemy {key}: original radius"))
}

/// A planar rotation cannot change a zero-offset circle. Prefab editor root
/// translation is replaced by the represented runtime root position.
/// Keep the raw table's unknown status; accept only this proven shape subset.
pub(crate) fn character_radius(key:&str)->Result<f64,String> {
    match crate::physical_range::character_circle_radius(key) {
        Ok(r)=>return Ok(r),
        Err(crate::physical_range::CollisionError::MissingAsset(_))=>{},
        Err(e)=>return Err(e.to_string()),
    }
    use std::sync::OnceLock;
    static TABLE:OnceLock<Value>=OnceLock::new();
    let table=TABLE.get_or_init(||serde_json::from_str(crate::rule_data_str!("tile_cast_character_collisions.json")).expect("current cast Character collision facts"));
    let a=&table["entities"][key];
    character_radius_from_asset(key,a)
}
fn character_radius_from_asset(key:&str,a:&Value)->Result<f64,String>{
    let error=||format!("CastTile Character {key}: original single root circle/planar transform not supported");
    let all=a["all_colliders"].as_array().ok_or_else(error)?;
    let flag=|v:&Value|v.as_bool().or_else(||match v.as_i64(){Some(0)=>Some(false),Some(1)=>Some(true),_=>None});
    // Character.OnAwake gets its collider on the root GameObject. Child
    // ability-range colliders do not change that main body or its radius.
    let mut roots=Vec::new();
    for c in all {if flag(&c["is_root"]).ok_or_else(error)?{roots.push(c);}}
    if roots.len()!=1||a["root_collider_count"].as_u64()!=Some(1){return Err(error());}
    let c=roots[0];
    if c["class"].as_str()!=Some("CircleCollider2D")||flag(&c["is_root"])!=Some(true) {return Err(error());}
    for k in ["enabled","is_trigger","active"] {if flag(&c[k])!=Some(true){return Err(error());}}
    if !matches!(c["layer"].as_i64(),Some(9|10)){return Err(error());}
    for axis in ["x","y"] {if c["offset"][axis].as_f64()!=Some(0.0){return Err(error());}}
    let chain=c["parent_chain"].as_array().ok_or_else(error)?;
    if chain.len()!=1||flag(&chain[0]["active"])!=Some(true){return Err(error());}
    let t=&chain[0]["raw_transform"];
    if t["has_parent"].as_bool()!=Some(false){return Err(error());}
    for axis in ["x","y","z"] {if t["m_LocalScale"][axis].as_f64()!=Some(1.0){return Err(error());}}
    let q=&t["m_LocalRotation"];
    if q["x"].as_f64()!=Some(0.0)||q["y"].as_f64()!=Some(0.0){return Err(error());}
    let z=q["z"].as_f64().filter(|v|v.is_finite()).ok_or_else(error)?;
    let w=q["w"].as_f64().filter(|v|v.is_finite()).ok_or_else(error)?;
    if z==0.0&&w==0.0 {return Err(error());}
    c["radius"].as_f64().filter(|v|v.is_finite()&&*v>0.0).ok_or_else(error)
}

#[cfg(all(test, feature = "repo-tests"))]
mod predefined_body_tests {
    use super::*;
    fn asset()->Value{serde_json::from_str::<Value>(crate::rule_data_str!("tile_cast_character_collisions.json")).unwrap()["entities"]["trap_086_larva"].clone()}
    // TEXT 预置装置 "所在的格子": ability range volumes are independent
    // from the device body that occupies its tile.
    #[test]
    fn child_ability_ranges_do_not_replace_the_main_root_body(){
        assert_eq!(character_radius_from_asset("asset",&asset()).unwrap(),0.25);
    }
    // TEXT 预置装置 "所在的格子": ambiguous root bodies remain unsupported;
    // a child's range cannot supply a missing or second main collider.
    #[test]
    fn missing_or_multiple_root_bodies_still_refuse(){
        let mut a=asset();a["all_colliders"][0]["is_root"]=false.into();
        assert!(character_radius_from_asset("asset",&a).is_err());
        let mut a=asset();a["all_colliders"][1]["is_root"]=true.into();
        assert!(character_radius_from_asset("asset",&a).is_err());
    }
}
