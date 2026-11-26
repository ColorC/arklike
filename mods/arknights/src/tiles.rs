//! tile prefab dispatch and per-cell buff binding.
//! 假设： Tile facts are now current81; original template bodies
//! and Token flags still carry their explicitly recorded rule-spec provenance.
//! Unknown classes, missing assets and bind errors remain explicit refusals.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use serde::Deserialize;
use serde_json::Value;
use crate::backend::Mech;
use crate::buff::SpecId;
use crate::component::{CBuff, TargetFilter};
use crate::data::{Level, Tile, TileKind};
use crate::prefab::TemplateInfo;

#[derive(Clone, Debug, Deserialize)]
pub struct TileAsset {
    pub class: String,
    pub classes: Vec<String>,
    pub enabled: bool,
    pub target_options: Value,
    pub source_side: i64,
    pub buffs: Vec<Value>,
    pub clear_on_leave: bool,
    pub default_blackboard: Vec<Value>,
    pub inject_env_flag: bool,
    pub map_layer: i64,
    #[serde(default)] pub cast: Value,
    #[serde(default)] pub creep: Value,
    #[serde(default)] pub extra_options: Value,
    #[serde(default)] pub root_behaviours: Vec<Value>,
    #[serde(default)] pub dynamic_buffs: Vec<Value>,
    #[serde(default)] pub default_mode: i64,
    #[serde(default)] pub apply_enemy_on_switch: bool,
}

#[derive(Deserialize)]
struct Catalog {
    schema: String,
    assets: BTreeMap<String, TileAsset>,
    templates: BTreeMap<String, TemplateInfo>,
    #[serde(default)] token_flags: BTreeMap<String,bool>,
    #[serde(default)] build_masks: BTreeMap<String,i64>,
}

fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| {
        let d: Catalog = serde_json::from_str(crate::rule_data_str!("tile_prefabs.json")).expect("tile_prefabs.json");
        assert_eq!(d.schema, "arknights.m1.tile-prefabs.v1");
        d
    })
}

pub fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    catalog().templates.get(key)
}

pub fn token_tile_flag(key:&str)->Option<bool> {catalog().token_flags.get(key).copied()}
pub(crate) fn build_mask(key:&str)->Option<i64> {catalog().build_masks.get(key).copied()}

pub fn asset(key: &str) -> Option<&'static TileAsset> {
    catalog().assets.get(key)
}

#[derive(Clone, Debug, Default)]
pub struct TilePlan {
    pub ally_buffs: Vec<CBuff>,
    pub enemy_buffs: Vec<CBuff>,
    pub ally_specs: Vec<SpecId>,
    pub enemy_specs: Vec<SpecId>,
    pub(crate) character_bind_error: Option<String>,
    pub(crate) enemy_bind_error: Option<String>,
    /// Absolute SideType mask: 1 Ally, 2 Enemy, 4 Neutral.
    pub target_side: i64,
    /// Source side used by TargetOptions' advanced free checks.
    pub source_side: i64,
    pub target_motion: i64,
    pub target_category: i64,
    pub profession_mask: i64,
    pub clear_on_leave: bool,
    pub tf: bool,
    pub atf: bool,
    pub dynamic: Option<crate::tiles_dynamic::DynamicPlan>,
    pub(crate) cast: Option<crate::tiles_cast::CastPlan>,
    pub(crate) creep: Option<Box<crate::tiles_creep::CreepPlan>>,
    pub(crate) reset: Option<crate::tiles_extra::ResetPlan>,
}

fn n(v: &Value, key: &str) -> i64 {
    v[key].as_i64().unwrap_or_else(|| i64::from(v[key] == true))
}

pub(crate) fn bind(tile: &Tile, a: &TileAsset) -> Result<TilePlan, String> {
    if !a.enabled { return Err("disabled BuffTile component lifecycle not installed".into()); }
    let o = &a.target_options;
    let advanced = n(o, "enableAdvancedOptions") != 0;
    if advanced {
        for k in ["excludeSomeAbnormalFlags", "containSomeAbnormalFlags", "excludeAbnormalFlag", "containAbnormalFlag", "purposeMask", "checkUnitType", "unitTypeMask", "abnormalFlag", "abnormalCombo"] {
            if n(o, k) != 0 { return Err(format!("TargetOptions {k}")); }
        }
    }
    let raw_side = n(o, "targetSide");
    let native = true;
    let side = {
        if advanced && n(o,"ignoreTargetSide") != 0 { 7 }
        else { crate::event::Side::convert_target_mask(a.source_side,raw_side) }
    };
    let motion = if advanced && n(o, "ignoreMotionMode") != 0 { 3 } else { n(o, "targetMotion") };
    let category = n(o, "targetCategory");
    if motion & !3 != 0 {
        return Err(format!("TargetOptions motion {motion} category {category}"));
    }
    let (tf, atf) = TargetFilter::target_free_checks(&|k| n(o, k))?;
    let bb = |k: &str| tile.blackboard.iter().find(|e| e.0.eq_ignore_ascii_case(k)).map(|e| e.1);
    let _strings = crate::component::AbilityBbStr::set(tile.blackboard.iter().filter_map(|e| e.2.as_ref().map(|s| (e.0.to_ascii_lowercase(), s.clone()))).collect());
    let mut p = TilePlan { target_side: side, source_side: a.source_side, target_motion: motion, target_category: category, profession_mask: if advanced {n(o,"professionMask")} else {0}, clear_on_leave: a.clear_on_leave, tf, atf, ..Default::default() };
    // Tile.Init replaces _data with the level TileData; it does
    // not merge the prefab's default blackboard. Each owner's side gets
    // its own graph context, including the binder's unsupported guards.
    for raw in &a.buffs {
        let b = crate::prefab::buff_of(raw);
        if (side != 0) || side & 1 != 0 {
            match crate::component::bind_buff(&b, &bb, false, true) {
                Ok(Some(cb)) => p.ally_buffs.push(cb), Ok(None) => {},
                Err(reason) if native => p.character_bind_error=Some(reason),
                Err(reason) => return Err(reason),
            }
        }
        if (side != 0) || side & 2 != 0 {
            match crate::component::bind_buff(&b, &bb, true, true) {
                Ok(Some(cb)) => p.enemy_buffs.push(cb), Ok(None) => {},
                Err(reason) if native => p.enemy_bind_error=Some(reason),
                Err(reason) => return Err(reason),
            }
        }
    }
    // A failure in both possible binding contexts cannot be deferred to
    // an owner that will never admit it. Preserve the map compiler's

    if let (Some(character),Some(_))=(&p.character_bind_error,&p.enemy_bind_error) {
        return Err(character.clone());
    }
    Ok(p)
}

/// Bind every *used cell*, preserving per-level blackboards. Only a
/// successfully supported class/configuration loses its SpecialTiles
/// refusal; when another cell of that key fails, the failure remains.
pub fn prepare(level: &mut Level) -> Vec<Option<TilePlan>> {
    let mut plans = vec![None; level.tiles.len()];
    let mut seen = BTreeSet::new();
    let mut failed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (i, t) in level.tiles.iter_mut().enumerate() {
        if t.kind != TileKind::Unsupported || matches!(t.key.as_str(), "tile_telin" | "tile_telout") { continue; }
        let Some(a) = asset(&t.key) else { continue };
        // Another managed component may own actions even when the root is
        // Tile. It is never dropped as presentation or inferred from key.
        let single = a.classes.len() == 1 && a.classes[0] == a.class;
        if a.map_layer != 0 || (!single && !matches!(a.class.as_str(),"ReedTile"|"CastTile"|"CreepTile"|"DynamicBuffTileWithExtraOptions"|"DynamicBuffTileFixedWithExtraOptions")) { continue; }
        if a.inject_env_flag {
            match t.blackboard.iter_mut().find(|e|e.0.eq_ignore_ascii_case("environment_dmage_flag")) {
                Some(e)=> {e.1=1.0;e.2=None;},
                None=>t.blackboard.push(("environment_dmage_flag".into(),1.0,None)),
            }
        }
        let result = match a.class.as_str() {
            "Tile" | "DirectionTile" => Ok(None),
            "DynamicBuffQuickSandTile" => crate::enemy_casting_bridge::compile_quicksand(t,a).map(Some),
            "BuffTile" => bind(t, a).map(Some),
            "DynamicBuffTile" | "DynamicBuffTileFixed" | "ReedTile" => {
                crate::tiles_dynamic::compile(t,a).and_then(|d| {
                    let mut p=bind(t,a)?;
                    p.dynamic=Some(d);Ok(Some(p))
                })
            }
            "DynamicBuffTileWithExtraOptions" | "DynamicBuffTileFixedWithExtraOptions" => {
                crate::tiles_extra::compile(t,a).map(|(p,mask)|{t.advanced_buildable_mask=mask;Some(p)})
            }
            "CreepTile" => crate::tiles_creep::compile(t,a).map(Some),
            "CastTile" => {
                crate::tiles_cast::compile(t,a).and_then(|c| {
                    if c.pre_delay>=0.0 {return Err("CastTile nonnegative pre-delay coroutine branch not installed".into());}
                    let mut p=bind(t,a)?;p.cast=Some(c);Ok(Some(p))
                })
            }
            _ => continue,
        };
        seen.insert(t.key.clone());
        match result {
            Ok(p) => { t.kind = TileKind::Plain; plans[i] = p; }
            Err(e) => { failed.entry(t.key.clone()).or_default().insert(e); }
        }
    }
    level.load_refusals.retain(|(m,k)| !(*m == Mech::SpecialTiles && seen.contains(k)));
    for (key, reasons) in failed {
        level.load_refusals.push((Mech::SpecialTiles, format!("{key}: {}", reasons.into_iter().collect::<Vec<_>>().join("; "))));
    }
    plans
}
