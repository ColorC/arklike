//! Colliders owned by AuraAbility objects without a Range component.
//! Asset geometry is extracted from the same prefabs as unit_prefabs
//! (`scripts/m1_extract_aura_colliders.py`, one row per aura object).
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Radius {
    radius: f64,
}
#[derive(Deserialize)]
struct BoxRow {
    half_w: f64,
    half_h: f64,
}
#[derive(Deserialize)]
struct Data {
    ranges: BTreeMap<String, Radius>,
    #[serde(default)]
    boxes: BTreeMap<String, BoxRow>,
    refused: BTreeMap<String, String>,
}

/// The supported same-object contact shape of an AuraAbility.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shape {
    Circle(crate::fp::Fp),
    /// Axis-aligned box around the owner (offset 0, unit static scale).
    Box { half_w: crate::fp::Fp, half_h: crate::fp::Fp },
}

/// The directed 2026-10-26 inventory the host was written against.
/// refusal for every other path, so the class-wide sweep stays revertible.
const LEGACY_RANGES: &[(&str, f64)] = &[
    ("enemy_10048_prtsld/Talents/SingleShieldEnemy", 1.5),
    ("enemy_10048_prtsld/Talents/SingleShieldTrap", 1.5),
    ("enemy_10048_prtsld_2/Talents/SingleShieldEnemy", 1.5),
    ("enemy_10048_prtsld_2/Talents/SingleShieldTrap", 1.5),
    ("enemy_10067_ftsjc_2/CommonAbilities/Ability0", 0.5),
    ("enemy_1330_cbrush/Talents/Rush", 0.30000001192092896),
    ("enemy_1330_cbrush_2/Talents/Rush", 0.30000001192092896),
    ("enemy_1355_mrfly_2/Talents/magdef_add", 2.5),
    ("enemy_1363_spnshd_2/Talents/BmbcarBuff", 1.0),
];
const LEGACY_REFUSED: &[(&str, &str)] = &[
    ("enemy_1429_lrwzrd/Talent/CaptureSoul", "raw m_IsTrigger must be true"),
    ("enemy_1429_lrwzrd_2/Talent/CaptureSoul", "raw m_IsTrigger must be true"),
    ("enemy_1431_lrmzrd/Talents/CaptureSoul", "raw m_IsTrigger must be true; transform[2].local_position must be exactly {'x': 0, 'y': 0, 'z': 0}"),
    ("enemy_1431_lrmzrd_2/Talents/CaptureSoul", "raw m_IsTrigger must be true; transform[2].local_position must be exactly {'x': 0, 'y': 0, 'z': 0}"),
    ("enemy_2108_dypryg/Modes/Fly/Body/Talents/MeetDyspl", "transform[1].local_rotation must be exactly {'x': 0, 'y': 0, 'z': 0, 'w': 1}; transform[3].local_rotation must be exactly {'x': 0, 'y': 0, 'z': 0, 'w': 1}; transform[5].local_position must be exactly {'x': 0, 'y': 0, 'z': 0}"),
];

pub(crate) fn shape(path: &str) -> Result<Shape, String> {
    static DATA: OnceLock<Data> = OnceLock::new();
    let data = DATA.get_or_init(|| serde_json::from_str(crate::rule_data_str!("aura_colliders.json")).expect("aura collider source data"));
    {}
    if let Some(reason) = data.refused.get(path) {
        return Err(format!("AuraAbility collider: {reason}"));
    }
    if let Some(r) = data.ranges.get(path) {
        if !r.radius.is_finite() || r.radius < 0.0 {
            return Err("AuraAbility collider radius is invalid".into());
        }
        return Ok(Shape::Circle(crate::fp::Fp::from_data(r.radius)));
    }
    if let Some(b) = data.boxes.get(path) {
        if !b.half_w.is_finite() || !b.half_h.is_finite() || b.half_w < 0.0 || b.half_h < 0.0 {
            return Err("AuraAbility box is invalid".into());
        }
        return Ok(Shape::Box { half_w: crate::fp::Fp::from_data(b.half_w), half_h: crate::fp::Fp::from_data(b.half_h) });
    }
    Err("AuraAbility without range or supported collider data".into())
}
