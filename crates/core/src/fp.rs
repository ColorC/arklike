//! Deterministic Q32.32 signed fixed-point arithmetic.
//!
//! Provides wrapping add/sub, signed 128-bit multiplication with arithmetic
//! right shift, exact 128-bit division with round-half-away-from-zero,
//! float conversion, and integer floor square root.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

const FRACTION_BITS: u32 = 32;
const ONE_RAW: i64 = 1_i64 << FRACTION_BITS;
const SCALE: f64 = 4_294_967_296.0;

/// Epsilon threshold (`~1e-5`) used for fixed-point equality and readiness checks.
pub const EPSILON: Fp = Fp::from_raw(42_950);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fp(i64);

impl Fp {
    pub const ZERO: Self = Self(0);
    pub const ONE: Self = Self(ONE_RAW);
    pub const HALF: Self = Self(ONE_RAW >> 1);

    pub const fn from_raw(raw: i64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Integer to Q32.32 fixed-point (two's complement left shift by 32).
    pub const fn from_int(value: i64) -> Self {
        Self(value.wrapping_shl(FRACTION_BITS))
    }

    /// Convert an `f64` content value to Q32.32, rounding to the nearest representable raw value.
    pub fn from_f64(value: f64) -> Self {
        if !value.is_finite() {
            return Self::ZERO;
        }
        Self((value * SCALE).round() as i64)
    }

    /// Single-precision float scaled to Q32.32, truncated toward zero.
    pub fn from_f32(value: f32) -> Self {
        if !value.is_finite() {
            return Self::ZERO;
        }
        Self((f64::from(value) * SCALE) as i64)
    }

    /// Narrow an external JSON `f64` boundary value through `f32` into Q32.32.
    pub fn from_data(value: f64) -> Self {
        Self::from_f32(value as f32)
    }

    /// Floor integer conversion (arithmetic right shift toward negative infinity).
    pub const fn floor_int(self) -> i64 {
        self.0 >> FRACTION_BITS
    }

    /// Ceiling integer conversion.
    pub const fn ceil_int(self) -> i64 {
        (self.0.wrapping_add(ONE_RAW - 1)) >> FRACTION_BITS
    }

    /// Nearest integer, ties rounded up.
    pub const fn round_int(self) -> i64 {
        (self.0.wrapping_add(ONE_RAW >> 1)) >> FRACTION_BITS
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / SCALE
    }

    /// Convert to `f32` directly by scaling the raw integer by `2^-32`.
    pub fn as_f32(self) -> f32 {
        (self.0 as f32) / (SCALE as f32)
    }

    /// Q32.32 multiplication via 128-bit intermediate product.
    #[inline]
    pub fn mul(self, rhs: Self) -> Self {
        Self(((self.0 as i128 * rhs.0 as i128) >> FRACTION_BITS) as i64)
    }

    /// Checked mathematical division rounding half away from zero.
    #[inline]
    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.0 == 0 {
            return None;
        }
        let numerator = (i128::from(self.0).abs()) << FRACTION_BITS;
        let denominator = i128::from(rhs.0).abs();
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        let rounded = quotient + i128::from(remainder * 2 >= denominator);
        let negative = (self.0 < 0) ^ (rhs.0 < 0);
        let signed = if negative { -rounded } else { rounded };
        i64::try_from(signed).ok().map(Self)
    }

    /// Saturating Q32.32 division rounding half away from zero (`0` on division by zero).
    #[inline]
    pub fn div(self, rhs: Self) -> Self {
        if rhs.0 == 0 {
            return Self::ZERO;
        }
        if let Some(v) = self.checked_div(rhs) {
            return v;
        }
        if (self.0 < 0) ^ (rhs.0 < 0) {
            Self(i64::MIN)
        } else {
            Self(i64::MAX)
        }
    }

    /// Construct `num / den` using [`Self::div`].
    pub fn from_ratio(num: i64, den: i64) -> Self {
        Self::from_int(num).div(Self::from_int(den))
    }

    #[inline]
    pub fn max(self, rhs: Self) -> Self {
        if self.0 > rhs.0 { self } else { rhs }
    }

    #[inline]
    pub fn min(self, rhs: Self) -> Self {
        if self.0 < rhs.0 { self } else { rhs }
    }

    /// Clamp to `[min, max]`.
    #[inline]
    pub fn clamp(self, min: Self, max: Self) -> Self {
        let capped = if self.0 > max.0 { max } else { self };
        if capped.0 < min.0 { min } else { capped }
    }

    pub fn abs(self) -> Self {
        Self(self.0.wrapping_abs())
    }

    /// Approximate equality within [`EPSILON`].
    #[inline]
    pub fn approx_eq(self, rhs: Self) -> bool {
        (self - rhs).abs() < EPSILON
    }

    /// Approximate `<=` within [`EPSILON`].
    #[inline]
    pub fn approx_le(self, rhs: Self) -> bool {
        self < rhs + EPSILON
    }

    /// Exact integer-Newton floor square root of a Q32.32 value.
    pub fn sqrt(self) -> Self {
        if self.0 <= 0 {
            return Self::ZERO;
        }
        let n: u128 = (self.0 as u128) << FRACTION_BITS;
        let mut x: u128 = 1u128 << ((128 - n.leading_zeros()).div_ceil(2));
        loop {
            let y = (x + n / x) >> 1;
            if y >= x {
                break;
            }
            x = y;
        }
        while x * x > n {
            x -= 1;
        }
        Self(x as i64)
    }
}

impl Add for Fp {
    type Output = Fp;
    #[inline]
    fn add(self, rhs: Fp) -> Fp {
        Fp(self.0.wrapping_add(rhs.0))
    }
}

impl Sub for Fp {
    type Output = Fp;
    #[inline]
    fn sub(self, rhs: Fp) -> Fp {
        Fp(self.0.wrapping_sub(rhs.0))
    }
}

impl AddAssign for Fp {
    #[inline]
    fn add_assign(&mut self, rhs: Fp) {
        self.0 = self.0.wrapping_add(rhs.0);
    }
}

impl SubAssign for Fp {
    #[inline]
    fn sub_assign(&mut self, rhs: Fp) {
        self.0 = self.0.wrapping_sub(rhs.0);
    }
}

impl Neg for Fp {
    type Output = Fp;
    fn neg(self) -> Fp {
        Fp(self.0.wrapping_neg())
    }
}

impl fmt::Display for Fp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2}", self.to_f64())
    }
}

impl Serialize for Fp {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(self.to_f64())
    }
}

impl<'de> Deserialize<'de> for Fp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fp, D::Error> {
        let v = f64::deserialize(d)?;
        if !v.is_finite() || v.abs() > 1.0e9 {
            return Err(serde::de::Error::custom("fixed-point number out of range"));
        }
        Ok(Fp::from_f64(v))
    }
}

#[cfg(test)]
mod tests {
    use super::Fp;

    #[test]
    fn float_constants_keep_float32_conversion_bits() {
        assert_eq!(Fp::from_f32(0.05).raw(), 214_748_368);
        assert_eq!(Fp::from_f32(0.01).raw(), 42_949_672);
        assert_eq!(Fp::from_f32(-0.1).raw(), -429_496_736);
    }

    #[test]
    fn division_rounds_half_away_from_zero() {
        assert_eq!(Fp::from_int(1).checked_div(Fp::from_int(3)).unwrap().raw(), 1_431_655_765);
        assert_eq!(Fp::from_raw(-1).checked_div(Fp::from_int(2)).unwrap().raw(), -1);
        assert_eq!(Fp::from_int(1).checked_div(Fp::ZERO), None);
        assert_eq!(Fp::from_int(1).div(Fp::ZERO), Fp::ZERO);
        assert_eq!(Fp::from_raw(i64::MIN).div(Fp::from_int(1)).raw(), i64::MIN);
        assert_eq!(Fp::from_raw(i64::MAX).div(Fp::from_int(1)).raw(), i64::MAX);
    }

    #[test]
    fn multiply_floors_negative_fraction() {
        assert_eq!(Fp::from_raw(-1).mul(Fp::from_raw((1 << 32) - 1)).raw(), -1);
    }

    #[test]
    fn sqrt_is_exact_floor() {
        assert_eq!(Fp::from_int(4).sqrt(), Fp::from_int(2));
        assert_eq!(Fp::from_int(9).sqrt(), Fp::from_int(3));
        let two = Fp::from_int(2).sqrt();
        assert!(two.mul(two) <= Fp::from_int(2));
        let next = Fp::from_raw(two.raw() + 1);
        assert!(next.mul(next) >= Fp::from_int(2));
    }
}
