//! Shared shared scalar contracts used by the runtime fixes.
//! Current81 Blackboard.TryGetInt: FRINTM/FCVTMS at 041f673c/44.

/// ARM64 numeric result of FloorToInt: FCVTMS saturates finite overflow and
/// maps NaN to zero; the explicit +infinity comparison selects INT_MIN.
pub(crate) fn blackboard_int(value: f32) -> i32 {
    if value == f32::INFINITY { i32::MIN } else { value.floor() as i32 }
}

/// PC2.7.91 Blackboard.TryGetInt2379780: cvtps2pd at2379843,
/// Floor4e2b40 (roundsd immediate9), then cvttsd2si at2379850.
/// Keep this distinct from ARM FCVTMS saturation/NaN behavior above.
pub(crate) fn pc_blackboard_int(value:f32)->i32 {
    let value=f64::from(value).floor();
    if !value.is_finite() || value<f64::from(i32::MIN) || value>=2147483648.0 {
        i32::MIN
    } else {value as i32}
}

#[cfg(all(test, feature = "repo-tests"))]
mod pc_blackboard_tests {
    #[test]
    fn native_floor_precedes_conversion_without_fp_quantization() {
        for (value,want) in [(-0.5,-1),(-1.25,-2),(-1e-12,-1),(1.75,1),(0.0,0)] {
            assert_eq!(super::pc_blackboard_int(value),want);
        }
    }
    #[test]
    fn x64_indefinite_result_is_not_arm_saturation_or_nan_zero() {
        for value in [f32::NAN,f32::INFINITY,f32::NEG_INFINITY,2147483648.0,-2147483904.0] {
            assert_eq!(super::pc_blackboard_int(value),i32::MIN);
        }
        assert_eq!(super::pc_blackboard_int(2147483520.0),2147483520);
        assert_eq!(super::pc_blackboard_int(-2147483648.0),i32::MIN);
    }
}

/// MathUtil.RoundToInt -> FP.Round -> FP.AsInt, current81 ARM
/// 0950ef40 / 09512b54 / 09511ee8. Round the Q32 raw word ties to even,
/// then preserve the native low-32-bit integer return (including wrap).
pub(crate) fn round_fp_to_i32(value: crate::fp::Fp) -> i64 {
    let raw = value.raw();
    let whole = raw >> 32;
    let fraction = raw as u64 & 0xffff_ffff;
    let up = fraction > 0x8000_0000 || (fraction == 0x8000_0000 && whole & 1 != 0);
    whole.wrapping_add(i64::from(up)) as i32 as i64
}
