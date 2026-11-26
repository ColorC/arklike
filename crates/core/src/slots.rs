//! Pluggable mechanism slots driven by the single battle loop in [`crate::engine`].
//!
//! Eight domain-specific mechanics are abstracted behind traits aggregated in
//! [`RulePolicies`]:
//! 1. [`PhasePolicy`] — tick rate, fixed delta, 8-phase execution order, and buff boundary.
//! 2. [`AttackTimingPolicy`] — attack interval, attack-speed clamping, and strike wind-up.
//! 3. [`BlockPolicy`] — search cadence, intercept radius, block eligibility, and blocked-unit offset layout.
//! 4. [`SpChargePolicy`] — per-second (`SpRecoveryTimer` or linear), on-attack, and on-hit SP recovery.
//! 5. [`TargetingPolicy`] — attack and heal candidate sorting and tie-breaking.
//! 6. [`SteeringPolicy`] — velocity integration, obstacle avoidance, and boundary sliding/reflection.
//! 7. [`FacingPolicy`] — turning threshold and cardinal/horizontal direction quantization.
//! 8. [`RouteSmoothingPolicy`] — waypoint collinearity tolerance and line-of-sight route smoothing.
//!
//! [`SimpleRules`] provides self-contained, straightforward default
//! implementations used by standalone content packs (`packs/starter`). Rule
//! packs implement the same eight traits and plug directly into
//! [`crate::engine::step_tick`].

use crate::block_balancer;
use crate::data::{Cell, Direction};
use crate::facing;
use crate::fp::Fp;
use crate::route;
use crate::selector::{compare_weighted, WeightedTarget};
use crate::steering::{self, PassMap, SteeringParams, SteeringState, V2};
use crate::world::{SpRecoveryTimer, Uid};
use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

// ------------------------------------------------------------ 1. Phases ---

/// Canonical 8-phase execution order of the single simulation loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    FrameAdvance,
    Cost,
    Deck,
    Units,
    Map,
    PlayerInput,
    Scheduler,
    LateUpdate,
}

/// Canonical default phase sequence.
pub const DEFAULT_PHASES: &[Phase] = &[
    Phase::FrameAdvance,
    Phase::Cost,
    Phase::Deck,
    Phase::Units,
    Phase::Map,
    Phase::PlayerInput,
    Phase::Scheduler,
    Phase::LateUpdate,
];

/// Slot 1: tick cadence, fixed delta, ordered phase table, and buff boundary.
pub trait PhasePolicy {
    fn ticks_per_second(&self) -> u32 {
        30
    }

    fn fixed_delta(&self) -> Fp {
        Fp::from_ratio(1, i64::from(self.ticks_per_second()))
    }

    fn phases(&self) -> &'static [Phase] {
        DEFAULT_PHASES
    }

    /// True when buff ticks and HP/SP recovery run after a unit's FSM action
    /// rather than before it.
    fn post_fsm_buff_order(&self) -> bool {
        false
    }
}

/// Default sequential phase policy (30 ticks/s, exact 1/30 delta, buff-first order).
#[derive(Clone, Copy, Debug, Default)]
pub struct SimplePhasePolicy;

impl PhasePolicy for SimplePhasePolicy {}

// ------------------------------------------------------ 2. Attack Timing ---

/// Computed timing parameters for one attack cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTiming {
    /// Total duration of one attack cycle in seconds.
    pub interval: Fp,
    /// Pre-hit wind-up delay in seconds (0 = instant impact at cycle start).
    pub windup: Fp,
}

/// Slot 2: converts base interval and attack-speed modifiers into cycle timing.
pub trait AttackTimingPolicy {
    fn compute_timing(&self, base_interval: Fp, attack_speed: Fp, dt: Fp) -> AttackTiming;
}

/// Default attack timing: instant hit (`windup = 0`), interval scaled linearly by `100 / attack_speed`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleAttackTiming;

impl AttackTimingPolicy for SimpleAttackTiming {
    fn compute_timing(&self, base_interval: Fp, attack_speed: Fp, dt: Fp) -> AttackTiming {
        let clamped_speed = attack_speed.clamp(Fp::from_int(10), Fp::from_int(600));
        let scale = Fp::from_int(100).div(clamped_speed);
        let interval = base_interval.mul(scale).max(dt);
        AttackTiming {
            interval,
            windup: Fp::ZERO,
        }
    }
}

// ----------------------------------------------------------- 3. Blocking ---

/// Candidate enemy evaluated for blocking by a ground unit.
#[derive(Clone, Copy, Debug)]
pub struct BlockCandidate {
    pub enemy: Uid,
    pub block_cost: i64,
    pub flying: bool,
    pub unblockable: bool,
    pub dist_sq: Fp,
}

/// Slot 3: determines blocking search period, eligibility, and offset placement.
pub trait BlockPolicy {
    /// Frames between periodic block searches (`1` = every tick).
    fn search_period_ticks(&self) -> u8 {
        1
    }

    /// Maximum squared distance (in tiles^2) at which a ground unit intercepts an enemy.
    fn intercept_radius_sq(&self) -> Fp;

    /// Whether `candidate` can currently be picked up by a blocker with `free_capacity`.
    fn can_block(&self, candidate: &BlockCandidate, free_capacity: i64) -> bool {
        !candidate.flying
            && !candidate.unblockable
            && candidate.block_cost <= free_capacity
            && candidate.dist_sq <= self.intercept_radius_sq()
    }

    /// Compute the blocked offset position for `source` relative to `target`.
    fn blocked_offset(
        &self,
        source: V2,
        target: V2,
        min_distance: f32,
        stable_positions: &[V2],
    ) -> V2;
}

/// Default blocking policy: every-tick interception (`radius = 0.5`) and simple
/// radial-fan offset placement via [`block_balancer::spread_offset`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleBlockPolicy;

impl BlockPolicy for SimpleBlockPolicy {
    fn intercept_radius_sq(&self) -> Fp {
        Fp::from_ratio(1, 4)
    }

    fn blocked_offset(
        &self,
        source: V2,
        target: V2,
        min_distance: f32,
        stable_positions: &[V2],
    ) -> V2 {
        block_balancer::spread_offset(source, target, min_distance, stable_positions)
    }
}

// -------------------------------------------------------- 4. SP Charging ---

/// Trigger source for skill point gain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpTrigger {
    PerSecond,
    OnAttack,
    OnHit,
    Manual,
}

/// Slot 4: computes SP gain for per-second recovery or combat triggers.
pub trait SpChargePolicy {
    fn sp_delta(&self, trigger: SpTrigger, base_rate: Fp, rate_multiplier: Fp, dt: Fp) -> Fp;

    /// Advance a precise periodic SP recovery timer by `dt` at effective `rate`,
    /// returning integer SP triggers fired on this tick.
    fn tick_recovery_timer(&self, timer: &mut SpRecoveryTimer, rate: Fp, dt: Fp) -> i32 {
        if rate != timer.rate {
            if rate > crate::fp::EPSILON {
                if timer.valid() {
                    timer.reset_keep_past(rate);
                } else {
                    *timer = SpRecoveryTimer::new(rate);
                }
            } else {
                *timer = SpRecoveryTimer::new(rate);
            }
        }
        if timer.valid() {
            timer.update_multiple(dt)
        } else {
            0
        }
    }
}

/// Default SP policy: linear fixed-point accumulation scaled by `rate_multiplier.max(0)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleSpPolicy;

impl SpChargePolicy for SimpleSpPolicy {
    fn sp_delta(&self, trigger: SpTrigger, base_rate: Fp, rate_multiplier: Fp, dt: Fp) -> Fp {
        let mul = rate_multiplier.max(Fp::ZERO);
        match trigger {
            SpTrigger::PerSecond => base_rate.mul(mul).mul(dt),
            SpTrigger::OnAttack | SpTrigger::OnHit => base_rate.mul(mul),
            SpTrigger::Manual => Fp::ZERO,
        }
    }
}

// ---------------------------------------------------------- 5. Targeting ---

/// Sort key metadata for target prioritization.
#[derive(Clone, Copy, Debug)]
pub struct TargetCandidate {
    pub uid: Uid,
    pub blocked_by_attacker: bool,
    pub flying: bool,
    /// Remaining route distance to the goal (smaller = closer to leaking).
    pub dist_to_goal: Fp,
    /// Health ratio in `[0, 1]` (used for healing or low-HP selection).
    pub hp_ratio: Fp,
    /// Taunt / priority tier (higher = preferred).
    pub taunt: i32,
}

/// Slot 5: orders valid attack or heal candidates (best candidate first).
pub trait TargetingPolicy {
    fn compare_attack(
        &self,
        a: &TargetCandidate,
        b: &TargetCandidate,
        prefer_flying: bool,
    ) -> Ordering;
    fn compare_heal(&self, a: &TargetCandidate, b: &TargetCandidate) -> Ordering;
}

/// Default targeting policy:
/// - Attacks: higher taunt -> blocked by attacker -> (optional flying) -> closer to goal -> lower uid.
/// - Heals: lower HP ratio -> lower uid.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleTargetingPolicy;

impl TargetingPolicy for SimpleTargetingPolicy {
    fn compare_attack(
        &self,
        a: &TargetCandidate,
        b: &TargetCandidate,
        prefer_flying: bool,
    ) -> Ordering {
        let key_a = (
            -a.taunt,
            !a.blocked_by_attacker,
            !(prefer_flying && a.flying),
        );
        let key_b = (
            -b.taunt,
            !b.blocked_by_attacker,
            !(prefer_flying && b.flying),
        );
        let wa = WeightedTarget {
            weight: a.dist_to_goal,
            prior_weight: Fp::ZERO,
            target: a.uid,
        };
        let wb = WeightedTarget {
            weight: b.dist_to_goal,
            prior_weight: Fp::ZERO,
            target: b.uid,
        };
        key_a
            .cmp(&key_b)
            .then_with(|| compare_weighted(&wa, &wb, Fp::ZERO))
    }

    fn compare_heal(&self, a: &TargetCandidate, b: &TargetCandidate) -> Ordering {
        a.hp_ratio.cmp(&b.hp_ratio).then_with(|| a.uid.cmp(&b.uid))
    }
}

// ----------------------------------------------------------- 6. Steering ---

/// Slot 6: ground steering integration and obstacle avoidance.
pub trait SteeringPolicy {
    fn step_steering(
        &self,
        state: &mut SteeringState,
        map: &PassMap,
        desired_dir: V2,
        speed: f32,
        dt: f32,
    ) -> V2;
}

/// Default steering policy: simple seek + neighbor repulsion + axis wall slide.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleSteeringPolicy {
    pub params: SteeringParams,
}

impl SteeringPolicy for SimpleSteeringPolicy {
    fn step_steering(
        &self,
        state: &mut SteeringState,
        map: &PassMap,
        desired_dir: V2,
        speed: f32,
        dt: f32,
    ) -> V2 {
        steering::simple_step(state, map, desired_dir, speed, dt, self.params)
    }
}

// ------------------------------------------------------------- 7. Facing ---

/// Slot 7: turning threshold and cardinal direction quantization.
pub trait FacingPolicy {
    fn should_turn(&self, dx: f32, dy: f32) -> bool;
    fn quantize_direction(&self, dx: f32, dy: f32) -> Option<Direction>;
}

/// Default facing policy: `0.2`-tile turning radius and `0.01` deadzone.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleFacingPolicy;

impl FacingPolicy for SimpleFacingPolicy {
    fn should_turn(&self, dx: f32, dy: f32) -> bool {
        facing::should_turn(dx, dy, facing::DEFAULT_TURN_THRESHOLD)
    }

    fn quantize_direction(&self, dx: f32, dy: f32) -> Option<Direction> {
        facing::quantize_direction(dx, dy, facing::DEFAULT_DEADZONE)
    }
}

// ---------------------------------------------------- 8. Route Smoothing ---

/// Slot 8: waypoint route simplification and collinearity tolerance.
pub trait RouteSmoothingPolicy {
    fn collinear_epsilon(&self) -> f32 {
        route::DEFAULT_COLLINEAR_EPS
    }

    fn smooth_waypoints(
        &self,
        waypoints: &[V2],
        passable: &dyn Fn(Cell) -> bool,
    ) -> Vec<V2> {
        route::smooth_waypoints(waypoints, passable, self.collinear_epsilon())
    }
}

/// Default route smoother: line-of-sight shortcutting and `0.01` collinearity filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleRouteSmoother;

impl RouteSmoothingPolicy for SimpleRouteSmoother {}

// ------------------------------------------------ Aggregated Rule Bundle ---

/// Combines all eight pluggable mechanism slots into one rule configuration.
pub trait RulePolicies {
    type Phases: PhasePolicy + ?Sized;
    type Attack: AttackTimingPolicy + ?Sized;
    type Block: BlockPolicy + ?Sized;
    type Sp: SpChargePolicy + ?Sized;
    type Targeting: TargetingPolicy + ?Sized;
    type Steering: SteeringPolicy + ?Sized;
    type Facing: FacingPolicy + ?Sized;
    type RouteSmoothing: RouteSmoothingPolicy + ?Sized;

    fn phases(&self) -> &Self::Phases;
    fn attack(&self) -> &Self::Attack;
    fn block(&self) -> &Self::Block;
    fn sp(&self) -> &Self::Sp;
    fn targeting(&self) -> &Self::Targeting;
    fn steering(&self) -> &Self::Steering;
    fn facing(&self) -> &Self::Facing;
    fn route_smoothing(&self) -> &Self::RouteSmoothing;
}

/// Object-safe dynamic facade over [`RulePolicies`] for runtime policy swapping.
pub trait DynRulePolicies: Send + Sync {
    fn dyn_phases(&self) -> &(dyn PhasePolicy + 'static);
    fn dyn_attack(&self) -> &(dyn AttackTimingPolicy + 'static);
    fn dyn_block(&self) -> &(dyn BlockPolicy + 'static);
    fn dyn_sp(&self) -> &(dyn SpChargePolicy + 'static);
    fn dyn_targeting(&self) -> &(dyn TargetingPolicy + 'static);
    fn dyn_steering(&self) -> &(dyn SteeringPolicy + 'static);
    fn dyn_facing(&self) -> &(dyn FacingPolicy + 'static);
    fn dyn_route_smoothing(&self) -> &(dyn RouteSmoothingPolicy + 'static);
}

impl<R> DynRulePolicies for R
where
    R: RulePolicies + Send + Sync + 'static,
    R::Phases: Sized + 'static,
    R::Attack: Sized + 'static,
    R::Block: Sized + 'static,
    R::Sp: Sized + 'static,
    R::Targeting: Sized + 'static,
    R::Steering: Sized + 'static,
    R::Facing: Sized + 'static,
    R::RouteSmoothing: Sized + 'static,
{
    fn dyn_phases(&self) -> &(dyn PhasePolicy + 'static) {
        self.phases()
    }
    fn dyn_attack(&self) -> &(dyn AttackTimingPolicy + 'static) {
        self.attack()
    }
    fn dyn_block(&self) -> &(dyn BlockPolicy + 'static) {
        self.block()
    }
    fn dyn_sp(&self) -> &(dyn SpChargePolicy + 'static) {
        self.sp()
    }
    fn dyn_targeting(&self) -> &(dyn TargetingPolicy + 'static) {
        self.targeting()
    }
    fn dyn_steering(&self) -> &(dyn SteeringPolicy + 'static) {
        self.steering()
    }
    fn dyn_facing(&self) -> &(dyn FacingPolicy + 'static) {
        self.facing()
    }
    fn dyn_route_smoothing(&self) -> &(dyn RouteSmoothingPolicy + 'static) {
        self.route_smoothing()
    }
}

/// Shared, dynamically replaceable [`RulePolicies`] handle used by [`crate::pack::battle::Battle`].
#[derive(Clone)]
pub struct RulesBox(pub Arc<dyn DynRulePolicies>);

impl RulesBox {
    /// Wraps any [`RulePolicies`] implementation for runtime slot dispatch.
    pub fn new<R>(rules: R) -> Self
    where
        R: RulePolicies + Send + Sync + 'static,
        R::Phases: Sized + 'static,
        R::Attack: Sized + 'static,
        R::Block: Sized + 'static,
        R::Sp: Sized + 'static,
        R::Targeting: Sized + 'static,
        R::Steering: Sized + 'static,
        R::Facing: Sized + 'static,
        R::RouteSmoothing: Sized + 'static,
    {
        Self(Arc::new(rules))
    }
}

impl Default for RulesBox {
    fn default() -> Self {
        Self::new(SimpleRules::default())
    }
}

impl fmt::Debug for RulesBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RulesBox(..)")
    }
}

impl RulePolicies for RulesBox {
    type Phases = dyn PhasePolicy + 'static;
    type Attack = dyn AttackTimingPolicy + 'static;
    type Block = dyn BlockPolicy + 'static;
    type Sp = dyn SpChargePolicy + 'static;
    type Targeting = dyn TargetingPolicy + 'static;
    type Steering = dyn SteeringPolicy + 'static;
    type Facing = dyn FacingPolicy + 'static;
    type RouteSmoothing = dyn RouteSmoothingPolicy + 'static;

    fn phases(&self) -> &Self::Phases {
        self.0.dyn_phases()
    }
    fn attack(&self) -> &Self::Attack {
        self.0.dyn_attack()
    }
    fn block(&self) -> &Self::Block {
        self.0.dyn_block()
    }
    fn sp(&self) -> &Self::Sp {
        self.0.dyn_sp()
    }
    fn targeting(&self) -> &Self::Targeting {
        self.0.dyn_targeting()
    }
    fn steering(&self) -> &Self::Steering {
        self.0.dyn_steering()
    }
    fn facing(&self) -> &Self::Facing {
        self.0.dyn_facing()
    }
    fn route_smoothing(&self) -> &Self::RouteSmoothing {
        self.0.dyn_route_smoothing()
    }
}

/// Default copyright-neutral rule bundle backed by the eight simple policies.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimpleRules {
    pub phases: SimplePhasePolicy,
    pub attack: SimpleAttackTiming,
    pub block: SimpleBlockPolicy,
    pub sp: SimpleSpPolicy,
    pub targeting: SimpleTargetingPolicy,
    pub steering: SimpleSteeringPolicy,
    pub facing: SimpleFacingPolicy,
    pub route_smoothing: SimpleRouteSmoother,
}

impl RulePolicies for SimpleRules {
    type Phases = SimplePhasePolicy;
    type Attack = SimpleAttackTiming;
    type Block = SimpleBlockPolicy;
    type Sp = SimpleSpPolicy;
    type Targeting = SimpleTargetingPolicy;
    type Steering = SimpleSteeringPolicy;
    type Facing = SimpleFacingPolicy;
    type RouteSmoothing = SimpleRouteSmoother;

    fn phases(&self) -> &Self::Phases {
        &self.phases
    }
    fn attack(&self) -> &Self::Attack {
        &self.attack
    }
    fn block(&self) -> &Self::Block {
        &self.block
    }
    fn sp(&self) -> &Self::Sp {
        &self.sp
    }
    fn targeting(&self) -> &Self::Targeting {
        &self.targeting
    }
    fn steering(&self) -> &Self::Steering {
        &self.steering
    }
    fn facing(&self) -> &Self::Facing {
        &self.facing
    }
    fn route_smoothing(&self) -> &Self::RouteSmoothing {
        &self.route_smoothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_rules_provide_deterministic_defaults() {
        let rules = SimpleRules::default();
        assert_eq!(rules.phases().phases().first(), Some(&Phase::FrameAdvance));
        assert_eq!(rules.phases().phases().last(), Some(&Phase::LateUpdate));
        assert_eq!(rules.phases().ticks_per_second(), 30);

        let dt = rules.phases().fixed_delta();
        let t = rules
            .attack()
            .compute_timing(Fp::from_int(1), Fp::from_int(200), dt);
        assert_eq!(t.windup, Fp::ZERO);
        assert_eq!(t.interval, Fp::from_ratio(1, 2));

        let sp = rules
            .sp()
            .sp_delta(SpTrigger::PerSecond, Fp::ONE, Fp::from_int(2), dt);
        assert!(sp > Fp::ZERO);

        let a = TargetCandidate {
            uid: 1,
            blocked_by_attacker: false,
            flying: false,
            dist_to_goal: Fp::from_int(2),
            hp_ratio: Fp::ONE,
            taunt: 0,
        };
        let b = TargetCandidate {
            uid: 2,
            blocked_by_attacker: true,
            flying: false,
            dist_to_goal: Fp::from_int(5),
            hp_ratio: Fp::from_ratio(1, 2),
            taunt: 0,
        };
        assert_eq!(
            rules.targeting().compare_attack(&b, &a, false),
            Ordering::Less
        );
        assert_eq!(rules.targeting().compare_heal(&b, &a), Ordering::Less);

        let off = rules.block().blocked_offset(
            V2::new(0.0, 0.0),
            V2::new(0.4, 0.0),
            0.4,
            &[V2::new(0.4, 0.0)],
        );
        assert!(off.x.is_finite() && off.y.is_finite());
        assert!(off.sub(V2::new(0.4, 0.0)).length() > 0.1);

        let pass = vec![true; 9];
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let mut st = SteeringState { pos: V2::new(1.0, 1.0), velocity: V2::ZERO };
        let delta = rules.steering().step_steering(&mut st, &map, V2::new(1.0, 0.0), 1.0, 1.0 / 30.0);
        assert!(delta.x > 0.0);

        assert!(rules.facing().should_turn(0.3, 0.0));
        assert_eq!(rules.facing().quantize_direction(1.0, 0.0), Some(Direction::Right));

        let smoothed = rules.route_smoothing().smooth_waypoints(
            &[V2::new(0.0, 0.0), V2::new(1.0, 0.0), V2::new(2.0, 0.0)],
            &|_| true,
        );
        assert_eq!(smoothed, vec![V2::new(0.0, 0.0), V2::new(2.0, 0.0)]);
    }
}
