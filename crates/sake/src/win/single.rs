//! 単精度の浮動小数点と整数の間の写し。

/// 単精度の小数部を除いた整数。ビット列から仮数をずらして求める。
///
/// # 契約
/// - 後: 0 へ向かって切り捨てた整数。31 ビットに収まらなければ (無限と NaN も) 符号の側の端 @kani(single_trunc)
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f32) -> i32)]
pub(crate) fn trunc_i32(value: f32) -> i32 {
    let bits = value.to_bits();
    let exponent = bits.checked_shr(23).unwrap_or(0) & 0xff;
    if exponent < 127 {
        return 0;
    }
    let power = exponent.saturating_sub(127);
    let mantissa = (bits & 0x007f_ffff) | 0x0080_0000;
    let magnitude = if power >= 31 {
        i32::MAX
    } else if power <= 23 {
        mantissa.checked_shr(23u32.saturating_sub(power)).unwrap_or(0).cast_signed()
    } else {
        mantissa.checked_shl(power.saturating_sub(23)).unwrap_or(0).cast_signed()
    };
    if value.is_sign_negative() { magnitude.saturating_neg() } else { magnitude }
}

/// 整数 `value` に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値で、二つあれば仮数が偶数のもの @kani(single_nearest) @test(nearest_f32_is_the_decimal_reading)
///
/// 篩型で絞らない: 値はどの値でも (丸めるだけ)
#[flux_rs::spec(fn(i64) -> f32)]
pub(crate) const fn nearest_f32(value: i64) -> f32 {
    let size = value.unsigned_abs();
    if size == 0 {
        return 0.0;
    }
    // 一番上の 1 を 63 番へ寄せ、上の 24 ビットを仮数に、残りを端数にする。
    let zeros = size.leading_zeros();
    let whole = size.wrapping_shl(zeros);
    let [_, _, _, _, _, low, middle, high] = whole.to_le_bytes();
    let kept = u32::from_le_bytes([low, middle, high, 0]);
    let rest = whole & 0xff_ffff_ffff;
    let up = rest > 0x80_0000_0000 || (rest == 0x80_0000_0000 && kept & 1 == 1);
    // 仮数の隠れた 1 が、指数に 1 を足す。
    let exponent = 189u32.saturating_sub(zeros).wrapping_shl(23);
    let bits = exponent.wrapping_add(kept).wrapping_add(if up { 1 } else { 0 });
    f32::from_bits(if value < 0 { bits | 0x8000_0000 } else { bits })
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::nearest_f32;

    proptest! {
        /// 十進の表しを単精度として読んだ値 (最も近い値) と同じ。
        #[test]
        fn nearest_f32_is_the_decimal_reading(value: i64, shift in 0u32..63) {
            let value = value >> shift;
            prop_assert_eq!(Ok(nearest_f32(value)), value.to_string().parse::<f32>());
        }
    }
}
