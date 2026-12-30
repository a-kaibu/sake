//! kernel32 の MulDiv。計算は [`mul_div`]。最後のエラーは変えない。

use sake_num::{Ratio, mul_div};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::Reply;
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;

/// MulDiv。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "MulDiv", portable mul_div_api),
];

/// # 契約
/// - 後: [`mul_div`] の値 (最後のエラーは変えない) @test(sake::translated guest::muldiv::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Number, Number)) -> Result<Reply, End>)]
fn mul_div_api(_: &mut Ctx<'_, '_, Kernel32>, (a, b, c): (Number, Number, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(mul_div(a.0.cast_signed(), Ratio { num: b.0.cast_signed(), den: c.0.cast_signed() }).cast_unsigned()))
}
