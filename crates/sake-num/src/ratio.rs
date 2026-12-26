//! 比を掛ける計算。

#[cfg(test)]
mod tests;

/// 掛ける比 `num / den`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    /// 分子。
    pub num: i32,
    /// 分母。
    pub den: i32,
}

/// 割れないとき・あふれたときの答え。
const FAILED: i32 = -1;

/// kernel32 の MulDiv の値。
///
/// Windows 実機 (guest/muldiv.golden、19 個の数の全ての組 6859 通り) で測った規則: 符号は三つの数の符号の
/// ビットの排他的論理和 (積が 0 でも `a` か `num` が負なら負の側)。絶対値 (INT_MIN は 2^31) の積に、`den` の絶対値を
/// 符号付きで半分にした値 (INT_MIN なら 0xC0000000) を足して `den` の絶対値で割り、0x7FFFFFFF を超えれば -1。
/// `den` が 0 も -1。INT_MIN を含まない数では、正確な商を 0 から遠い側へ丸めた値と同じ。
///
/// # 契約
/// - 後: 測った規則の `a * num / den` (0 から遠い側へ丸め)。`den` が 0 か、絶対値が 0x7FFFFFFF を超えれば -1 @test(sake-num::ratio tests::rounds_half_away_from_zero_without_int_min) @test(sake::translated_api translated_api::the_muldiv_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 整数はどの値でも (積と商を計算するだけ — 商の範囲は入力に依存する)
#[must_use]
pub fn mul_div(a: i32, Ratio { num, den }: Ratio) -> i32 {
    let divisor = u64::from(den.unsigned_abs());
    let half = u64::from((den.unsigned_abs().cast_signed() >> 1).cast_unsigned());
    let product = u64::from(a.unsigned_abs()).wrapping_mul(u64::from(num.unsigned_abs()));
    let Some(quotient) = product.wrapping_add(half).checked_div(divisor) else {
        return FAILED;
    };
    let Ok(magnitude) = i32::try_from(quotient) else {
        return FAILED;
    };
    if (a ^ num ^ den) < 0 { magnitude.wrapping_neg() } else { magnitude }
}
