//! Keyframe attribute table interpolation and deterministic field writeback.
//!
//! Interpolates numeric stat keyframes in single-precision float, applies delta
//! tables, and stores integer-typed attributes with round-half-to-even semantics.

use crate::attributes::Attr;
use crate::fp::Fp;
use serde_json::Value;
use std::collections::BTreeMap;

/// Fields rounded to integers on writeback; all other fields stay float32.
pub fn int_field(name: &str) -> bool {
    matches!(
        name,
        "maxHp"
            | "atk"
            | "def"
            | "cost"
            | "blockCnt"
            | "respawnTime"
            | "maxDeployCount"
            | "maxDeckStackCnt"
            | "tauntLevel"
            | "massLevel"
            | "baseForceLevel"
            | "blockVolume"
            | "maxEp"
    )
}

/// Round half-to-even conversion from `f32` to `i64`.
pub fn int_from_float(value: f32) -> i64 {
    let rounded = f64::from(value).round_ties_even();
    if rounded == f64::INFINITY {
        i64::from(i32::MIN)
    } else {
        i64::from(rounded as i32)
    }
}

/// Store a float value into a named field (rounding integer-typed fields).
pub fn store(name: &str, value: f32) -> f32 {
    if int_field(name) {
        int_from_float(value) as f32
    } else {
        value
    }
}

/// Store a fixed-point value via its float representation.
pub fn store_fp(name: &str, value: Fp) -> f32 {
    store(name, value.as_f32())
}

/// Named numeric attribute table stored as `f32` values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data(pub BTreeMap<String, f32>);

impl Data {
    fn from_table(data: &Value) -> Self {
        Self(
            data.as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| v.as_f64().map(|n| (k.clone(), n as f32)))
                .collect(),
        )
    }

    pub fn get(&self, name: &str) -> Option<f32> {
        self.0.get(name).copied()
    }

    /// Read a field as Q32.32 fixed-point (absent reads as zero).
    pub fn fp(&self, name: &str) -> Fp {
        Fp::from_f32(self.get(name).unwrap_or(0.0))
    }

    pub fn set(&mut self, name: &str, value: f32) {
        self.0.insert(name.to_string(), store(name, value));
    }

    /// Field-by-field additive delta application.
    pub fn apply_delta(&mut self, delta: &Data) {
        for (name, d) in &delta.0 {
            let base = self.get(name).unwrap_or(0.0);
            self.set(name, base + d);
        }
    }
}

fn lerp_field(a: f32, b: f32, t: f32) -> f32 {
    (b - a) * t + a
}

/// Interpolate a sorted `[{level, data}]` keyframe table at `level`.
pub fn key_frames(frames: &[Value], level: i64) -> Option<Data> {
    let lv = |f: &Value| f["level"].as_i64().unwrap_or(0);
    let (first, last) = (frames.first()?, frames.last()?);
    if level < lv(first) {
        return Some(Data::from_table(&first["data"]));
    }
    if level > lv(last) {
        return Some(Data::from_table(&last["data"]));
    }
    if let Some(on) = frames.iter().find(|f| lv(f) == level) {
        return Some(Data::from_table(&on["data"]));
    }
    let i = frames.iter().position(|f| lv(f) > level)?;
    let (from, to) = (&frames[i - 1], &frames[i]);
    let mut t = (level - lv(from)) as f32 / (lv(to) - lv(from)) as f32;
    if t < 0.0 {
        t = 0.0;
    } else if 1.0 < t {
        t = 1.0;
    }
    let (a, b) = (Data::from_table(&from["data"]), Data::from_table(&to["data"]));
    let mut out = Data::default();
    for name in a.0.keys().chain(b.0.keys()) {
        let v = lerp_field(a.get(name).unwrap_or(0.0), b.get(name).unwrap_or(0.0), t);
        out.set(name, v);
    }
    Some(out)
}

/// Compose phase level keyframes and optional progression bonus delta keyframes.
pub fn basic(c: &Value, phase: usize, level: i64, bonus_phase: i64) -> Result<Data, String> {
    let frames = c["phases"]
        .get(phase)
        .and_then(|p| p["attributesKeyFrames"].as_array())
        .ok_or("attributesKeyFrames missing")?;
    let mut data = key_frames(frames, level).ok_or("attributesKeyFrames empty")?;
    if let Some(delta) = c["favorKeyFrames"]
        .as_array()
        .and_then(|f| key_frames(f, bonus_phase))
    {
        data.apply_delta(&delta);
    }
    Ok(data)
}

/// Per-attribute pre-battle modifier operands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Operands {
    pub add: Fp,
    pub mul: Fp,
    pub final_add: Fp,
    pub final_scale: Fp,
    pub equip_add: Fp,
}

impl Default for Operands {
    fn default() -> Self {
        Self {
            add: Fp::ZERO,
            mul: Fp::ONE,
            final_add: Fp::ZERO,
            final_scale: Fp::ONE,
            equip_add: Fp::ZERO,
        }
    }
}

/// Apply pre-battle attribute operands and write back clamped field storage.
pub fn finish(data: &mut Data, name: &str, o: Operands) {
    let raw = data.fp(name);
    let value = ((raw + o.add).mul(o.mul.max(Fp::ZERO)) + o.final_add).mul(o.final_scale) + o.equip_add;
    let (min, max) = range(name);
    data.0.insert(name.to_string(), store_fp(name, value.clamp(min, max)));
}

/// Valid bounds for a camelCase attribute field name.
pub fn range(name: &str) -> (Fp, Fp) {
    let attr = match name {
        "maxHp" => Attr::MaxHp,
        "atk" => Attr::Atk,
        "def" => Attr::Def,
        "magicResistance" => Attr::MagicResistance,
        "cost" => Attr::Cost,
        "blockCnt" => Attr::BlockCnt,
        "moveSpeed" => Attr::MoveSpeed,
        "attackSpeed" => Attr::AttackSpeed,
        "baseAttackTime" => Attr::BaseAttackTime,
        "hpRecoveryPerSec" => Attr::HpRecoveryPerSec,
        "spRecoveryPerSec" => Attr::SpRecoveryPerSec,
        "tauntLevel" => Attr::TauntLevel,
        "baseForceLevel" => Attr::BaseForceLevel,
        "massLevel" => Attr::MassLevel,
        _ => return (Fp::from_raw(i64::MIN), Fp::from_raw(i64::MAX)),
    };
    crate::attributes::range(attr)
}

/// Fold pre-battle `(old + add) * (1 + mul) * final_scaler`, clamped to the
/// field's valid range and written back through `store_fp`.
pub fn apply_final_attribute(
    name: &str,
    stored: Fp,
    add: Fp,
    mul: Fp,
    final_scaler: Fp,
) -> Fp {
    let old = Fp::from_f32(stored.as_f32());
    let value = (old + add).mul(Fp::ONE + mul).mul(final_scaler);
    let (min, max) = range(name);
    Fp::from_f32(store_fp(name, value.clamp(min, max)))
}

/// Apply a single additive or multiplicative rule modifier to a stored attribute.
pub fn rune_change(name: &str, stored: Fp, operand: Fp, multiply: bool) -> Fp {
    let old = Fp::from_f32(stored.as_f32());
    let value = if multiply { old.mul(operand) } else { old + operand };
    let (min, max) = range(name);
    Fp::from_f32(store_fp(name, value.clamp(min, max)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn int_store_rounds_half_to_even() {
        assert_eq!(int_from_float(296.66666), 297);
        assert_eq!(int_from_float(237.01852), 237);
        assert_eq!(int_from_float(10.2), 10);
        assert_eq!(int_from_float(2.5), 2);
        assert_eq!(int_from_float(3.5), 4);
        assert_eq!(int_from_float(-2.5), -2);
        assert_eq!(store("magicResistance", 2.5), 2.5);
    }

    #[test]
    fn lookup_clamps_hits_frames_and_lerps_in_float() {
        let frames = vec![
            json!({"level": 1, "data": {"maxHp": 1060, "atk": 235, "magicResistance": 0.0}}),
            json!({"level": 55, "data": {"maxHp": 1325, "atk": 325, "magicResistance": 10.0}}),
        ];
        let d = key_frames(&frames, 38).unwrap();
        assert_eq!((d.get("maxHp"), d.get("atk")), (Some(1242.0), Some(297.0)));
        let t = 37.0_f32 / 54.0;
        assert_eq!(d.get("magicResistance"), Some(10.0 * t));
        assert_eq!(key_frames(&frames, 0).unwrap().get("maxHp"), Some(1060.0));
        assert_eq!(key_frames(&frames, 90).unwrap().get("maxHp"), Some(1325.0));
        assert_eq!(key_frames(&frames, 55).unwrap().get("atk"), Some(325.0));
        assert!(key_frames(&[], 1).is_none());
    }

    #[test]
    fn rune_change_writes_through_fp_and_float() {
        assert_eq!(rune_change("maxHp", Fp::from_int(1650), Fp::from_f32(1.15), true), Fp::from_int(1898));
        assert_eq!(rune_change("maxHp", Fp::from_int(1650), Fp::from_f32(1.1), true), Fp::from_int(1815));
        assert_eq!(rune_change("atk", Fp::from_int(10), Fp::from_f32(-20.0), false), Fp::ZERO);
        assert_eq!(rune_change("moveSpeed", Fp::from_f32(1.0), Fp::from_f32(1.5), true), Fp::from_f32(1.5));
    }
}
