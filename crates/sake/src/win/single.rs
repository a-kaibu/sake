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

#[cfg(kani)]
mod proofs;
