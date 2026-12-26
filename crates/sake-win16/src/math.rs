//! 16 ビットの API の計算。

#[cfg(test)]
mod tests;

use core::num::TryFromIntError;

/// 溢れと 0 で割るときの MulDiv の答え。
const OVERFLOW: i16 = i16::MIN;

/// 掛ける数と割る数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    /// 掛ける数。
    pub numerator: i16,
    /// 割る数。
    pub denominator: i16,
}

/// `number` × `numerator` ÷ `denominator` を、0 から遠い方へ四捨五入した値 (16 ビットの MulDiv)。
///
/// # 契約
/// - 後: `denominator` が 0 か、値が 16 ビットに収まらなければ -32768 (実機未確認) @test(a_product_is_divided_and_rounded)
///
/// 篩型で絞らない: 値はどれでも (広い整数で計算する)
#[must_use]
pub fn mul_div(number: i16, Ratio { numerator, denominator }: Ratio) -> i16 {
    let product = i64::from(number).saturating_mul(i64::from(numerator));
    let divisor = i64::from(denominator);
    let half = divisor.saturating_abs() / 2;
    let rounded = if product < 0 { product.saturating_sub(half) } else { product.saturating_add(half) };
    let Some(quotient) = rounded.checked_div(divisor) else { return OVERFLOW };
    match i16::try_from(quotient) {
        Ok(quotient) => quotient,
        Err(TryFromIntError { .. }) => OVERFLOW,
    }
}
