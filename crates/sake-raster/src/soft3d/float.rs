//! ソフトウェアラスタライザの小数の計算。
//!
//! 実機の d3dim700.dll は、x87 を単精度・ゼロ方向への丸めで使い、SSE は最近接の偶数への丸めで使う。Rust の f32 の演算は SSE の側。
//! 一つひとつの式がどちらの側かは kikizake の spec/d3d7.txt (D3D7.TRI.WALK) に従う。

use sake_num::{Absent, OrAbsent as _};

/// 1 − 2^-23。切り上げと切り下げの前に足し引きする。
const ALMOST_ONE: f32 = f32::from_bits(0x3f7f_fffe);
/// 2^31。辺の歩みの小数部の尺度。
pub(super) const FRACTION: f32 = f32::from_bits(0x4f00_0000);

/// x87 の結果: 正確な値 `exact` をゼロ方向へ単精度に丸める。
///
/// # 契約
/// - 後: 絶対値が `exact` 以下で最大の単精度。単精度の正規化数より小さければ 0、大きければ無限 @kani(d3d7_chopping_never_grows)
pub(super) fn chop(exact: f64) -> f32 {
    let bits = exact.to_bits();
    let sign = if exact.is_sign_negative() { 0x8000_0000 } else { 0 };
    let Ok(biased) = u32::try_from((bits >> 52) & 0x7ff) else { return 0.0 };
    let Ok(fraction) = u32::try_from((bits >> 29) & 0x7f_ffff) else { return 0.0 };
    // 倍精度と単精度の指数の偏りの差は 896。
    match biased.checked_sub(896) {
        None | Some(0) => f32::from_bits(sign),
        Some(exponent @ 1..=254) => f32::from_bits(sign | (exponent << 23) | fraction),
        Some(_) => f32::from_bits(sign | 0x7f80_0000),
    }
}

/// 正確な値 `exact` を、最も近い単精度に丸める (真ん中なら偶数)。
///
/// # 契約
/// - 後: [`chop`] の値か、その次に絶対値の大きい単精度のうち近い方 @kani(d3d7_nearest_agrees_with_the_conversion)
pub(super) fn nearest(exact: f64) -> f32 {
    const HALF: u64 = 1 << 28;
    let below = chop(exact);
    let rest = exact.to_bits() & 0x1fff_ffff;
    let up = below != 0.0 && (rest > HALF || (rest == HALF && below.to_bits() & 1 == 1));
    if up { f32::from_bits(below.to_bits().wrapping_add(1)) } else { below }
}

/// x87 の割り算。
pub(super) fn divide(a: f32, b: f32) -> f32 {
    chop(f64::from(a) / f64::from(b))
}

/// x87 の掛け算。
pub(super) fn multiply(a: f32, b: f32) -> f32 {
    chop(f64::from(a) * f64::from(b))
}

/// 深度を 32 ビットの尺度にする。
///
/// # 契約
/// - 後: 2^32 倍し、大きさから 1 を引いて (0 まで)、ゼロ方向へ丸めた値。符号は変わらない @kani(d3d7_depths_lose_one_step) (kikizake の D3D7.TRI、実機: guest/d3d7range.golden の on/unclipped の line -0.5/0.5/0.5)
#[must_use]
pub fn deepened(z: f32) -> f32 {
    let size = (f64::from(z.abs()) * 4_294_967_296.0 - 1.0).max(0.0);
    chop(size.copysign(f64::from(z)))
}

/// 整数への切り捨て (ゼロ方向)。
///
/// # 契約
/// - 後: 小数部を捨てた整数 @kani(d3d7_truncation_is_the_whole_part)
#[must_use]
pub fn truncate(value: f32) -> Option<i64> {
    let bits = value.to_bits();
    let biased = (bits >> 23) & 0xff;
    let mantissa = i64::from((bits & 0x7f_ffff) | 0x80_0000);
    let magnitude = match biased {
        0..=126 => 0,
        127..=149 => mantissa.checked_shr(150u32.checked_sub(biased)?)?,
        150..=188 => mantissa.checked_shl(biased.checked_sub(150)?)?,
        _ => return None,
    };
    if value.is_sign_negative() { magnitude.checked_neg() } else { Some(magnitude) }
}

/// 整数を単精度にする (最近接の偶数への丸め)。
///
/// # 契約
/// - 後: 最も近い単精度。上下 16 ビットはどちらも正確なので、丸めは最後の足し算の一度だけ @kani(d3d7_whole_numbers_round_once)
pub(super) fn single(value: i64) -> Option<f32> {
    let high = i16::try_from(value >> 16).ok()?;
    let low = u16::try_from(value & 0xffff).ok()?;
    Some(f32::from(high) * 65536.0 + f32::from(low))
}

/// 実機の切り上げ。正の値は 1 − 2^-23 を足して切り捨てるので、2 以上の整数はちょうど一つ大きくなる。
///
/// # 契約
/// - 後: 標本を取る最初の行か列 @kani(d3d7_rows_start_at_or_after_the_edge)
pub(super) fn ceiling(value: f32) -> Option<i64> {
    if value > 0.0 { truncate(value + ALMOST_ONE) } else { truncate(value) }
}

/// 実機の切り下げ。負の値は 1 − 2^-23 を引いて切り捨てるので、-2 以下の整数はちょうど一つ小さくなる。
pub(super) fn floor(value: f32) -> Option<i64> {
    if value < 0.0 { truncate(value - ALMOST_ONE) } else { truncate(value) }
}

/// 語の下 16 ビット (8.8 の色の語は 16 ビットで回る)。
pub(super) const fn low_word(value: i64) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 0 から 255 の値をバイトへ切り捨てる。
pub(super) fn byte(value: f32) -> u8 {
    truncate(value).and_then(|whole| u8::try_from(whole.clamp(0, 255)).ok()).absent(Absent::OutOfRange, 0)
}
