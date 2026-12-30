//! kernel32 の MulDiv。計算は [`mul_div`]。最後のエラーは変えない。

use sake_num::{Ratio, mul_div};
use sake_winapi::args::Number;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

/// `MulDiv(a, b, c)`。
///
/// # 契約
/// - 後: [`mul_div`] の答え @test(sake::guests muldiv::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn mul_div_api(_: Guest<'_>, (a, b, c): (Number, Number, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(mul_div(a.0.cast_signed(), Ratio { num: b.0.cast_signed(), den: c.0.cast_signed() }).cast_unsigned()))
}
