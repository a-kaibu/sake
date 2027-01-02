//! パッケージの名前の関数 (GetCurrentPackageId・GetCurrentPackageFullName)。
//!
//! Windows 実機 (guest/region.golden): パッケージに入っていないプロセスは APPMODEL_ERROR_NO_PACKAGE を返し、長さの
//! 番地が NULL なら ERROR_INVALID_PARAMETER。長さと入れ物は書かず、最後のエラーは変えない。

use sake_winapi::args::Number;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::guest::Va;

#[cfg(test)]
mod tests;

/// APPMODEL_ERROR_NO_PACKAGE。
const NO_PACKAGE: u32 = 15_700;
/// ERROR_INVALID_PARAMETER。
const INVALID_PARAMETER: u32 = 87;

/// `GetCurrentPackageId(長さ, 入れ物)` と `GetCurrentPackageFullName(長さ, 名前)`。
///
/// # 契約
/// - 後: 長さの番地が NULL なら 87、他は 15700 @test(a_desktop_process_has_no_package) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 無い。
pub const fn current_package((): (), (length, _): (Va, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(if length.get() == 0 { INVALID_PARAMETER } else { NO_PACKAGE }))
}
