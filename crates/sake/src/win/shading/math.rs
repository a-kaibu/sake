//! シェーダーの命令の、整数との写しと、2 の冪と対数。どのホストでも同じ値になるように、倍精度の四則だけで求める。

use crate::win::single::{narrow, nearest_f32, trunc_i32};

/// 2 の自然対数。
const LN_2: f64 = core::f64::consts::LN_2;
/// 指数の級数の項の数 (小数の部分の半分までなら、倍精度の桁に届く)。
const EXP_TERMS: u32 = 14;
/// 対数の級数の、一番高い次数。
const LOG_DEGREE: u32 = 21;
/// 2^31。
const HIGH: f32 = 2_147_483_648.0;

/// 0 から 1 に収めた値。
///
/// # 契約
/// - 後: NaN は 0、他は 0 から 1 の中の最も近い値 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) const fn unit(value: f32) -> f32 {
    value.max(0.0).min(1.0)
}

/// 小数を捨てた、符号のある整数。
///
/// # 契約
/// - 後: NaN は 0、収まらない値は端 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn int(value: f32) -> i32 {
    if value.is_nan() {
        0
    } else if value <= -HIGH {
        i32::MIN
    } else {
        trunc_i32(value)
    }
}

/// 小数を捨てた、符号の無い整数。
///
/// # 契約
/// - 後: NaN と負の値は 0、収まらない値は最大の整数 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn uint(value: f32) -> u32 {
    if value.is_nan() || value <= 0.0 {
        0
    } else if value >= HIGH * 2.0 {
        u32::MAX
    } else if value >= HIGH {
        trunc_i32(value - HIGH).cast_unsigned() | 0x8000_0000
    } else {
        trunc_i32(value).cast_unsigned()
    }
}

/// 符号のある整数に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn from_int(value: i32) -> f32 {
    nearest_f32(i64::from(value))
}

/// 符号の無い整数に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn from_uint(value: u32) -> f32 {
    nearest_f32(i64::from(value))
}

/// 2 の `value` 乗。
///
/// # 契約
/// - 後: 最も近い単精度の値。大きすぎれば無限、小さすぎれば 0、NaN は NaN @test(powers_and_logarithms_meet)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn exp2(value: f32) -> f32 {
    if value.is_nan() {
        return value;
    }
    if value >= 128.0 {
        return f32::INFINITY;
    }
    if value < -150.0 {
        return 0.0;
    }
    let whole = value.round_ties_even();
    let rest = f64::from(value - whole) * LN_2;
    let mut sum = 1.0;
    for term in (1..EXP_TERMS).rev() {
        sum = 1.0 + sum * rest / f64::from(term);
    }
    let power = u64::from(trunc_i32(whole).saturating_add(1023).unsigned_abs());
    narrow(sum * f64::from_bits(power << 52))
}

/// 2 を底とする `value` の対数。
///
/// # 契約
/// - 後: 最も近い単精度の値。0 は負の無限、負の値は NaN @test(powers_and_logarithms_meet)
///
/// 篩型で絞らない: 値はどの値でも
pub(super) fn log2(value: f32) -> f32 {
    if value == 0.0 {
        return f32::NEG_INFINITY;
    }
    if value.is_nan() || value < 0.0 {
        return f32::NAN;
    }
    if value == f32::INFINITY {
        return value;
    }
    let bits = f64::from(value).to_bits();
    let [.., high, top] = (bits >> 4).to_le_bytes();
    let raw = i32::from(u16::from_le_bytes([high, top]));
    let fraction = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
    // 仮数を 1 を挟む範囲へ移すと、級数の桁落ちが無い。
    let (fraction, power) = if fraction > core::f64::consts::SQRT_2 { (fraction / 2.0, raw.saturating_sub(1022)) } else { (fraction, raw.saturating_sub(1023)) };
    let share = (fraction - 1.0) / (fraction + 1.0);
    let square = share * share;
    let mut sum = 0.0;
    for degree in (1..=LOG_DEGREE).rev().step_by(2) {
        sum = sum * square + 1.0 / f64::from(degree);
    }
    narrow(f64::from(power) + 2.0 * share * sum / LN_2)
}

#[cfg(test)]
mod tests {
    use super::{exp2, from_int, from_uint, int, log2, uint, unit};

    /// 整数との写しは端で止まる。
    #[test]
    fn whole_numbers_are_exact() {
        assert_eq!([f32::NAN, -1.9, 1.9, 3e9, -3e9, -2_147_483_648.0].map(int), [0, -1, 1, i32::MAX, i32::MIN, i32::MIN]);
        assert_eq!([f32::NAN, -1.0, 1.9, 3e9, 5e9, 2_147_483_648.0].map(uint), [0, 0, 1, 3_000_000_000, u32::MAX, 0x8000_0000]);
        assert_eq!([f32::NAN, -1.0, 0.25, 7.0].map(unit), [0.0, 0.0, 0.25, 1.0]);
        assert_eq!((from_int(-7), from_uint(u32::MAX)), (-7.0, 4_294_967_296.0));
    }

    /// 2 の冪は整数で正確で、対数はその逆。
    #[test]
    fn powers_and_logarithms_meet() {
        for power in -126i16..128 {
            let value = exp2(f32::from(power));
            assert_eq!(log2(value), f32::from(power));
        }
        for step in 1u16..2000 {
            let value = f32::from(step) / 97.0;
            assert!((exp2(log2(value)) / value - 1.0).abs() < 1e-6, "{value}");
            assert!((log2(value) - value.log2()).abs() <= value.log2().abs() * 2e-7, "{value}");
            assert!((exp2(value) / value.exp2() - 1.0).abs() < 2e-7, "{value}");
        }
        assert_eq!((exp2(128.0), exp2(-151.0), log2(0.0)), (f32::INFINITY, 0.0, f32::NEG_INFINITY));
        assert!(log2(-1.0).is_nan() && exp2(f32::NAN).is_nan());
    }
}
