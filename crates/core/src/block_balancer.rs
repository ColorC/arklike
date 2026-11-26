//! Simple default spatial separation for multiple units blocked by one defender.
//!
//! Uses a readable radial fan layout around the blocker to avoid stacking on
//! identical coordinates. Rule packs requiring domain-specific placement rules
//! override [`crate::slots::BlockPolicy::blocked_offset`].

use crate::steering::V2;

/// Minimum preferred spacing between blocked units (in tiles).
pub const DEFAULT_MIN_CLEARANCE: f32 = 0.25;

/// Angular step (radians, ~30 degrees) tried symmetrically when a slot is occupied.
pub const DEFAULT_FAN_STEP_RAD: f32 = 0.52;

/// Distance below which two points are treated as coincident.
const EPSILON: f32 = 0.01;

fn rotate(v: V2, radians: f32) -> V2 {
    let (s, c) = radians.sin_cos();
    V2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

fn min_dist_sq(point: V2, occupied: &[V2]) -> f32 {
    occupied
        .iter()
        .map(|&p| point.sub(p).length_sq())
        .fold(f32::MAX, f32::min)
}

/// Place a blocked unit at distance `>= min_distance` from `source` toward
/// `target`, fanning symmetrically around `source` if `occupied` already holds
/// another unit nearby.
pub fn spread_offset(source: V2, target: V2, min_distance: f32, occupied: &[V2]) -> V2 {
    let raw = target.sub(source);
    let len = raw.length();
    let base_dir = if len > EPSILON {
        raw.scale(1.0 / len)
    } else {
        V2::new(1.0, 0.0)
    };
    let radius = len.max(min_distance.max(EPSILON));
    let base_offset = base_dir.scale(radius);

    if occupied.is_empty() {
        return base_offset;
    }

    let clearance_sq = DEFAULT_MIN_CLEARANCE * DEFAULT_MIN_CLEARANCE;
    let mut best_offset = base_offset;
    let mut best_dist_sq = -1.0_f32;

    for step in 0..=6 {
        let signs: &[f32] = if step == 0 { &[0.0] } else { &[1.0, -1.0] };
        for &sign in signs {
            let candidate_offset = rotate(base_offset, sign * (step as f32) * DEFAULT_FAN_STEP_RAD);
            let candidate_pos = source.add(candidate_offset);
            let d2 = min_dist_sq(candidate_pos, occupied);
            if d2 >= clearance_sq {
                return candidate_offset;
            }
            if d2 > best_dist_sq {
                best_dist_sq = d2;
                best_offset = candidate_offset;
            }
        }
    }
    best_offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads_second_unit_away_from_occupied_slot() {
        let src = V2::ZERO;
        let first = spread_offset(src, V2::new(0.2, 0.0), 0.5, &[]);
        assert!((first.length() - 0.5).abs() < 1e-4);
        assert!(first.x > 0.0);

        let second = spread_offset(src, V2::new(0.2, 0.0), 0.5, &[src.add(first)]);
        assert!((second.length() - 0.5).abs() < 1e-4);
        assert!(second.sub(first).length() >= DEFAULT_MIN_CLEARANCE - 1e-4);
    }
}
