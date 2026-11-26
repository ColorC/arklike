//! Rule-pack RNG adapter over [`td_core::rng::SubtractiveRng`].

pub use td_core::rng::{fnv64, Fnv64, SubtractiveRng};

/// Historical type alias used throughout the rule pack.
pub type LegacyRandom = SubtractiveRng;

/// Rule-pack single-precision weighted-pick extension (`w + 1e-5f >= r`).
pub trait LegacyRngExt {
    fn pick_weighted_native(&mut self, weights: &[i64]) -> Option<usize>;
}

impl LegacyRngExt for SubtractiveRng {
    fn pick_weighted_native(&mut self, weights: &[i64]) -> Option<usize> {
        if weights.is_empty() {
            return None;
        }
        let mut sum = 0f32;
        for w in weights {
            sum += *w as f32;
        }
        let v = self.next_f64() as f32;
        let mut r = (sum - 0f32) * v + 0f32;
        const EPS: f32 = 9.999_999_747_378_752e-6;
        for (i, w) in weights.iter().enumerate() {
            let w = *w as f32;
            if w + EPS >= r {
                return Some(i);
            }
            r -= w;
        }
        Some(weights.len() - 1)
    }
}
