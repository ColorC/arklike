//! Shape candidates for PhysicsRange/CircleRange. This is separate from the
//! point primitive PhysicsRange.CheckTargetIn.
//!
//! Current81 Box2dPhysicsUtil._OverlapCollider /0292dd6c calls Unity
//! OverlapCircleNonAlloc, using GetWorldRadius /0292d398. Character
//! OnAwake /029c38c0 obtains its main CircleCollider2D radius. The
//! supported assets below must independently establish one enabled root
//! circle, zero offset and unit scale. No missing asset gets a default body.
//!
//! 假设： Circle-only Host intersection uses binary32 coordinates,
//! radii and squared-distance arithmetic. Unity native broadphase/contact
//! epsilon is not reproduced; no observed battle distance supplies a radius.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
pub struct CharacterCollisionAsset {
    pub status: String,
    pub class: Option<String>,
    pub radius: Option<f64>,
    pub offset: Option<[f64; 2]>,
    pub scale: Option<[f64; 3]>,
    pub enabled: Option<bool>,
    pub is_trigger: Option<bool>,
    pub active: Option<bool>,
    pub parentless: Option<bool>,
    pub layer: Option<u8>,
    pub collider_count: Option<usize>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CharacterCollisions {
    pub schema: String,
    #[serde(default)]
    pub version: String,
    pub character_denominator: usize,
    pub entities: BTreeMap<String, CharacterCollisionAsset>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CollisionError {
    InvalidTable(String),
    MissingAsset(String),
    UnsupportedAsset { key: String, reason: String },
    NonCircle { key: String, class: Option<String> },
    MissingField { key: String, field: &'static str },
    Offset { key: String, offset: [f64; 2] },
    Scale { key: String, scale: [f64; 3] },
    InvalidRadius { subject: String, radius: f64 },
    InvalidPosition { subject: &'static str, position: (f64, f64) },
}

impl fmt::Display for CollisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTable(reason) => write!(f, "invalid Character collision table: {reason}"),
            Self::MissingAsset(key) => write!(f, "Character root collider missing: {key}"),
            Self::UnsupportedAsset { key, reason } => write!(f, "Character root collider unsupported: {key}: {reason}"),
            Self::NonCircle { key, class } => write!(f, "Character root collider is not one CircleCollider2D: {key}: {class:?}"),
            Self::MissingField { key, field } => write!(f, "Character root collider field missing: {key}.{field}"),
            Self::Offset { key, offset } => write!(f, "Character root collider offset unsupported: {key}: {offset:?}"),
            Self::Scale { key, scale } => write!(f, "Character root collider scale unsupported: {key}: {scale:?}"),
            Self::InvalidRadius { subject, radius } => write!(f, "invalid circle radius: {subject}: {radius}"),
            Self::InvalidPosition { subject, position } => write!(f, "invalid circle position: {subject}: {position:?}"),
        }
    }
}

impl std::error::Error for CollisionError {}

impl CharacterCollisions {
    /// Parse an explicit asset table. A partial table is useful for a bounded
    /// bridge test; absent identities still return MissingAsset.
    pub fn from_json(text: &str) -> Result<Self, CollisionError> {
        let table: Self = serde_json::from_str(text).map_err(|e| CollisionError::InvalidTable(e.to_string()))?;
        if table.schema != "arknights.character-root-collision.v1" {
            return Err(CollisionError::InvalidTable(format!("schema {}", table.schema)));
        }
        if table.entities.len() > table.character_denominator || table.character_denominator == 0 {
            return Err(CollisionError::InvalidTable("entity count exceeds denominator or denominator is zero".into()));
        }
        Ok(table)
    }

    /// Resolve and validate the actual prefab body. This intentionally does
    /// not use a unit's block radius, halfBodyWidth, skin outline or another ID.
    pub fn circle_radius(&self, key: &str) -> Result<f64, CollisionError> {
        let asset = self.entities.get(key).ok_or_else(|| CollisionError::MissingAsset(key.into()))?;
        if asset.status == "missing" {
            return Err(CollisionError::MissingAsset(key.into()));
        }
        if asset.class.as_deref() != Some("CircleCollider2D") {
            return Err(CollisionError::NonCircle { key: key.into(), class: asset.class.clone() });
        }
        if asset.status != "ok" {
            return Err(CollisionError::UnsupportedAsset { key: key.into(), reason: asset.reason.clone().unwrap_or_else(|| format!("status {}", asset.status)) });
        }
        let missing = |field| CollisionError::MissingField { key: key.into(), field };
        let offset = asset.offset.ok_or_else(|| missing("offset"))?;
        if offset != [0.0, 0.0] {
            return Err(CollisionError::Offset { key: key.into(), offset });
        }
        let scale = asset.scale.ok_or_else(|| missing("scale"))?;
        if scale != [1.0, 1.0, 1.0] {
            return Err(CollisionError::Scale { key: key.into(), scale });
        }
        for (field, value) in [("enabled", asset.enabled), ("is_trigger", asset.is_trigger), ("active", asset.active), ("parentless", asset.parentless)] {
            match value {
                None => return Err(missing(field)),
                Some(false) => return Err(CollisionError::UnsupportedAsset { key: key.into(), reason: format!("{field}=false") }),
                Some(true) => {}
            }
        }
        let layer = asset.layer.ok_or_else(|| missing("layer"))?;
        let count = asset.collider_count.ok_or_else(|| missing("collider_count"))?;
        if layer != 10 || count != 1 {
            return Err(CollisionError::UnsupportedAsset { key: key.into(), reason: format!("layer={layer}, collider_count={count}") });
        }
        let radius = asset.radius.ok_or_else(|| missing("radius"))?;
        radius32(radius, key, false)?;
        Ok(radius)
    }

    /// Candidate intersection only; the caller retains side/options, alive,
    /// validator, deduplication and selector order. Use the target's current
    /// World.pos, not the centre of its deployment tile.
    pub fn overlaps_character(&self, key: &str, query_center: (f64, f64), query_radius: f64, character_world_pos: (f64, f64)) -> Result<bool, CollisionError> {
        let target_radius = self.circle_radius(key)?;
        circles_overlap(query_center, query_radius, character_world_pos, target_radius)
    }
}

/// The complete per-prefab table. Initialization errors remain explicit;
/// missing keys and unsupported assets are still rejected at lookup.
pub fn builtin() -> Result<&'static CharacterCollisions, CollisionError> {
    static TABLE: OnceLock<Result<CharacterCollisions, CollisionError>> = OnceLock::new();
    match TABLE.get_or_init(|| {
        let table = CharacterCollisions::from_json(crate::rule_data_str!("character_collision.json"))?;
        if table.entities.len() != table.character_denominator {
            return Err(CollisionError::InvalidTable("builtin collision table is incomplete".into()));
        }
        Ok(table)
    }) {
        Ok(table) => Ok(table),
        Err(error) => Err(error.clone()),
    }
}

/// Production convenience entry point for a CircleRange candidate query.
pub fn overlaps_character(key: &str, query_center: (f64, f64), query_radius: f64, character_world_pos: (f64, f64)) -> Result<bool, CollisionError> {
    character_table(key, false)?.overlaps_character(key, query_center, query_radius, character_world_pos)
}

/// Tokens inherit Character and expose their own root body, independently of
/// whether a level happens to list them as predefined units.
fn token_builtin() -> Result<&'static CharacterCollisions, CollisionError> {
    static TABLE: OnceLock<Result<CharacterCollisions, CollisionError>> = OnceLock::new();
    match TABLE.get_or_init(|| {
        let table = CharacterCollisions::from_json(crate::rule_data_str!("token_collision.json"))?;
        if table.entities.len() != table.character_denominator {
            return Err(CollisionError::InvalidTable("Token collision table is incomplete".into()));
        }
        Ok(table)
    }) {
        Ok(table) => Ok(table),
        Err(error) => Err(error.clone()),
    }
}

fn character_table(key: &str, allow_predefined: bool) -> Result<&'static CharacterCollisions, CollisionError> {
    let operators = builtin()?;
    if operators.entities.contains_key(key) { return Ok(operators); }
    let tokens = token_builtin()?;
    if tokens.entities.contains_key(key) { return Ok(tokens); }
    if allow_predefined { predefined_builtin() } else { Ok(operators) }
}

pub(crate) fn character_circle_radius(key: &str) -> Result<f64, CollisionError> {
    character_table(key, false)?.circle_radius(key)
}

/// Separate original-prefab inventory for predefined Trap/Token Characters.
/// Unsupported original layers/states remain errors; no runtime layer rewrite
/// or body from another prefab is inferred from this asset table.
fn predefined_builtin() -> Result<&'static CharacterCollisions, CollisionError> {
    static TABLE: OnceLock<Result<CharacterCollisions, CollisionError>> = OnceLock::new();
    match TABLE.get_or_init(|| {
        let table=CharacterCollisions::from_json(crate::rule_data_str!("predefined_collision.json"))?;
        if table.entities.len()!=table.character_denominator {
            return Err(CollisionError::InvalidTable("predefined collision table is incomplete".into()));
        }
        Ok(table)
    }) {
        Ok(table)=>Ok(table),
        Err(error)=>Err(error.clone()),
    }
}

pub(crate) fn overlaps_character_with_predefined(key: &str, query_center: (f64,f64), query_radius:f64, character_world_pos:(f64,f64), allow_predefined:bool) -> Result<bool,CollisionError> {
    character_table(key, allow_predefined)?.overlaps_character(key,query_center,query_radius,character_world_pos)
}

fn radius32(radius: f64, subject: &str, zero_allowed: bool) -> Result<f32, CollisionError> {
    let value = radius as f32;
    if !radius.is_finite() || !value.is_finite() || radius < 0.0 || (!zero_allowed && value == 0.0) {
        return Err(CollisionError::InvalidRadius { subject: subject.into(), radius });
    }
    Ok(value)
}

fn position32(position: (f64, f64), subject: &'static str) -> Result<(f32, f32), CollisionError> {
    let value = (position.0 as f32, position.1 as f32);
    if !position.0.is_finite() || !position.1.is_finite() || !value.0.is_finite() || !value.1.is_finite() {
        return Err(CollisionError::InvalidPosition { subject, position });
    }
    Ok(value)
}

pub(crate) fn plain_box_overlaps_character(
    key: &str, center_gap: (f32, f32), half: [f32; 2],
) -> Result<bool, CollisionError> {
    let radius = character_table(key, true)?.circle_radius(key)? as f32;
    Ok(crate::enemy_root_geometry::plain_box_overlaps_circle(center_gap, half, radius))
}

/// Binary32 circle-circle shape intersection, never a modified point check.
/// Zero query radius is a point-shaped query against the target circle.
pub fn circles_overlap(query_center: (f64, f64), query_radius: f64, target_center: (f64, f64), target_radius: f64) -> Result<bool, CollisionError> {
    let query = position32(query_center, "query")?;
    let target = position32(target_center, "target")?;
    let radius = radius32(query_radius, "query", true)? + radius32(target_radius, "target", false)?;
    let dx = query.0 - target.0;
    let dy = query.1 - target.1;
    let distance_squared = dx * dx + dy * dy;
    let radius_squared = radius * radius;
    if !distance_squared.is_finite() || !radius_squared.is_finite() {
        return Err(CollisionError::InvalidTable("circle intersection overflows binary32".into()));
    }
    Ok(distance_squared <= radius_squared)
}
