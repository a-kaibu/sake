//! 倍精度の数の読み方と丸め。

use super::*;

/// 大きさ `size` と符号から作る整数。
pub(super) const fn signed(negative: bool, size: u128) -> i128 {
    if negative { 0i128.saturating_sub_unsigned(size) } else { 0i128.saturating_add_unsigned(size) }
}

/// 64 ビットに入る整数 `value` に一番近い倍精度の数。
///
/// # 契約
/// - 後: 上と下の 32 ビットは正確で、丸めるのは足すときの一度だけ @test(sake::guests varnumber::the_default_host_matches_windows)
pub(super) fn double(value: i128) -> f64 {
    let size = value.unsigned_abs();
    let size = f64::from(word(size, 32)) * 4_294_967_296.0 + f64::from(word(size, 0));
    if value < 0 { -size } else { size }
}

/// 倍精度の数 `value` の `by` 倍に、一番近い整数 (真ん中なら偶数)。
///
/// # 契約
/// - 拒む: NaN と無限と、大きさが 2 の 113 乗以上の数は `None`
/// - 後: 掛け算で丸めない @kani(oleaut_real_rounds)
pub(super) fn rounded(value: f64, by: u32) -> Option<i128> {
    let bits = value.to_bits();
    let field = low32(bits >> 52) & 0x7FF;
    let fraction = bits & 0xF_FFFF_FFFF_FFFF;
    let mantissa = if field == 0 { fraction } else { fraction | (1 << 52) };
    let product = u128::from(mantissa).saturating_mul(u128::from(by));
    // 値は product * 2^(field - 1075)。
    let size = match field {
        1136.. => return None,
        1075..=1135 => product << field.saturating_sub(1075),
        975..=1074 => nearest(product, crate::decimal::By(1u128 << 1075u32.saturating_sub(field))),
        0..=974 => 0,
    };
    Some(signed(value.is_sign_negative(), size))
}

/// 倍精度の数 `value` を単精度へ丸める。
///
/// # 契約
/// - 拒む: 答えが無限か NaN なら DISP_E_OVERFLOW
/// - 後: 一番近い単精度の数 (真ん中なら偶数) @test(sake::guests vardec::the_default_host_matches_windows)
pub(super) fn narrow(value: f64) -> Result<f64, Refused> {
    let bits = ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits;
    let single = f64::from(f32::from_bits(sake_cpu::alu::low32(bits)));
    if single.is_finite() { Ok(single) } else { Err(Refused::Overflow) }
}
