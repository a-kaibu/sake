//! kernel32 の MulDiv。
//!
//! Windows 実機 (guest/muldiv.golden、19 個の数の全ての組 6859 通り) で測った規則: 符号は a・b・c の符号の
//! ビットの排他的論理和 (積が 0 でも a か b が負なら負の側)。絶対値 (INT_MIN は 2^31) の積に、c の絶対値を
//! 符号付きで半分にした値 (INT_MIN なら 0xC0000000) を足して c の絶対値で割り、0x7FFFFFFF を超えれば -1。
//! c が 0 も -1。最後のエラーは変えない。INT_MIN を含まない数では、正確な商を 0 から遠い側へ丸めた値と同じ。

pub use sake_raster::gdi::map::Ratio;
use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::win::args::Number;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// MulDiv。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "MulDiv", mul_div_api),
];

/// 割れないとき・あふれたときの答え。
const FAILED: i32 = -1;

/// MulDiv の値。
///
/// # 契約
/// - 後: 測った規則の `a * num / den` (0 から遠い側へ丸め)。den が 0 か、絶対値が 0x7FFFFFFF を超えれば -1 @test(the_muldiv_scenario_translated_matches_windows) @test(sake::muldiv muldiv::rounds_half_away_from_zero_without_int_min)
#[must_use]
///
/// 篩型で絞らない: 整数はどの値でも (積と商を計算するだけ — 商の範囲は入力に依存する)
pub fn mul_div(a: i32, Ratio { num: b, den: c }: Ratio) -> i32 {
    let divisor = u64::from(c.unsigned_abs());
    let half = u64::from((c.unsigned_abs().cast_signed() >> 1).cast_unsigned());
    let product = u64::from(a.unsigned_abs()).wrapping_mul(u64::from(b.unsigned_abs()));
    let Some(quotient) = product.wrapping_add(half).checked_div(divisor) else {
        return FAILED;
    };
    let Ok(magnitude) = i32::try_from(quotient) else {
        return FAILED;
    };
    if (a ^ b ^ c) < 0 { magnitude.wrapping_neg() } else { magnitude }
}

/// # 契約
/// - 拒む: なし
/// - 後: [`mul_div`] の値 (最後のエラーは変えない) @test(the_muldiv_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Number, Number)) -> Result<Reply, End>)]
fn mul_div_api(_: &mut Ctx<'_, '_, Kernel32>, (a, b, c): (Number, Number, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(mul_div(a.0.cast_signed(), Ratio { num: b.0.cast_signed(), den: c.0.cast_signed() }).cast_unsigned()))
}
