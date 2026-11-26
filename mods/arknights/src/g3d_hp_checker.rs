//! Current rule-spec HpRatioToggleChecker -0d, ordinary native branch.
//! Ability owns toggled/nextActiveTime; this checker owns only its once latch.

use crate::fp::Fp;
use crate::nodes::Cmp;
use crate::prefab::Comp;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpCheckerConfig {
    pub min: f32,
    pub max: f32,
    pub delay: f32,
    pub lt: bool,
    pub once: bool,
    pub set_initial: bool,
    pub initial: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HpCheckerState {
    pub has_changed: bool,
    pub next_active: Fp,
}

fn number(value: f64, key: &str) -> Result<f32, String> {
    let result = value as f32;
    if !value.is_finite() || !result.is_finite() {
        return Err(format!("HpRatioToggleChecker nonfinite {key}"));
    }
    let scaled = f64::from(result) * 4_294_967_296.0;
    if scaled < -9_223_372_036_854_775_808.0 || scaled >= 9_223_372_036_854_775_808.0 {
        return Err(format!("HpRatioToggleChecker FP conversion range {key}"));
    }
    Ok(result)
}

fn scalar(c: &Comp, key: &str) -> Result<f32, String> {
    match c.opts.get(key) {
        // Comp extraction deliberately elides serialized zero values;
        // absent max is serialized 0, not the native constructor's 1.
        None => Ok(0.0),
        Some(v) => number(v.as_f64().ok_or_else(|| format!("HpRatioToggleChecker nonnumeric {key}"))?, key),
    }
}

pub(crate) fn flag(c: &Comp, key: &str) -> Result<bool, String> {
    match c.opts.get(key) {
        None => Ok(false),
        Some(v) if v.as_bool().is_some() => Ok(v.as_bool().unwrap()),
        Some(v) if v.as_i64() == Some(0) => Ok(false),
        Some(v) if v.as_i64() == Some(1) => Ok(true),
        _ => Err(format!("{} nonboolean {key}", c.class)),
    }
}

/// LoadData consumes the owning ability's effective Blackboard.
/// Input origin must be established by the caller; an unknown origin is
/// not an empty blackboard. Min/max/delay remain float32 until consumption.
pub(crate) fn load(c: &Comp, bb: &dyn Fn(&str) -> Option<f64>, known: bool) -> Result<HpCheckerConfig, String> {
    if !known { return Err("HpRatioToggleChecker effective blackboard origin not established".into()); }
    for key in c.opts.keys() {
        if !matches!(key.as_str(), "_minHpRatio" | "_maxHpRatio" | "_restoreDelay" | "_useLTForMax" | "_toggleOnce" | "_setInitialToggle" | "_initialToggle" | "_loadMinHpRatioFromBlackboard") {
            return Err(format!("HpRatioToggleChecker unsupported field {key}"));
        }
    }
    let mut min = scalar(c, "_minHpRatio")?;
    let mut max = scalar(c, "_maxHpRatio")?;
    let delay = match bb("delay") { Some(v) => number(v, "delay")?, None => scalar(c, "_restoreDelay")? };
    if let Some(v) = bb("hp_ratio") {
        if flag(c, "_loadMinHpRatioFromBlackboard")? { min = number(v, "hp_ratio")?; }
        else { max = number(v, "hp_ratio")?; }
    } else {
        // Validate the flag even when this blackboard omits hp_ratio.
        flag(c, "_loadMinHpRatioFromBlackboard")?;
    }
    if delay != 0.0 {
        return Err(format!("HpRatioToggleChecker effective delay {delay}: AddPassiveBuffs delayed gate Host not supported"));
    }
    Ok(HpCheckerConfig { min, max, delay, lt: flag(c, "_useLTForMax")?, once: flag(c, "_toggleOnce")?,
        set_initial: flag(c, "_setInitialToggle")?, initial: flag(c, "_initialToggle")? })
}

impl HpCheckerConfig {
    /// Entity.hpRatio -> Clamp01(FP hp / FP maxHp), then
    /// _CheckCondition -> MathUtil GE/LE/LT with raw eps42950.
    pub fn condition(self, alive: bool, hp: Fp, max_hp: Fp) -> Result<bool, String> {
        if !alive { return Ok(false); }
        let ratio = hp.checked_div(max_hp).ok_or_else(|| "HpRatioToggleChecker native hpRatio division exceptional path".to_string())?.max(Fp::ZERO).min(Fp::ONE);
        Ok(Cmp::Ge.test_source(ratio, Fp::from_f32(self.min), true)
            && if self.lt { Cmp::Lt.test_source(ratio, Fp::from_f32(self.max), true) }
                else { Cmp::Le.test_source(ratio, Fp::from_f32(self.max), true) })
    }

    pub fn initial(self, alive: bool, hp: Fp, max_hp: Fp) -> Result<bool, String> {
        if self.set_initial { Ok(self.initial) } else { self.condition(alive, hp, max_hp) }
    }

    pub fn require_host(self) -> Result<(), String> {
        if !self.min.is_finite() || !self.max.is_finite() || !self.delay.is_finite() {
            return Err("HpRatioToggleChecker nonfinite loaded config".into());
        }
        number(f64::from(self.min), "loaded min")?;
        number(f64::from(self.max), "loaded max")?;
        number(f64::from(self.delay), "loaded delay")?;
        if self.delay != 0.0 {
            return Err(format!("HpRatioToggleChecker effective delay {}: AddPassiveBuffs delayed gate Host not supported", self.delay));
        }
        Ok(())
    }
}
