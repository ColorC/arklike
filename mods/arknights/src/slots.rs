//! Rule-pack implementations of the eight [`td_core::slots`] mechanism policies.
//!
//! `AkRules` plugs into the single simulation loop in [`td_core::engine`],
//! supplying Arknights tick cadence, attack-interval scaling, blocking cadence
//! and offset balancing, SP recovery charging, quantized hatred targeting,
//! obstacle-avoidance steering, directional facing, and flow-field route smoothing.

use crate::block_balancer;
use crate::facing;
use crate::fp::Fp;
use crate::selector_source::{weight_gap, weighted_compare, WeightedTarget};
use crate::steering::{self, MoveControllerFields, MoveState, PassMap as AkPassMap, V2 as AkV2};
use std::cmp::Ordering;
use td_core::data::{Cell, Direction};
use td_core::slots::{
    AttackTiming, AttackTimingPolicy, BlockPolicy, FacingPolicy, Phase, PhasePolicy,
    RouteSmoothingPolicy, RulePolicies, SpChargePolicy, SpTrigger, SteeringPolicy,
    TargetCandidate, TargetingPolicy, DEFAULT_PHASES,
};
use td_core::steering::{PassMap, SteeringState, V2};

/// Fixed tick delta in Q32.32 seconds (f32 0.0333333 converted to Q32.32).
pub const FIXED_DELTA_TIME: Fp = Fp::from_raw(143_165_440);

/// Slot 1: 30 ticks/s, fixed delta `143_165_440`, canonical 8-phase table,
/// and post-FSM buff/recovery boundary.
#[derive(Clone, Copy, Debug, Default)]
pub struct AkPhasePolicy;

impl PhasePolicy for AkPhasePolicy {
    fn ticks_per_second(&self) -> u32 {
        30
    }

    fn fixed_delta(&self) -> Fp {
        FIXED_DELTA_TIME
    }

    fn phases(&self) -> &'static [Phase] {
        DEFAULT_PHASES
    }

    fn post_fsm_buff_order(&self) -> bool {
        true
    }
}

/// Slot 2: `base_interval / (clamp(attack_speed, 10, 600) / 100)` in Q32.32.
#[derive(Clone, Copy, Debug, Default)]
pub struct AkAttackTimingPolicy;

impl AttackTimingPolicy for AkAttackTimingPolicy {
    fn compute_timing(&self, base_interval: Fp, attack_speed: Fp, _dt: Fp) -> AttackTiming {
        let clamped = attack_speed.clamp(Fp::from_int(10), Fp::from_int(600));
        let ratio = clamped.div(Fp::from_int(100));
        AttackTiming {
            interval: base_interval.div(ratio),
            windup: Fp::ZERO,
        }
    }
}

/// Slot 3: 3-frame block search cadence, ground intercept radius^2 = 0.5,
/// and rule-pack angular separation via [`crate::block_balancer::calculate`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AkBlockPolicy;

impl BlockPolicy for AkBlockPolicy {
    fn search_period_ticks(&self) -> u8 {
        3
    }

    fn intercept_radius_sq(&self) -> Fp {
        Fp::from_data(0.5)
    }

    fn blocked_offset(
        &self,
        source: V2,
        target: V2,
        min_distance: f32,
        stable_positions: &[V2],
    ) -> V2 {
        let stable: Vec<AkV2> = stable_positions.iter().copied().map(AkV2::from).collect();
        block_balancer::calculate(source.into(), target.into(), min_distance, &stable).into()
    }
}

/// Slot 4: per-second rate product (`spRecoveryPerSec * spRecoverRatio`) fed
/// into [`td_core::world::SpRecoveryTimer`], plus on-attack / on-hit increments.
#[derive(Clone, Copy, Debug, Default)]
pub struct AkSpChargePolicy;

impl SpChargePolicy for AkSpChargePolicy {
    fn sp_delta(&self, trigger: SpTrigger, base_rate: Fp, rate_multiplier: Fp, _dt: Fp) -> Fp {
        match trigger {
            SpTrigger::PerSecond | SpTrigger::OnAttack | SpTrigger::OnHit => {
                base_rate.mul(rate_multiplier)
            }
            SpTrigger::Manual => Fp::ZERO,
        }
    }
}

/// Slot 5: quantized hatred (`taunt * 1_000_000 - dist_to_goal`, gap 0.1),
/// optional flying-first preference, and ascending UID tie-break.
#[derive(Clone, Copy, Debug, Default)]
pub struct AkTargetingPolicy;

impl TargetingPolicy for AkTargetingPolicy {
    fn compare_attack(
        &self,
        a: &TargetCandidate,
        b: &TargetCandidate,
        prefer_flying: bool,
    ) -> Ordering {
        let gap = weight_gap(4);
        let key_a = (!a.blocked_by_attacker, !(prefer_flying && a.flying));
        let key_b = (!b.blocked_by_attacker, !(prefer_flying && b.flying));
        let hatred_a = Fp::from_int(i64::from(a.taunt) * 1_000_000) - a.dist_to_goal;
        let hatred_b = Fp::from_int(i64::from(b.taunt) * 1_000_000) - b.dist_to_goal;
        let wa = WeightedTarget {
            weight: -hatred_a,
            prior_weight: Fp::ZERO,
            target: a.uid,
        };
        let wb = WeightedTarget {
            weight: -hatred_b,
            prior_weight: Fp::ZERO,
            target: b.uid,
        };
        key_a
            .cmp(&key_b)
            .then_with(|| weighted_compare(&wa, &wb, gap, 1_000_000))
    }

    fn compare_heal(&self, a: &TargetCandidate, b: &TargetCandidate) -> Ordering {
        a.hp_ratio.cmp(&b.hp_ratio).then_with(|| a.uid.cmp(&b.uid))
    }
}

/// Slot 6: rule-pack steering, periodic obstacle avoidance, and wall reflection
/// backed by [`crate::steering`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AkSteeringPolicy;

impl SteeringPolicy for AkSteeringPolicy {
    fn step_steering(
        &self,
        state: &mut SteeringState,
        map: &PassMap,
        desired_dir: V2,
        speed: f32,
        dt: f32,
    ) -> V2 {
        let ak_map = AkPassMap {
            width: map.width,
            height: map.height,
            passable: map.passable,
        };
        let mut ak_state = MoveState::reset(state.pos.into(), MoveControllerFields::default());
        ak_state.velocity = state.velocity.into();
        let (delta, _) = steering::move_delta(
            &mut ak_state,
            &ak_map,
            desired_dir.into(),
            dt,
            speed,
            true,
        );
        let delta = steering::reflect_off_unpassable(&ak_map, ak_state.pos, delta);
        state.velocity = ak_state.velocity.into();
        state.pos = V2::new(state.pos.x + delta.x, state.pos.y + delta.y);
        delta.into()
    }
}

/// Slot 7: rule-pack turning threshold and direction quantization backed by
/// [`crate::facing`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AkFacingPolicy;

impl FacingPolicy for AkFacingPolicy {
    fn should_turn(&self, dx: f32, dy: f32) -> bool {
        facing::face_to_target_turns((dx, dy))
    }

    fn quantize_direction(&self, dx: f32, dy: f32) -> Option<Direction> {
        let d = facing::parse_direction((dx, dy), 0.0).ok()?;
        Some(match d {
            facing::Direction::Up => Direction::Up,
            facing::Direction::Right => Direction::Right,
            facing::Direction::Down => Direction::Down,
            facing::Direction::Left => Direction::Left,
        })
    }
}

/// Slot 8: rule-pack flow-field route smoothing backed by [`crate::route`]
/// and [`crate::native_path_source`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AkRouteSmoother;

impl RouteSmoothingPolicy for AkRouteSmoother {
    fn collinear_epsilon(&self) -> f32 {
        1.0e-5
    }

    fn smooth_waypoints(
        &self,
        waypoints: &[V2],
        passable: &dyn Fn(Cell) -> bool,
    ) -> Vec<V2> {
        td_core::route::smooth_waypoints(waypoints, passable, self.collinear_epsilon())
    }
}

/// Aggregated rule-pack policy bundle plugged into [`td_core::engine::BattleDriver`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AkRules {
    pub phases: AkPhasePolicy,
    pub attack: AkAttackTimingPolicy,
    pub block: AkBlockPolicy,
    pub sp: AkSpChargePolicy,
    pub targeting: AkTargetingPolicy,
    pub steering: AkSteeringPolicy,
    pub facing: AkFacingPolicy,
    pub route_smoothing: AkRouteSmoother,
}

impl AkRules {
    pub const fn new() -> Self {
        Self {
            phases: AkPhasePolicy,
            attack: AkAttackTimingPolicy,
            block: AkBlockPolicy,
            sp: AkSpChargePolicy,
            targeting: AkTargetingPolicy,
            steering: AkSteeringPolicy,
            facing: AkFacingPolicy,
            route_smoothing: AkRouteSmoother,
        }
    }
}

pub static AK_RULES: AkRules = AkRules::new();

impl RulePolicies for AkRules {
    type Phases = AkPhasePolicy;
    type Attack = AkAttackTimingPolicy;
    type Block = AkBlockPolicy;
    type Sp = AkSpChargePolicy;
    type Targeting = AkTargetingPolicy;
    type Steering = AkSteeringPolicy;
    type Facing = AkFacingPolicy;
    type RouteSmoothing = AkRouteSmoother;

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
    use crate::data::classify_tile_key;
    use td_core::data::TileKind;

    #[test]
    fn phase_policy_matches_canonical_30hz_table() {
        let p = AK_RULES.phases();
        assert_eq!(p.ticks_per_second(), 30);
        assert_eq!(p.fixed_delta(), FIXED_DELTA_TIME);
        assert_eq!(p.phases().len(), 8);
        assert!(p.post_fsm_buff_order());
    }

    #[test]
    fn attack_timing_clamps_speed_between_10_and_600() {
        let a = AK_RULES.attack();
        let base = Fp::from_data(1.2);
        assert_eq!(
            a.compute_timing(base, Fp::from_int(100), FIXED_DELTA_TIME).interval,
            base
        );
        let slow = a.compute_timing(base, Fp::from_int(1), FIXED_DELTA_TIME).interval;
        let min_clamped = a.compute_timing(base, Fp::from_int(10), FIXED_DELTA_TIME).interval;
        assert_eq!(slow, min_clamped);
        let fast = a.compute_timing(base, Fp::from_int(999), FIXED_DELTA_TIME).interval;
        let max_clamped = a.compute_timing(base, Fp::from_int(600), FIXED_DELTA_TIME).interval;
        assert_eq!(fast, max_clamped);
    }

    #[test]
    fn block_and_sp_policies_match_rule_pack_contract() {
        let b = AK_RULES.block();
        assert_eq!(b.search_period_ticks(), 3);
        assert_eq!(b.intercept_radius_sq(), Fp::from_data(0.5));
        let off = b.blocked_offset(V2::ZERO, V2::new(2.0, 0.0), 0.5, &[]);
        assert!(off.x > 0.0);

        let sp = AK_RULES.sp();
        assert_eq!(
            sp.sp_delta(SpTrigger::PerSecond, Fp::ONE, Fp::from_data(1.3), FIXED_DELTA_TIME),
            Fp::from_data(1.3)
        );
        assert_eq!(sp.sp_delta(SpTrigger::Manual, Fp::ONE, Fp::ONE, FIXED_DELTA_TIME), Fp::ZERO);
    }

    #[test]
    fn targeting_steering_facing_and_route_policies_work() {
        let t = AK_RULES.targeting();
        let blocked = TargetCandidate {
            uid: 2,
            dist_to_goal: Fp::from_int(8),
            taunt: 0,
            flying: false,
            blocked_by_attacker: true,
            hp_ratio: Fp::from_data(0.8),
        };
        let free_closer = TargetCandidate {
            uid: 1,
            dist_to_goal: Fp::from_int(1),
            taunt: 2,
            flying: true,
            blocked_by_attacker: false,
            hp_ratio: Fp::from_data(0.3),
        };
        assert_eq!(t.compare_attack(&blocked, &free_closer, true), Ordering::Less);
        assert_eq!(t.compare_heal(&free_closer, &blocked), Ordering::Less);

        let pass = vec![true; 9];
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let mut st = SteeringState { pos: V2::new(1.0, 1.0), velocity: V2::ZERO };
        let d = AK_RULES.steering().step_steering(&mut st, &map, V2::new(1.0, 0.0), 1.0, 1.0 / 30.0);
        assert!(d.x > 0.0);

        assert!(!AK_RULES.facing().should_turn(0.2, 0.0));
        assert!(AK_RULES.facing().should_turn(0.25, 0.0));
        assert_eq!(AK_RULES.facing().quantize_direction(1.0, 0.0), Some(Direction::Right));

        let sm = AK_RULES.route_smoothing().smooth_waypoints(
            &[V2::new(0.0, 0.0), V2::new(1.0, 0.0), V2::new(2.0, 0.0)],
            &|_| true,
        );
        assert_eq!(sm, vec![V2::new(0.0, 0.0), V2::new(2.0, 0.0)]);
    }

    #[test]
    fn tile_key_classifier_maps_core_kinds() {
        assert_eq!(classify_tile_key("tile_start"), TileKind::Start);
        assert_eq!(classify_tile_key("tile_end"), TileKind::End);
        assert_eq!(classify_tile_key("tile_road"), TileKind::Plain);
        assert_eq!(classify_tile_key("tile_unknown_custom"), TileKind::Unsupported);
    }
}
