//! The single unified battle simulation loop.
//!
//! Every battle in this workspace — whether backed by standalone JSON content
//! packs (`crate::pack`) or an external rule pack — executes exclusively
//! through [`step_tick`], [`run_ticks`], and [`run_to_end`], dispatching the
//! canonical 8-phase table supplied by [`crate::slots::PhasePolicy`].

use crate::event::Outcome;
use crate::fp::Fp;
use crate::slots::{Phase, PhasePolicy, RulePolicies};

/// Host implementation plugged into the single simulation loop.
///
/// Rule packs implement this trait to attach their slot policies (`Policies`)
/// and phase-specific mechanics without creating a second simulation loop.
pub trait BattleDriver {
    type Policies: RulePolicies;

    /// Active 5-slot rule policy bundle.
    fn policies(&self) -> &Self::Policies;

    /// Called once at the start of every tick before the phase loop.
    fn pre_tick(&mut self) {}

    /// Called immediately before each phase executes.
    fn before_phase(&mut self, _phase_index: u8, _phase: Phase) {}

    /// Phase 1: advance frame counter and play clock by `dt`.
    fn on_frame_advance(&mut self, dt: Fp);

    /// Phase 2: cost / resource regeneration.
    fn on_cost(&mut self);

    /// Phase 3: squad / card redeploy timers.
    fn on_deck(&mut self);

    /// Phase 4: entity updates (buffs, recovery, movement, blocking, attacks, projectiles).
    fn on_units(&mut self);

    /// Phase 5: map tiles and terrain auras.
    fn on_map(&mut self);

    /// Phase 6: queued player / script inputs.
    fn on_player_input(&mut self);

    /// Phase 7: wave scheduler and per-tick registered rule hooks.
    fn on_scheduler(&mut self);

    /// Phase 8: coroutines, physics, cleanup, and terminal outcome checks.
    fn on_late_update(&mut self);

    /// Checked after each phase; returning `true` exits the current tick's phase loop early.
    fn should_abort_tick(&mut self) -> bool {
        false
    }

    /// Called once after the phase loop finishes.
    fn post_tick(&mut self) {}

    /// Current terminal outcome, or `None` while the battle is still running.
    fn outcome(&self) -> Option<Outcome>;

    /// Fatal error (e.g. strict-mode refusal) that halts [`run_to_end`].
    fn fatal_error(&self) -> Option<&str> {
        None
    }
}

/// Advance any [`BattleDriver`] by exactly one tick using its [`PhasePolicy`].
pub fn step_tick<D: BattleDriver>(driver: &mut D) {
    driver.pre_tick();
    let phases = driver.policies().phases().phases();
    let dt = driver.policies().phases().fixed_delta();
    for (idx, &phase) in phases.iter().enumerate() {
        driver.before_phase(idx as u8, phase);
        match phase {
            Phase::FrameAdvance => driver.on_frame_advance(dt),
            Phase::Cost => driver.on_cost(),
            Phase::Deck => driver.on_deck(),
            Phase::Units => driver.on_units(),
            Phase::Map => driver.on_map(),
            Phase::PlayerInput => driver.on_player_input(),
            Phase::Scheduler => driver.on_scheduler(),
            Phase::LateUpdate => driver.on_late_update(),
        }
        if driver.should_abort_tick() {
            break;
        }
    }
    driver.post_tick();
}

/// Advance up to `n` ticks, stopping early once `outcome().is_some()` or a fatal error occurs.
pub fn run_ticks<D: BattleDriver>(driver: &mut D, n: u32) {
    for _ in 0..n {
        if driver.outcome().is_some() || driver.fatal_error().is_some() {
            break;
        }
        step_tick(driver);
    }
}

/// Run a [`BattleDriver`] until `outcome().is_some()` (or `max_steps` ticks).
pub fn run_to_end<D: BattleDriver>(
    driver: &mut D,
    max_steps: Option<u32>,
) -> Result<Outcome, String> {
    if let Some(err) = driver.fatal_error() {
        return Err(err.to_string());
    }
    let mut steps = 0_u32;
    while driver.outcome().is_none() {
        if let Some(limit) = max_steps {
            if steps >= limit {
                return Ok(Outcome::Timeout);
            }
        }
        step_tick(driver);
        steps += 1;
        if let Some(err) = driver.fatal_error() {
            return Err(err.to_string());
        }
    }
    Ok(driver.outcome().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::SimpleRules;

    #[derive(Default)]
    struct MockDriver {
        rules: SimpleRules,
        frame: u32,
        play_time: Fp,
        log: Vec<Phase>,
        stop_at: u32,
        outcome: Option<Outcome>,
    }

    impl BattleDriver for MockDriver {
        type Policies = SimpleRules;
        fn policies(&self) -> &Self::Policies {
            &self.rules
        }
        fn on_frame_advance(&mut self, dt: Fp) {
            self.frame += 1;
            self.play_time += dt;
            self.log.push(Phase::FrameAdvance);
        }
        fn on_cost(&mut self) {
            self.log.push(Phase::Cost);
        }
        fn on_deck(&mut self) {
            self.log.push(Phase::Deck);
        }
        fn on_units(&mut self) {
            self.log.push(Phase::Units);
        }
        fn on_map(&mut self) {
            self.log.push(Phase::Map);
        }
        fn on_player_input(&mut self) {
            self.log.push(Phase::PlayerInput);
        }
        fn on_scheduler(&mut self) {
            self.log.push(Phase::Scheduler);
        }
        fn on_late_update(&mut self) {
            self.log.push(Phase::LateUpdate);
            if self.frame >= self.stop_at {
                self.outcome = Some(Outcome::Win);
            }
        }
        fn outcome(&self) -> Option<Outcome> {
            self.outcome
        }
    }

    #[test]
    fn single_loop_runs_canonical_phase_order_until_outcome() {
        let mut d = MockDriver {
            stop_at: 2,
            ..Default::default()
        };
        let out = run_to_end(&mut d, Some(10)).unwrap();
        assert_eq!(out, Outcome::Win);
        assert_eq!(d.frame, 2);
        assert_eq!(d.log.len(), 16);
        assert_eq!(d.log[0], Phase::FrameAdvance);
        assert_eq!(d.log[7], Phase::LateUpdate);
        assert_eq!(d.log[8], Phase::FrameAdvance);
        assert_eq!(d.log[15], Phase::LateUpdate);
    }
}
