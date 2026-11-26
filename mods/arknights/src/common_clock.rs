//! Ordinary Ability/EasyToStartAbility clock state, independent of buff expiry.
use crate::{fp::Fp, nodes::Cmp, world::PeriodicTimer};

#[derive(Clone, Debug)]
pub struct Clock {
    pub timer: PeriodicTimer,
    pub duration_snapshot: Option<Fp>,
    /// AbstractAnimatedAbility.UpdatePlaybackSpeed timing0 on OnAttached.
    pub cast_timing: Option<(Fp, Fp)>,
    /// Managed zero-initialized field +0x110, retained across Cleanup/Reset.
    pub spell_count: i32,
    pub last_tick: Option<u32>,
    pub unresolved: Option<String>,
}

impl Clock {
    /// Ability.Reset L63-69 -> PeriodicTimer.Reset L35-43.
    pub fn attached(cooldown: Fp) -> Self {
        Self { timer: PeriodicTimer::new_ready(cooldown), duration_snapshot: None, cast_timing: None,
            spell_count: 0, last_tick: None, unresolved: None }
    }

    /// Reattach resets only the timer; it does not reset spellCnt/duration.
    pub fn reset_for_attach(&mut self, cooldown: Fp) {
        self.timer.reset_period(cooldown, false);
        self.cast_timing = None;
        self.unresolved = None;
    }

    /// CastDirectly L112-113 resets the cached timer period, before
    /// StartCastingInternal. It does not call the virtual cooldown getter.
    pub fn begin_cast(&mut self) {
        self.timer.reset(true);
        self.unresolved = None;
    }

    pub fn known_timer(&self) -> Result<&PeriodicTimer, String> {
        if let Some(why) = &self.unresolved { return Err(why.clone()); }
        Ok(&self.timer)
    }

    /// Entity L93-98 checks IsOnFirstCastFrame independently
    /// of casting, then Ability calls timer slot5 Update.
    pub fn tick(&mut self, frame: u32, cast_frame: u32, delta: Fp) -> Result<(), String> {
        if frame == cast_frame { self.last_tick = Some(frame); return Ok(()); }
        self.known_timer()?;
        if self.last_tick == Some(frame) { return Ok(()); }
        self.last_tick = Some(frame);
        self.timer.update(delta);
        Ok(())
    }

    /// EasyToStart._CheckNeedResetCooldown L45-89. Dependencies are
    /// lazy: unequal duration/cooldown never reads the selected frame input.
    pub fn need_easy_reset(&self, strategy: i32, cooldown: Fp,
        half_fixed_frame: impl FnOnce() -> Result<Fp, String>,
        one_frame: impl FnOnce() -> Result<Fp, String>) -> Result<bool, String> {
        let duration = self.duration_snapshot.ok_or("EasyToStart GetDuration snapshot missing")?;
        if !Cmp::Eq.test_source(duration, cooldown, true) { return Ok(false); }
        match strategy {
            1 => Ok(Cmp::Lt.test_source(self.known_timer()?.remaining, half_fixed_frame()?, true)),
            2 => Ok(Cmp::Lt.test_source(self.known_timer()?.remaining, one_frame()?, true)),
            3 => Ok(Cmp::Le.test_source(self.known_timer()?.remaining, Fp::ZERO, true)),
            _ => Ok(false),
        }
    }

    /// Ability.UpdateCooldownWhenFinish L39-62, after OnCastEnd.
    pub fn finish_cooldown(&mut self, reason: u8, reset_cd: bool) {
        if reset_cd { self.timer.reset(true); self.unresolved = None; }
        else if reason == 3 && self.spell_count == 0 {
            self.timer.reset(false); self.unresolved = None;
        }
    }
}

/// GlobalConsts.cctor @9502a1c..9502a74: Unity's fixedDeltaTime
/// Single -> FP -> multiply FP.Half. No Battle.dt/render-clock substitution.
pub fn half_fixed_frame(input: Option<f32>) -> Result<Fp, String> {
    let value = input.ok_or("GlobalConsts.HALF_FIXED_DELTA_TIME_FP: Unity fixedDeltaTime input missing")?;
    if !value.is_finite() { return Err("Unity fixedDeltaTime input nonfinite".into()); }
    Ok(Fp::from_f32(value).mul(Fp::from_raw(1i64 << 31)))
}
