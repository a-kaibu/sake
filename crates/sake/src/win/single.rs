//! 単精度の浮動小数点と、整数や倍精度の間の写し。

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};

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
/// - 後: 最も近い値で、二つあれば仮数が偶数のもの @test(singles_are_the_nearest_ones)
///
/// 篩型で絞らない: 値はどの値でも (丸めるだけ)
#[flux_rs::spec(fn(i64) -> f32)]
pub(crate) fn nearest_f32(value: i64) -> f32 {
    f32::from_bits(low32(ieee::from_int(Size::Single, value, Mode::NEAREST).bits))
}

/// 倍精度の値 `value` に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値で、二つあれば仮数が偶数のもの @test(singles_are_the_nearest_ones)
///
/// 篩型で絞らない: 値はどの値でも (丸めるだけ)
#[flux_rs::spec(fn(f64) -> f32)]
pub(crate) fn narrow_f32(value: f64) -> f32 {
    f32::from_bits(low32(ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{narrow_f32, nearest_f32};

    proptest! {
        /// 十進の表しを単精度として読んだ値 (最も近い値) と同じ。
        #[test]
        fn singles_are_the_nearest_ones(value: i64, shift in 0u32..63, bits: u64) {
            let value = value >> shift;
            prop_assert_eq!(Ok(nearest_f32(value)), value.to_string().parse::<f32>());
            // どの大きさの数も、単精度の範囲の近くの数も。
            for wide in [f64::from_bits(bits), f64::from_bits(bits >> 4 | 0x3800_0000_0000_0000)] {
                prop_assume!(!wide.is_nan());
                prop_assert_eq!(Ok(narrow_f32(wide)), format!("{wide:e}").parse::<f32>());
            }
        }
    }
}
