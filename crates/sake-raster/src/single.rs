//! 単精度の浮動小数点と、整数や倍精度の間の写し。

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};

/// 単精度の小数部を除いた整数。ビット列から仮数をずらして求める。
///
/// # 契約
/// - 後: 0 へ向かって切り捨てた整数。31 ビットに収まらなければ (無限と NaN も) 符号の側の端 @kani(single_trunc)
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[must_use]
pub fn trunc_i32(value: f32) -> i32 {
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

/// 整数 `value` の下の 16 ビットの単精度の値。
///
/// # 契約
/// - 後: 下の 16 ビットの整数と同じ値 @test(singles_are_the_nearest_ones)
///
/// 篩型で絞らない: 値はどの値でも (下の桁だけを読む)
#[must_use]
pub fn low_f32(value: u32) -> f32 {
    let [low, high, ..] = value.to_le_bytes();
    f32::from(u16::from_le_bytes([low, high]))
}

/// 整数 `value` に最も近い単精度の値。
///
/// # 契約
/// - 後: 最も近い値で、二つあれば仮数が偶数のもの @test(singles_are_the_nearest_ones)
///
/// 篩型で絞らない: 値はどの値でも (丸めるだけ)
#[must_use]
pub fn nearest_f32(value: i64) -> f32 {
    f32::from_bits(low32(ieee::from_int(Size::Single, value, Mode::NEAREST).bits))
}

/// 倍精度の値の床。
///
/// # 契約
/// - 後: `value` 以下の最大の整数。32 ビットに収まらなければ端、NaN は 0 @kani(double_floor)
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[must_use]
pub fn floor_i32(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    // 2^52 + 2^51 を足すと、整数が仮数の下の桁に二の補数で並ぶ。
    let placed = value.floor().clamp(-2_147_483_648.0, 2_147_483_647.0) + 6_755_399_441_055_744.0;
    let [a, b, c, d, ..] = placed.to_bits().to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// 小さい側の整数に切り捨てる。±2^50 の外は端で止め、NaN は 0。
///
/// # 契約
/// - 後: 上の通り @test(wide_floors_keep_every_bit)
#[must_use]
pub fn floor_i64(value: f64) -> i64 {
    const EDGE: f64 = 1_125_899_906_842_624.0;
    const UNIT: f64 = 1_048_576.0;
    if value.is_nan() {
        return 0;
    }
    let value = value.floor().clamp(-EDGE, EDGE);
    let high = floor_i32(value / UNIT);
    let low = floor_i32(value - f64::from(high) * UNIT);
    i64::from(high).saturating_mul(1 << 20).saturating_add(i64::from(low))
}

/// 倍精度の値に最も近い単精度の値 (中央は仮数が偶数の方)。
///
/// # 契約
/// - 後: IEEE 754 の丸め。NaN は NaN @kani(double_narrows)
///
/// 篩型で絞らない: 値はどの値でも (全ての値に答えがある)
#[must_use]
pub fn narrow(value: f64) -> f32 {
    if value.is_nan() {
        return f32::NAN;
    }
    let bits = value.abs().to_bits();
    // 指数の基準の差 (1023 - 127) を引いた指数。1 以上なら単精度の正規の数、254 を超えればあふれる。
    let exponent = (bits >> 52).cast_signed().saturating_sub(896);
    let (digits, drop) = if exponent > 254 {
        (0x7F80_0000 << 29, 29)
    } else if exponent > 0 {
        (bits.saturating_sub(896 << 52), 29)
    } else {
        ((bits & 0x000F_FFFF_FFFF_FFFF) | 0x0010_0000_0000_0000, 30u64.saturating_add(exponent.unsigned_abs()).min(63))
    };
    // 落とす桁が半分を超えるか、ちょうど半分で残る桁が奇数なら、残る桁に 1 を足す。
    let odd = (digits >> drop) & 1;
    let half = 1u64 << drop.saturating_sub(1);
    let [a, b, c, d, ..] = (digits.saturating_add(half.saturating_sub(1)).saturating_add(odd) >> drop).to_le_bytes();
    f32::from_le_bytes([a, b, c, d]).copysign(if value.is_sign_negative() { -1.0 } else { 1.0 })
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{floor_i64, low_f32, narrow, nearest_f32};

    #[test]
    fn wide_floors_stop_at_the_edges() {
        assert_eq!([f64::NAN, f64::INFINITY, -1.0e300].map(floor_i64), [0, 1 << 50, -(1 << 50)]);
    }

    proptest! {
        #[test]
        fn wide_floors_keep_every_bit(value in -(1_i64 << 48)..1_i64 << 48, part in 0_u32..16) {
            let (high, low) = (i32::try_from(value >> 20).unwrap(), i32::try_from(value & 0xF_FFFF).unwrap());
            let exact = f64::from(high) * 1_048_576.0 + f64::from(low);
            prop_assert_eq!(floor_i64(exact + f64::from(part) / 16.0), value);
        }

        /// 十進の表しを単精度として読んだ値 (最も近い値) と同じ。
        #[test]
        fn singles_are_the_nearest_ones(value: i64, shift in 0u32..63, bits: u64) {
            let value = value >> shift;
            prop_assert_eq!(Ok(nearest_f32(value)), value.to_string().parse::<f32>());
            let [low, high, ..] = bits.to_le_bytes();
            let low = u16::from_le_bytes([low, high]);
            prop_assert_eq!(low_f32(u32::from(low) | 0x1_0000), f32::from(low));
            // どの大きさの数も、単精度の範囲の近くの数も。
            for wide in [f64::from_bits(bits), f64::from_bits(bits >> 4 | 0x3800_0000_0000_0000)] {
                prop_assume!(!wide.is_nan());
                prop_assert_eq!(Ok(narrow(wide)), format!("{wide:e}").parse::<f32>());
            }
        }
    }
}
