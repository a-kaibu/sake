//! 利用者のプロキシの設定 (winhttp の `WinHttpGetIEProxyConfigForCurrentUser`)。
//!
//! Windows 実機 (808、guest/netmisc.golden の proxy.*) で測った: 設定を変えていない利用者では自動検出が TRUE、三つの
//! 文字列は NULL で、最後のエラーは 0 になる。NULL の受け取り先は FALSE と ERROR_INVALID_PARAMETER。

use sake_winapi::error::WinError;
use sake_winapi::word::{FALSE, TRUE, Word};
use sake_winapi::guest::Guest;
use sake_winapi::portable::IeProxyOut;
use sake_winapi::step::{Answer, Halt};

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// winhttp の、扱わない使い方。
    WinhttpCase {
        UnwritableConfig = "書けない WINHTTP_CURRENT_USER_IE_PROXY_CONFIG",
    }
}

/// 一つの欄の幅ごとの、構造体の全体: 自動検出の TRUE の後に、三つの NULL の文字列。
fn untouched(width: Word) -> Vec<u8> {
    let size = sake_num::host_len(width.size());
    let mut config = TRUE.to_le_bytes().to_vec();
    config.resize(size.saturating_mul(4), 0);
    config
}

/// `WinHttpGetIEProxyConfigForCurrentUser(受け取り先)`。
///
/// # 契約
/// - 拒む: NULL でなく書けない受け取り先 (Windows で測っていない) は `Refused`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE。他は設定を変えていない利用者の自動検出の TRUE (x64 は後の詰め物も 0) と NULL の三つの番地を書き、最後のエラーを 0 にして TRUE @test(sake::guests netmisc::the_default_host_matches_windows) @test(sake::guests x64sidedlls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn ie_proxy_config(mut guest: Guest<'_>, (config,): (IeProxyOut,)) -> Result<Answer, Halt> {
    let at = config.at();
    if at.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    guest.write(at, &untouched(config.width())).map_err(|_| Halt::Refused(WinhttpCase::UnwritableConfig.into()))?;
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}
