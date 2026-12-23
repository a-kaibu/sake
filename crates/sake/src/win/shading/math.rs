//! シェーダーの命令の、整数との写しと、2 の冪と対数。どのホストでも同じ値になるように、倍精度の四則だけで求める。

use crate::win::single::{narrow, nearest_f32, trunc_i32};

/// 2 の自然対数。
const LN_2: f64 = core::f64::consts::LN_2;
/// 指数の級数の係数 (階乗の逆数)。
const SHARES: [f32; 8] = [1.0, 1.0, 1.0 / 2.0, 1.0 / 6.0, 1.0 / 24.0, 1.0 / 120.0, 1.0 / 720.0, 1.0 / 5040.0];
/// 対数の級数の、一番高い次数。
const LOG_DEGREE: u32 = 21;
/// 2^31。
const HIGH: f32 = 2_147_483_648.0;

/// 0 から 65535 に収めた整数。
///
/// # 契約
/// - 後: 範囲の外は近い端 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも (範囲に収める)
#[flux_rs::spec(fn(i64) -> u16)]
pub(in crate::win) fn short(value: i64) -> u16 {
    let [low, high, ..] = value.clamp(0, i64::from(u16::MAX)).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 0 から 1 に収めた値。
///
/// # 契約
/// - 後: NaN は 0、他は 0 から 1 の中の最も近い値 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
pub(super) const fn unit(value: f32) -> f32 {
    if value > 0.0 { value.min(1.0) } else { 0.0 }
}

/// 小数を捨てた、符号のある整数。
///
/// # 契約
/// - 後: NaN は 0、収まらない値は端 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> i32)]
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
#[flux_rs::spec(fn(f32) -> u32)]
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
#[flux_rs::spec(fn(i32) -> f32)]
pub(super) fn from_int(value: i32) -> f32 {
    nearest_f32(i64::from(value))
}

/// 符号の無い整数に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値 @test(whole_numbers_are_exact)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(u32) -> f32)]
pub(super) fn from_uint(value: u32) -> f32 {
    nearest_f32(i64::from(value))
}

/// 語 `word` の単精度の値。
///
/// # 契約
/// - 後: 正規の数より小さい値は、符号を保った 0 @test(small_values_are_zero)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32) -> f32)]
pub(super) const fn real(word: u32) -> f32 {
    f32::from_bits(if word & 0x7F80_0000 == 0 { word & 0x8000_0000 } else { word })
}

/// 計算の答え `value` の語。
///
/// # 契約
/// - 後: 正規の数より小さい値は、符号を保った 0 @test(small_values_are_zero)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> u32)]
pub(super) const fn flushed(value: f32) -> u32 {
    real(value.to_bits()).to_bits()
}

/// 2 の `value` 乗。
///
/// CI の Windows の描画装置と同じ計算: 半分を足した床を整数の部分とし、残りの自然対数の底の冪を 7 次まで単精度で求める。
///
/// # 契約
/// - 後: 大きすぎれば無限、小さすぎれば 0、NaN は NaN @test(powers_and_logarithms_meet)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
pub(super) fn exp2(value: f32) -> f32 {
    if value.is_nan() {
        return value;
    }
    if value >= 128.0 {
        return f32::INFINITY;
    }
    if value < -127.0 {
        return 0.0;
    }
    let whole = (value + 0.5).floor();
    let rest = (value - whole) * core::f32::consts::LN_2;
    let mut sum = SHARES.iter().rev().fold(0.0f32, |sum, share| sum * rest + share);
    // 2^128 は一つの単精度の値に無いので、半分ずつ掛ける。
    let whole = trunc_i32(whole);
    for power in [whole >> 1, whole.saturating_sub(whole >> 1)] {
        sum *= f32::from_bits(power.saturating_add(127).unsigned_abs() << 23);
    }
    sum
}

/// 長さの二乗 `square` から、標本する段を求める。
///
/// CI の Windows の描画装置の計算: 二乗の仮数 m の対数を 2 (y + y³/3) / ln 2 (y = (m - 1) / (m + 1)) とし、半分を 1/256 へ四捨五入する。
///
/// # 契約
/// - 前: `square` は負でない @caller
/// - 後: 1/256 の段。0 は最も小さい段 @test(levels_follow_the_length)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
pub(super) fn level(square: f32) -> f32 {
    if square < f32::MIN_POSITIVE {
        return f32::MIN;
    }
    if square.is_nan() || square == f32::INFINITY {
        return f32::MAX;
    }
    let bits = square.to_bits();
    let power = f64::from((bits >> 23).cast_signed().saturating_sub(127));
    let mantissa = f64::from(f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000));
    let share = (mantissa - 1.0) / (mantissa + 1.0);
    let whole = power + (share + share * share * share / 3.0) * (2.0 / LN_2);
    narrow((whole * 128.0 + 0.5).floor() / 256.0)
}

/// 2 を底とする `value` の対数。
///
/// # 契約
/// - 後: 最も近い単精度の値。0 は負の無限、負の値は NaN @test(powers_and_logarithms_meet)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
pub(super) fn log2(value: f32) -> f32 {
    if value == 0.0 {
        return f32::NEG_INFINITY;
    }
    if value.is_nan() || value < 0.0 {
        return f32::from_bits(u32::MAX);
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
    use super::{exp2, flushed, from_int, from_uint, int, level, log2, real, short, uint, unit};

    /// 正規の数より小さい値だけが、符号を保った 0 になる。
    #[test]
    fn small_values_are_zero() {
        let words = [1, 0x807F_FFFF, 0x0080_0000, 0x7F80_0001, 0x8000_0000];
        assert_eq!(words.map(|word| real(word).to_bits()), [0, 0x8000_0000, 0x0080_0000, 0x7F80_0001, 0x8000_0000]);
        assert_eq!(flushed(f32::MIN_POSITIVE / 2.0), 0);
    }

    /// 整数との写しは端で止まる。
    #[test]
    fn whole_numbers_are_exact() {
        assert_eq!([f32::NAN, -1.9, 1.9, 3e9, -3e9, -2_147_483_648.0].map(int), [0, -1, 1, i32::MAX, i32::MIN, i32::MIN]);
        assert_eq!([f32::NAN, -1.0, 1.9, 3e9, 5e9, 2_147_483_648.0].map(uint), [0, 0, 1, 3_000_000_000, u32::MAX, 0x8000_0000]);
        assert_eq!([f32::NAN, -1.0, 0.25, 7.0].map(unit), [0.0, 0.0, 0.25, 1.0]);
        assert_eq!([-1, 7, 70_000].map(short), [0, 7, u16::MAX]);
        assert_eq!((from_int(-7), from_uint(u32::MAX)), (-7.0, 4_294_967_296.0));
    }

    /// 段は長さの対数で、仮数が 2 に近いほど対数より小さい。
    #[test]
    fn levels_follow_the_length() {
        assert_eq!([0.0, 1.0, 4.0, 65536.0].map(level), [f32::MIN, 0.0, 1.0, 8.0]);
        // 二乗の対数の 128 倍は 509.546 と 1529.705。
        assert_eq!([libm::powf(2.0, 509.546 / 128.0), libm::powf(2.0, 1529.705 / 128.0)].map(level), [509.0 / 256.0, 1529.0 / 256.0]);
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
            assert!((log2(value) - libm::log2f(value)).abs() <= libm::log2f(value).abs() * 2e-7, "{value}");
            assert!((exp2(value) / libm::exp2f(value) - 1.0).abs() < 2e-7, "{value}");
        }
        assert_eq!((exp2(128.0), exp2(-151.0), log2(0.0)), (f32::INFINITY, 0.0, f32::NEG_INFINITY));
        assert!(log2(-1.0).is_nan() && exp2(f32::NAN).is_nan());
    }
}
