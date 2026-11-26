//! Simple four-way unit facing defaults.
//!
//! Uses straightforward vector-to-cardinal quantization with a clean `0.01`
//! deadzone and `0.2`-tile turning radius. Rule packs with bespoke animation or
//! hysteresis facing implement [`crate::slots::FacingPolicy`].

use crate::data::Direction;

/// Default vector-component deadzone below which facing does not change.
pub const DEFAULT_DEADZONE: f32 = 0.01;

/// Default minimum target distance (in tiles) required to trigger a turn.
pub const DEFAULT_TURN_THRESHOLD: f32 = 0.2;

/// Returns true when displacement `(dx, dy)` exceeds `threshold`.
#[inline]
pub fn should_turn(dx: f32, dy: f32, threshold: f32) -> bool {
    if !dx.is_finite() || !dy.is_finite() || !threshold.is_finite() {
        return false;
    }
    dx * dx + dy * dy > threshold * threshold
}

/// Quantize a 2D vector into a cardinal [`Direction`], returning `None` inside
/// the `deadzone`.
pub fn quantize_direction(dx: f32, dy: f32, deadzone: f32) -> Option<Direction> {
    if !dx.is_finite() || !dy.is_finite() {
        return None;
    }
    let ax = dx.abs();
    let ay = dy.abs();
    if ax <= deadzone && ay <= deadzone {
        return None;
    }
    if ax >= ay {
        Some(if dx >= 0.0 { Direction::Right } else { Direction::Left })
    } else {
        Some(if dy >= 0.0 { Direction::Up } else { Direction::Down })
    }
}

/// Minimal unit facing state for standalone core simulations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FacingState {
    pub direction: Direction,
    pub facing_right: bool,
}

impl Default for FacingState {
    fn default() -> Self {
        Self {
            direction: Direction::Right,
            facing_right: true,
        }
    }
}

impl FacingState {
    /// Update facing from vector `(dx, dy)` using [`DEFAULT_DEADZONE`].
    pub fn face_vector(&mut self, dx: f32, dy: f32) {
        if let Some(dir) = quantize_direction(dx, dy, DEFAULT_DEADZONE) {
            self.direction = dir;
            if dx > DEFAULT_DEADZONE {
                self.facing_right = true;
            } else if dx < -DEFAULT_DEADZONE {
                self.facing_right = false;
            }
        }
    }

    #[inline]
    pub fn sign(&self) -> i32 {
        if self.facing_right { 1 } else { -1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_threshold_and_cardinal_quantization() {
        assert!(!should_turn(0.1, 0.1, DEFAULT_TURN_THRESHOLD));
        assert!(should_turn(0.25, 0.0, DEFAULT_TURN_THRESHOLD));
        assert_eq!(quantize_direction(0.005, -0.005, DEFAULT_DEADZONE), None);
        assert_eq!(quantize_direction(1.0, 0.2, DEFAULT_DEADZONE), Some(Direction::Right));
        assert_eq!(quantize_direction(-0.1, 0.8, DEFAULT_DEADZONE), Some(Direction::Up));
        assert_eq!(quantize_direction(-0.9, -0.3, DEFAULT_DEADZONE), Some(Direction::Left));
        assert_eq!(quantize_direction(0.0, -0.5, DEFAULT_DEADZONE), Some(Direction::Down));
    }

    #[test]
    fn facing_state_updates_horizontal_sign() {
        let mut st = FacingState::default();
        assert_eq!(st.sign(), 1);
        st.face_vector(-0.5, 0.1);
        assert_eq!(st.direction, Direction::Left);
        assert_eq!(st.sign(), -1);
        // Pure vertical turn keeps previous horizontal facing sign.
        st.face_vector(0.0, 1.0);
        assert_eq!(st.direction, Direction::Up);
        assert_eq!(st.sign(), -1);
    }
}
