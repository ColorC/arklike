//! PhysicsRange area from *every* Collider2D the range object owns.
//!
//! rule-spec `PhysicsRange.FetchColliders` is `GetComponents<Collider2D>`
//! on the range object; `PhysicsRange.CheckTargetIn` L60-... walks
//! that list and, per collider:
//!
//! * `BoxCollider2D` (`_DAT_0cb80048`): reads the target's world position
//!   (`VisualObject.get_worldPosition`) and calls `MapUtil.InBounds`
//!    with the collider's world bounds -- i.e. the target's centre
//!   must be inside the *world AABB* of the rotated box (`Collider2D.bounds`,
//!   which encloses the rotated box rather than the box itself).
//! * `CircleCollider2D` (`_DAT_0cb82948`): `MathUtil.CheckDistance` with the
//!   collider's `GetWorldRadius` -- handled by the older circle
//!   path, not here.
//!
//! The box's world bounds are the local `m_Size` / `m_Offset` mapped through
//! the object's transform chain. The chain hangs under the unit's
//! `UnitMode._bodyTransform` (+0x18, `Unit.get_bodyTransform`
//! returns `*(mode + 0x18)`), and `Entity.SetBodyDirection`
//! rotates that body transform through `MapUtil.FaceTo2d`:
//! `localRotation = Quaternion.Euler(0, 0, atan2(y, x) * rad2deg - 90)`. So
//! the body rotation is per facing and is applied here, not baked into the
//! asset table.
//!
//! The table is `data/prefab_range_colliders.json`
//! (`scripts/m1_extract_prefab_range_colliders.py`): per range object, every
//! collider with its shape and the static affine from the collider's local
//! frame into the body frame (or the prefab root frame when the object does
//! not hang under `_bodyTransform`; then `under_body` is false and no facing
//! rotation applies). Objects whose geometry cannot be trusted (disabled
//! collider, non-unit scale, skew, 3D rotation, a circle mixed with boxes)
//! refuse here -- no default body, no other prefab's geometry.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

const SCHEMA: &str = "ak_game.prefab-range-colliders.v1";

#[derive(Clone, Debug, Deserialize)]
struct RawCollider {
    class: String,
    enabled: bool,
    offset: [f64; 2],
    #[serde(default)]
    size: Option<[f64; 2]>,
    #[serde(default)]
    radius: Option<f64>,
    under_body: bool,
    body_affine: [f64; 6],
    body_rotation_deg: Option<f64>,
    uniform_scale: f64,
    skew: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct RawEntity {
    #[serde(default)]
    body_transform: Option<String>,
    colliders: BTreeMap<String, Vec<RawCollider>>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawTable {
    schema: String,
    #[serde(default)]
    version: String,
    entities: BTreeMap<String, RawEntity>,
}

/// One box collider in the collision frame (body frame when `under_body`,
/// else the prefab root frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxShape {
    /// `m_Size` / 2.
    pub half: [f64; 2],
    /// `m_Offset`, still in the collider's own local frame.
    pub offset: [f64; 2],
    /// Collider local -> collision frame: x' = a x + b y + tx, y' = c x + d y + ty.
    pub affine: [f64; 6],
}

/// A range object's exact area: every collider, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub path: String,
    /// The colliders hang under the rotating `UnitMode._bodyTransform`.
    pub under_body: bool,
    pub boxes: Vec<BoxShape>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AreaError {
    InvalidTable(String),
    Missing(String),
    Unsupported { path: String, reason: String },
    NonFinite { path: String },
}

impl fmt::Display for AreaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTable(reason) => write!(f, "invalid range collider table: {reason}"),
            Self::Missing(path) => write!(f, "range collider missing: {path}"),
            Self::Unsupported { path, reason } => write!(f, "range collider unsupported: {path}: {reason}"),
            Self::NonFinite { path } => write!(f, "range collider non-finite: {path}"),
        }
    }
}

impl std::error::Error for AreaError {}

impl Area {
    /// The body rotation `MapUtil.FaceTo2d` writes for a direction:
    /// `atan2(y, x) * rad2deg - 90`, the four-way values being
    /// up 0 / right -90 / down 180 / left 90 degrees.
    pub fn body_rotation_deg(dir: crate::facing::Direction) -> f64 {
        match dir {
            crate::facing::Direction::Up => 0.0,
            crate::facing::Direction::Right => -90.0,
            crate::facing::Direction::Down => 180.0,
            crate::facing::Direction::Left => 90.0,
        }
    }

    /// `PhysicsRange.CheckTargetIn` for a box collider:
    /// `MapUtil.InBounds(target.worldPosition, collider.bounds)`. `origin` is
    /// the unit's world position (the body frame's origin), `body_rot_deg`
    /// its body rotation, `point` the target's world position.
    pub fn contains(&self, origin: (f64, f64), body_rot_deg: f64, point: (f64, f64)) -> Result<bool, AreaError> {
        if !origin.0.is_finite() || !origin.1.is_finite() || !point.0.is_finite() || !point.1.is_finite() || !body_rot_deg.is_finite() {
            return Err(AreaError::NonFinite { path: self.path.clone() });
        }
        let (sin, cos) = body_rot_deg.to_radians().sin_cos();
        for b in &self.boxes {
            let (mut min, mut max) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
            for (sx, sy) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                let local = (b.offset[0] + sx * b.half[0], b.offset[1] + sy * b.half[1]);
                let frame = apply(b.affine, local);
                let rotated = if self.under_body {
                    (frame.0 * cos - frame.1 * sin, frame.0 * sin + frame.1 * cos)
                } else {
                    frame
                };
                let world = (origin.0 + rotated.0, origin.1 + rotated.1);
                min = (min.0.min(world.0), min.1.min(world.1));
                max = (max.0.max(world.0), max.1.max(world.1));
            }
            if point.0 >= min.0 && point.0 <= max.0 && point.1 >= min.1 && point.1 <= max.1 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn apply(affine: [f64; 6], p: (f64, f64)) -> (f64, f64) {
    (affine[0] * p.0 + affine[1] * p.1 + affine[4], affine[2] * p.0 + affine[3] * p.1 + affine[5])
}

/// The per-object area table. A path either resolves to a usable all-box
/// area or refuses with the reason; nothing falls back to another shape.
pub struct Areas {
    by_path: BTreeMap<String, Result<Area, String>>,
}

impl Areas {
    pub fn from_json(text: &str) -> Result<Self, AreaError> {
        let table: RawTable = serde_json::from_str(text).map_err(|e| AreaError::InvalidTable(e.to_string()))?;
        if table.schema != SCHEMA {
            return Err(AreaError::InvalidTable(format!("schema {}", table.schema)));
        }
        let mut by_path = BTreeMap::new();
        for (entity, ent) in &table.entities {
            for (path, colliders) in &ent.colliders {
                by_path.insert(path.clone(), convert(entity, &ent.body_transform, path, colliders));
            }
        }
        Ok(Self { by_path })
    }

    /// The object's area, or the reason it cannot be used.
    pub fn get(&self, path: &str) -> Result<&Area, AreaError> {
        match self.by_path.get(path) {
            None => Err(AreaError::Missing(path.into())),
            Some(Ok(area)) => Ok(area),
            Some(Err(reason)) => Err(AreaError::Unsupported { path: path.into(), reason: reason.clone() }),
        }
    }

    /// Whether the table carries the object at all.
    pub fn has(&self, path: &str) -> bool {
        self.by_path.contains_key(path)
    }
}

fn convert(entity: &str, body: &Option<String>, path: &str, colliders: &[RawCollider]) -> Result<Area, String> {
    if colliders.is_empty() {
        return Err("no collider on the range object".into());
    }
    let mut boxes = Vec::with_capacity(colliders.len());
    let mut under_body = None;
    for c in colliders {
        if c.class != "BoxCollider2D" {
            return Err(format!("{} collider {:?} has no CheckTargetIn rule here", c.class, path));
        }
        if !c.enabled {
            return Err("disabled collider".into());
        }
        let Some(size) = c.size else { return Err("box collider without m_Size".into()) };
        if !size.iter().chain(c.offset.iter()).chain(c.body_affine.iter()).all(|v| v.is_finite()) {
            return Err("non-finite collider geometry".into());
        }
        if size[0] <= 0.0 || size[1] <= 0.0 {
            return Err(format!("non-positive box size {size:?}"));
        }
        if !c.uniform_scale.is_finite() || (c.uniform_scale - 1.0).abs() > 1e-6 {
            return Err(format!("non-unit collider scale {}", c.uniform_scale));
        }
        if !c.skew.is_finite() || c.skew.abs() > 1e-6 {
            return Err(format!("skewed collider frame {}", c.skew));
        }
        let Some(_) = c.body_rotation_deg else { return Err("non-uniform collider frame rotation".into()) };
        match under_body {
            None => under_body = Some(c.under_body),
            Some(v) if v != c.under_body => return Err("colliders disagree on the body frame".into()),
            _ => {}
        }
        if c.under_body && body.is_none() {
            return Err(format!("{entity} has no UnitMode._bodyTransform"));
        }
        boxes.push(BoxShape { half: [size[0] / 2.0, size[1] / 2.0], offset: c.offset, affine: c.body_affine });
    }
    Ok(Area { path: path.to_string(), under_body: under_body.unwrap_or(false), boxes })
}

/// The shipped table (OnceLock: the assets are immutable at run time).
pub fn table() -> Result<&'static Areas, AreaError> {
    static TABLE: OnceLock<Result<Areas, AreaError>> = OnceLock::new();
    match TABLE.get_or_init(|| Areas::from_json(crate::rule_data_str!("prefab_range_colliders.json"))) {
        Ok(t) => Ok(t),
        Err(e) => Err(e.clone()),
    }
}

/// A usable all-box area for the range object, if the table carries one.
pub fn box_area(path: &str) -> Option<&'static Area> {
    table().ok().and_then(|t| t.get(path).ok())
}
