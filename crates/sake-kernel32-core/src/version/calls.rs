//! `GetProductInfo`。製品の種類は、sake が見せる Windows (ワークステーションの Home。`GetVersionEx` の wSuiteMask と
//! wProductType) の PRODUCT_CORE。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// PRODUCT_CORE (Windows の Home)。
pub const PRODUCT_CORE: u32 = 0x65;
/// PRODUCT_UNDEFINED。
const PRODUCT_UNDEFINED: u32 = 0;
/// 尋ねられる一番古い主版 (Windows Vista の 6)。
const OLDEST_MAJOR: u32 = 6;

/// `GetProductInfo`: 版の四つの数を受け、製品の種類を `out` へ書く。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 主版が 6 以上なら [`PRODUCT_CORE`] を書いて TRUE、他は 0 を書いて FALSE。最後のエラーは変えない @test(the_type_follows_the_major_version) @test(sake::guests product::the_default_host_matches_windows) @test(sake::guests x64product::the_default_host_matches_windows)
pub fn get_product_info(mut guest: Guest<'_>, (major, _, _, _, out): (Number, Number, Number, Number, Va)) -> Result<Answer, Halt> {
    let (kind, answer) = if major.0 >= OLDEST_MAJOR { (PRODUCT_CORE, TRUE) } else { (PRODUCT_UNDEFINED, FALSE) };
    guest.write(out, &kind.to_le_bytes())?;
    Ok(Answer::new(answer))
}
