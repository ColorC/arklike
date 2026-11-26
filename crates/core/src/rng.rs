//! Deterministic subtractive pseudo-random number generator (Knuth 55-state
//! lagged Fibonacci algorithm, matching standard `System.Random` semantics)
//! and a stable 64-bit FNV-1a stream hasher.

use crate::fp::Fp;
use serde::{Deserialize, Serialize};

mod seed_array_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &[i32; 56], s: S) -> Result<S::Ok, S::Error> {
        v.as_slice().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[i32; 56], D::Error> {
        let vec = Vec::<i32>::deserialize(d)?;
        vec.try_into()
            .map_err(|_| serde::de::Error::custom("seed_array must have 56 entries"))
    }
}

mod u64_hex {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{v:016x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        let text = String::deserialize(d)?;
        u64::from_str_radix(&text, 16).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtractiveRng {
    inext: usize,
    inextp: usize,
    #[serde(with = "seed_array_serde")]
    seed_array: [i32; 56],
}

impl SubtractiveRng {
    pub fn new(seed: i32) -> Self {
        let abs_seed = if seed < 0 { seed.wrapping_neg() } else { seed };
        let mut mj = 161_803_398_i32.wrapping_sub(abs_seed);
        let mut mk = 1_i32;
        let mut seed_array = [0_i32; 56];
        seed_array[55] = mj;
        for i in 1..55 {
            let index = (21 * i) % 55;
            seed_array[index] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(i32::MAX);
            }
            mj = seed_array[index];
        }
        for _ in 0..4 {
            for i in 1..56 {
                let mut n = seed_array[i].wrapping_sub(seed_array[1 + (i + 30) % 55]);
                if n < 0 {
                    n = n.wrapping_add(i32::MAX);
                }
                seed_array[i] = n;
            }
        }
        Self {
            inext: 0,
            inextp: 31,
            seed_array,
        }
    }

    /// Construct from a 64-bit seed by folding high and low halves into a 32-bit seed.
    pub fn from_u64(seed: u64) -> Self {
        let folded = ((seed ^ (seed >> 32)) & 0x7FFF_FFFF) as i32;
        Self::new(folded)
    }

    fn internal_sample(&mut self) -> i32 {
        self.inext = if self.inext >= 55 { 1 } else { self.inext + 1 };
        self.inextp = if self.inextp >= 55 { 1 } else { self.inextp + 1 };
        let mut n = self.seed_array[self.inext].wrapping_sub(self.seed_array[self.inextp]);
        if n < 0 {
            n = n.wrapping_add(i32::MAX);
        }
        self.seed_array[self.inext] = n;
        n
    }

    /// Uniform sample in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        self.internal_sample() as f64 * (1.0 / i32::MAX as f64)
    }

    /// Uniform integer in `0..bound` (0 when `bound == 0`).
    pub fn below(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        ((self.next_f64() * f64::from(bound)) as u32).min(bound - 1)
    }

    /// Bernoulli trial with fixed-point probability `p` in `[0, 1]`.
    pub fn chance(&mut self, p: Fp) -> bool {
        if p >= Fp::ONE {
            return true;
        }
        if p <= Fp::ZERO {
            return false;
        }
        let sample = Fp::from_f64(self.next_f64());
        sample < p
    }

    /// Weighted pick over positive integer weights (double-precision bucket scan).
    pub fn pick_weighted(&mut self, weights: &[i64]) -> Option<usize> {
        let total: i64 = weights.iter().copied().filter(|w| *w > 0).sum();
        if total <= 0 {
            return None;
        }
        let r = self.next_f64() * total as f64;
        let mut acc = 0_f64;
        for (i, w) in weights.iter().enumerate() {
            if *w <= 0 {
                continue;
            }
            acc += *w as f64;
            if r < acc {
                return Some(i);
            }
        }
        weights.iter().rposition(|w| *w > 0)
    }
}

/// 64-bit FNV-1a hasher for deterministic event-stream and state fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fnv64(#[serde(with = "u64_hex")] u64);

impl Default for Fnv64 {
    fn default() -> Self {
        Fnv64(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv64 {
    pub fn new() -> Fnv64 {
        Fnv64::default()
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}

/// Hash a byte slice with 64-bit FNV-1a.
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h = Fnv64::new();
    h.write(bytes);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_stream() {
        let mut a = SubtractiveRng::new(42);
        let mut b = SubtractiveRng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_f64().to_bits(), b.next_f64().to_bits());
        }
    }

    #[test]
    fn sample_and_index_wrap_are_deterministic() {
        let mut seed_array = [0_i32; 56];
        for (i, v) in seed_array.iter_mut().enumerate() {
            *v = i as i32;
        }
        let mut r = SubtractiveRng {
            inext: 0,
            inextp: 31,
            seed_array,
        };
        assert_eq!(
            r.next_f64(),
            (i32::MAX - 31) as f64 * (1.0 / i32::MAX as f64)
        );
        assert_eq!(r.seed_array[1], i32::MAX - 31);
        r.inext = 55;
        r.inextp = 54;
        assert_eq!(
            r.next_f64(),
            (i32::MAX - 86) as f64 * (1.0 / i32::MAX as f64)
        );
        assert_eq!((r.inext, r.inextp), (1, 55));
    }

    #[test]
    fn rng_and_fnv_serde_roundtrip() {
        let mut r = SubtractiveRng::from_u64(999);
        let _ = r.next_f64();
        let json = serde_json::to_string(&r).unwrap();
        let back: SubtractiveRng = serde_json::from_str(&json).unwrap();
        assert_eq!(r, back);
        assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
