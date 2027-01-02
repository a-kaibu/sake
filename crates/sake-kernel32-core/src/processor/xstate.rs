//! CPU の拡張の状態 (kernel32 の `GetEnabledXStateFeatures`)。
//!
//! sake の CPU は XSAVE の命令を持たないので、OS が保つ状態は x87 と SSE だけ (guest/sysq.golden の xstate)。

#[cfg(test)]
mod tests;

use sake_winapi::step::{Answer, Halt};

/// XSTATE_MASK_LEGACY_FLOATING_POINT | XSTATE_MASK_LEGACY_SSE。
const LEGACY: u64 = 3;

/// `GetEnabledXStateFeatures()`。
///
/// # Errors
///
/// 止まらない。
///
/// # 契約
/// - 後: x87 と SSE の印を 64 ビットで返し、最後のエラーを変えない @test(only_the_legacy_state_is_enabled) @test(sake::guests sysq::the_default_host_matches_windows)
pub const fn get_enabled_xstate_features((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, LEGACY))
}
