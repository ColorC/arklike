//! Blocked-unit spatial separation step.
//!
//! Computes a single-step offset around a blocker so multiple blocked units do
//! not stack on identical coordinates.

use crate::steering::V2;

const NEAR_SQUARE: f32 = f32::from_bits(0x3c23d70b);
const FAR_SQUARE: f32 = f32::from_bits(0x3e23d70b);
const FAR_DISTANCE: f32 = f32::from_bits(0x3ecccccd);
const SEPARATE_STEP: f32 = f32::from_bits(0x3e4ccccd);

fn square(v: V2) -> f32 {
    v.x * v.x + v.y * v.y
}

fn minus(a: V2, b: V2) -> V2 {
    V2 { x: a.x - b.x, y: a.y - b.y }
}

/// Extend `offset` to at least `min_distance` (returning zero if magnitude <= 1e-5).
pub fn extend_to_min_length(offset: V2, min_distance: f32) -> V2 {
    if square(offset) < min_distance * min_distance {
        let n = offset.normalized();
        V2 { x: n.x * min_distance, y: n.y * min_distance }
    } else {
        offset
    }
}

/// Compute a separated offset from `source` toward `target` against existing
/// `stable_positions`, preserving the extended offset magnitude.
pub fn calculate(source: V2, target: V2, min_distance: f32, stable_positions: &[V2]) -> V2 {
    let offset = extend_to_min_length(minus(target, source), min_distance);
    let candidate = V2 { x: source.x + offset.x, y: source.y + offset.y };
    if !stable_positions.iter().any(|&p| square(minus(candidate, p)) < NEAR_SQUARE) {
        return offset;
    }
    let mut separation = V2::ZERO;
    for &stable in stable_positions {
        let delta = minus(candidate, stable);
        let distance_square = square(delta);
        let contribution = if distance_square < NEAR_SQUARE {
            let radial = minus(stable, source);
            V2 { x: radial.y, y: -radial.x }.normalized()
        } else if distance_square < FAR_SQUARE {
            let distance = distance_square.sqrt();
            let normalized = delta.normalized();
            V2 {
                x: (normalized.x * (FAR_DISTANCE - distance)) * 50.0,
                y: (normalized.y * (FAR_DISTANCE - distance)) * 50.0,
            }
        } else {
            continue;
        };
        separation.x += contribution.x;
        separation.y += contribution.y;
    }
    let direction = separation.normalized();
    let next = V2 {
        x: offset.x + direction.x * SEPARATE_STEP,
        y: offset.y + direction.y * SEPARATE_STEP,
    }
    .normalized();
    let length = square(offset).sqrt();
    V2 { x: length * next.x, y: length * next.y }
}
