//! 超越関数の試験に使う、f64 との行き来と比べ方。

use super::F80;

/// f64 の値と等しい 80 ビットの値。
///
/// # 契約
/// - 後: `value` と等しい 80 ビットの値 @test(trig_matches_the_host_libm_within_an_ulp)
pub(super) fn of(value: f64) -> F80 {
    F80::from_f64_bits(value.to_bits()).value
}

/// f64 の順序で何個離れているか (同じ符号の有限の値)。
///
/// # 契約
/// - 後: 符号が違えば等しいときだけ 0 で他は最大、同じ符号ならビットの並びの差 @test(trig_matches_the_host_libm_within_an_ulp)
///
/// 篩型で絞らない: ビットの並びの差はビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(f64, f64) -> u64)]
pub(super) fn apart(a: f64, b: f64) -> u64 {
    if a.is_sign_negative() != b.is_sign_negative() {
        return if a == b { 0 } else { u64::MAX };
    }
    a.to_bits().abs_diff(b.to_bits())
}

/// 丸めた結果を、最も近い f64 にした値。
///
/// # 契約
/// - 後: 値を最も近い f64 へ丸めた値 @test(math_matches_the_host_libm_within_an_ulp)
pub(super) fn f64_of(value: super::Rounded) -> f64 {
    f64::from_bits(value.value.to_f64_bits(super::Rounding::Nearest).0)
}
