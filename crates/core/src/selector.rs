//! Simple generic target priority comparison and preference helpers.
//!
//! Provides readable weighted sorting with a configurable tie tolerance and
//! stable preference partitioning. Rule packs requiring domain-specific filter
//! bitsets or quantization rules implement [`crate::slots::TargetingPolicy`].

use crate::fp::Fp;
use std::cmp::Ordering;

/// Candidate paired with a primary tier, sortable weight, and deterministic id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeightedTarget {
    pub weight: Fp,
    pub prior_weight: Fp,
    pub target: u32,
}

/// Compare two [`WeightedTarget`] entries: ascending `prior_weight`, then
/// ascending `weight` (treating differences `<= tolerance` as ties), then
/// ascending `target` id.
pub fn compare_weighted(a: &WeightedTarget, b: &WeightedTarget, tolerance: Fp) -> Ordering {
    let prior = a.prior_weight.cmp(&b.prior_weight);
    if prior != Ordering::Equal {
        return prior;
    }
    let diff = (a.weight - b.weight).abs();
    if diff <= tolerance {
        a.target.cmp(&b.target)
    } else {
        a.weight.cmp(&b.weight)
    }
}

/// Stably partition `items` so entries matching `preferred` come first, then
/// truncate to `max_count`.
pub fn promote_preferred<T>(
    items: &mut Vec<T>,
    max_count: usize,
    preferred: impl Fn(&T) -> bool,
) {
    let mut front = Vec::new();
    let mut rest = Vec::new();
    for item in items.drain(..) {
        if preferred(&item) {
            front.push(item);
        } else {
            rest.push(item);
        }
    }
    front.extend(rest);
    front.truncate(max_count);
    *items = front;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_comparison_uses_tolerance_and_id_tiebreak() {
        let tol = Fp::from_f64(0.01);
        let a = WeightedTarget {
            weight: Fp::from_f64(1.000),
            prior_weight: Fp::ZERO,
            target: 2,
        };
        let b = WeightedTarget {
            weight: Fp::from_f64(1.005),
            prior_weight: Fp::ZERO,
            target: 1,
        };
        // Within tolerance -> tie-break by target id (1 < 2).
        assert_eq!(compare_weighted(&b, &a, tol), Ordering::Less);

        let c = WeightedTarget {
            weight: Fp::from_f64(2.0),
            prior_weight: Fp::ZERO,
            target: 0,
        };
        assert_eq!(compare_weighted(&a, &c, tol), Ordering::Less);
    }

    #[test]
    fn promote_preferred_is_stable_and_truncates() {
        let mut v = vec![1, 2, 3, 4, 5];
        promote_preferred(&mut v, 3, |x| x % 2 == 0);
        assert_eq!(v, vec![2, 4, 1]);
    }
}
