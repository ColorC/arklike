//! Candidate only: current81 CreepTile.Init configuration subset.
//! Requires TileAsset.creep and TilePlan.creep supplied by the integrating host.

use crate::data::Tile;
use crate::fp::Fp;
use crate::tiles::{TileAsset, TilePlan};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct CreepPlan {
    pub default_mode: i32,
    pub creep_mode: i32,
    pub origin_mode: i32,
    pub protect: Fp,
    pub started: Fp,
    pub range_id: String,
    pub stop: TilePlan,
    pub rune_min_block: Option<i32>,
}

fn integer(value: f64, field: &str) -> Result<i32, String> {
    if !value.is_finite()
        || value.fract() != 0.0
        || value < f64::from(i32::MIN)
        || value > f64::from(i32::MAX)
    {
        return Err(format!(
            "CreepTile {field}: finite int32 required ({value:?})"
        ));
    }
    Ok(value as i32)
}

fn number(v: &Value, field: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("CreepTile {field}: finite number required"))
}

fn flag(v: &Value, field: &str, expected: bool) -> Result<(), String> {
    let actual = v.as_bool().or_else(|| match v.as_i64() {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    });
    if actual != Some(expected) {
        return Err(format!("CreepTile {field}: {expected} required"));
    }
    Ok(())
}

fn fp(value: f64, field: &str) -> Result<Fp, String> {
    let single = value as f32;
    // Reject unrepresentable input before Fp::from_f32's saturating cast.
    let scaled = f64::from(single) * 4_294_967_296.0;
    if !value.is_finite()
        || !single.is_finite()
        || scaled < -9_223_372_036_854_775_808.0
        || scaled >= 9_223_372_036_854_775_808.0
    {
        return Err(format!(
            "CreepTile {field}: representable finite FP required"
        ));
    }
    Ok(Fp::from_f32(single))
}

pub fn compile(tile: &Tile, a: &TileAsset) -> Result<TilePlan, String> {
    if a.class != "CreepTile"
        || a.classes.len() != 2
        || ["ConstBoxRange", "CreepTile"]
            .iter()
            .any(|name| a.classes.iter().filter(|c| c.as_str() == *name).count() != 1)
    {
        return Err("CreepTile requires exactly ConstBoxRange/CreepTile components".into());
    }
    if !a.enabled || a.map_layer != 0 {
        return Err("CreepTile requires enabled=true and map_layer=0".into());
    }
    let c = &a.creep;
    if !c.is_object() || !c["_stopCreepCharacterOption"].is_object() {
        return Err("CreepTile creep/_stopCreepCharacterOption: objects required".into());
    }
    let default_mode = integer(number(&c["_defaultMode"], "_defaultMode")?, "_defaultMode")?;
    let creep_mode = integer(number(&c["_creepMode"], "_creepMode")?, "_creepMode")?;
    if default_mode == creep_mode {
        return Err("CreepTile _defaultMode/_creepMode must be distinct".into());
    }
    let default_protect = fp(
        number(&c["_creepProtectTime"], "_creepProtectTime")?,
        "_creepProtectTime",
    )?;
    let range = &c["range"];
    if range["class"].as_str() != Some("ConstBoxRange") || !range["fields"].is_object() {
        return Err("CreepTile requires ConstBoxRange with original fields".into());
    }
    let fields = &range["fields"];
    flag(&fields["m_Enabled"], "range.m_Enabled", true)?;
    flag(&fields["_extendable"], "range._extendable", false)?;
    flag(
        &fields["_useBlackboardRangeId"],
        "range._useBlackboardRangeId",
        false,
    )?;
    let range_id = fields["_rangeId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "CreepTile range._rangeId: nonempty string required".to_string())?
        .to_owned();

    let entry = |key: &str| {
        tile.blackboard
            .iter()
            .find(|e| e.0.eq_ignore_ascii_case(key))
    };
    let numeric_bb = |key: &str| -> Result<Option<f64>, String> {
        match entry(key) {
            None => Ok(None),
            Some((_, value, None)) if value.is_finite() => Ok(Some(*value)),
            Some(_) => Err(format!(
                "CreepTile blackboard {key}: finite numeric value required"
            )),
        }
    };
    let origin_mode = match numeric_bb("mode")? {
        Some(v) => integer(v, "blackboard mode")?,
        None => default_mode,
    };
    let protect = match numeric_bb("cooldown")? {
        Some(v) => fp(v, "blackboard cooldown")?,
        None => default_protect,
    };
    let block = match numeric_bb("block_volume")? {
        Some(v) => integer(v, "blackboard block_volume")?,
        None => 0,
    };

    // DynamicBuffTile.Init runs first, with its own BB dynamic and original
    // buffs/modes/target. Keep initial_mode as evidence of that first stage.
    let mut dynamic_asset = a.clone();
    dynamic_asset.class = "DynamicBuffTile".into();
    dynamic_asset.classes = vec!["DynamicBuffTile".into()];
    let mut d = crate::tiles_dynamic::compile(tile, &dynamic_asset)?;
    for (field, mode) in [
        ("_defaultMode", default_mode),
        ("_creepMode", creep_mode),
        ("origin mode", origin_mode),
    ] {
        if usize::try_from(mode)
            .ok()
            .filter(|&i| i < d.modes.len())
            .is_none()
        {
            return Err(format!(
                "CreepTile {field}: mode {mode} outside {} modes",
                d.modes.len()
            ));
        }
    }
    if d.initial_mode == origin_mode && origin_mode == creep_mode {
        return Err(
            "CreepTile initial dynamic == origin == creep: native FP sentinel identity unresolved"
                .into(),
        );
    }
    d.set_mode(origin_mode)?;

    let mut stop_asset = a.clone();
    stop_asset.target_options = c["_stopCreepCharacterOption"].clone();
    stop_asset.buffs.clear();
    let stop = crate::tiles::bind(tile, &stop_asset)?;
    let mut p = crate::tiles::bind(tile, a)?;
    p.dynamic = Some(d);
    p.creep = Some(Box::new(CreepPlan {
        default_mode,
        creep_mode,
        origin_mode,
        protect,
        started: Fp::ZERO,
        range_id,
        stop,
        rune_min_block: (block > 0).then_some(block),
    }));
    Ok(p)
}
