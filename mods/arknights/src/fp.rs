//! Q32.32 fixed-point arithmetic re-exported from [`td_core::fp`], plus the
//! rule-pack shift-subtract overflow-sentinel division used for edge vectors.

pub use td_core::fp::*;

/// Rule-pack 33-bit shift-subtract division with overflow sentinels
/// (`i64::MIN + 2`, `i64::MAX - 1`, and `-1` for division by zero).
#[inline]
pub fn exact_div(lhs: Fp, rhs: Fp) -> Fp {
    if rhs.raw() == 0 {
        return -Fp::ONE;
    }
    let mut remainder = lhs.raw().unsigned_abs();
    let mut divisor = rhs.raw().unsigned_abs();
    let mut bits = 33_i32;
    let mut quotient = 0_u64;
    while divisor & 15 == 0 && bits > 3 {
        divisor >>= 4;
        bits -= 4;
    }
    while remainder != 0 && bits >= 0 {
        let shift = (remainder.leading_zeros() as i32).min(bits);
        remainder = remainder.wrapping_shl(shift as u32);
        let digit = remainder / divisor;
        remainder %= divisor;
        bits -= shift;
        quotient = quotient.wrapping_add(digit.wrapping_shl(bits as u32));
        if digit & !(u64::MAX >> bits) != 0 {
            return Fp::from_raw(if (lhs.raw() ^ rhs.raw()) < 0 {
                i64::MIN + 2
            } else {
                i64::MAX - 1
            });
        }
        remainder = remainder.wrapping_mul(2);
        bits -= 1;
    }
    let rounded = (quotient.wrapping_add(1) >> 1) as i64;
    Fp::from_raw(if (lhs.raw() ^ rhs.raw()) < 0 {
        rounded.wrapping_neg()
    } else {
        rounded
    })
}

#[cfg(test)]
mod tests {
    use super::{exact_div, Fp};

    #[test]
    fn division_matches_edge_vectors() {
        let input: serde_json::Value =
            serde_json::from_str(crate::rule_data_str!("native_fp_division_vectors.json")).unwrap();
        for row in input["vectors"].as_array().unwrap() {
            let x = row[0].as_i64().unwrap();
            let y = row[1].as_i64().unwrap();
            let expected = row[2].as_i64().unwrap();
            assert_eq!(
                exact_div(Fp::from_raw(x), Fp::from_raw(y)).raw(),
                expected,
                "raw {x}/{y}"
            );
        }
        assert_eq!(
            exact_div(Fp::from_raw(i64::MIN), Fp::from_int(1)).raw(),
            i64::MIN + 2
        );
        assert_eq!(exact_div(Fp::from_raw(i64::MAX), Fp::from_int(1)).raw(), i64::MAX);
    }
}
