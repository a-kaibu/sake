//! 画面の DPI (shcore の `GetDpiForMonitor`)。
//!
//! DPI を意識しないプロセス (印の無い実行ファイル) には、画面の倍率に依らず 96 に見える。
//! Windows 実機 (808、guest/deskname.golden の dpi.*) で測った。画面なら最後のエラーは変えない。画面でない値は最後のエラーを
//! ERROR_INVALID_HANDLE にする (guest/deskname.golden の dpi.bad.error と guest/x64sidedlls.golden の dpi.null)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{Hmonitor, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::PRIMARY;

sake_core::cases! {
    /// shcore の、扱わない使い方。
    ShcoreCase {
        OtherDpiType = "MDT_EFFECTIVE_DPI (0) の他の種類の GetDpiForMonitor",
        UnwritableReceiver = "書けない受け取り先",
    }
}

/// MDT_EFFECTIVE_DPI。
const EFFECTIVE: u32 = 0;
/// DPI を意識しないプロセスから見た DPI。
const UNAWARE: u32 = 96;
/// S_OK。
const S_OK: u32 = 0;
/// DPI 96 の画面の拡大率 (百分率)。
const SCALE: u32 = 100;
/// 画面でない値の答え (HRESULT_FROM_WIN32(ERROR_INVALID_HANDLE))。
const E_HANDLE: u32 = 0x8007_0006;

/// 画面 `monitor` の DPI (横も縦も同じ)。
///
/// # 契約
/// - 拒む: 画面でない値は E_HANDLE の `Err` @kani(dpi_of_monitors)
/// - 後: 画面なら DPI を知らないプロセスの 96 @kani(dpi_of_monitors)
const fn of_monitor(monitor: Hmonitor) -> Result<u32, u32> {
    if monitor.0 == PRIMARY { Ok(UNAWARE) } else { Err(E_HANDLE) }
}

/// `GetDpiForMonitor(画面, 種類, 横, 縦)`。
///
/// # 契約
/// - 拒む: 0 でない種類 (Windows で測っていない)、書けない受け取り先
/// - 後: 画面でない値は何も書かずに最後のエラーを ERROR_INVALID_HANDLE にして E_HANDLE、画面なら横と縦に 96 を書いて S_OK @test(only_the_monitor_has_a_scale) @test(sake::guests deskname::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_dpi_for_monitor(mut guest: Guest<'_>, (monitor, kind, x, y): (Hmonitor, ValueType, Va, Va)) -> Result<Answer, Halt> {
    if kind.0 != EFFECTIVE {
        return Err(Halt::Refused(ShcoreCase::OtherDpiType.into()));
    }
    let dpi = match of_monitor(monitor) {
        Ok(dpi) => dpi,
        Err(error) => return Ok(Answer::fail(WinError::INVALID_HANDLE, error)),
    };
    for out in [x, y] {
        refuse_fault(guest.write_words(out, &[dpi]), ShcoreCase::UnwritableReceiver)?;
    }
    Ok(Answer::new(S_OK))
}

/// `GetScaleFactorForMonitor(画面, 受け取り先)`。CI の Windows の画面は倍率 100% で、画面でない値にも 100 を答える。
///
/// # 契約
/// - 拒む: NULL と書けない受け取り先 (Windows は落ちる)
/// - 後: 100 を書いて S_OK。最後のエラーは画面なら ERROR_FILE_NOT_FOUND、他は ERROR_INVALID_HANDLE @test(every_monitor_has_a_factor) @test(sake::guests shcoredpi::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_scale_factor_for_monitor(mut guest: Guest<'_>, (monitor, out): (Hmonitor, Va)) -> Result<Answer, Halt> {
    refuse_fault(guest.write_words(out, &[SCALE]), ShcoreCase::UnwritableReceiver)?;
    let error = if of_monitor(monitor).is_ok() { WinError::FILE_NOT_FOUND } else { WinError::INVALID_HANDLE };
    Ok(Answer::fail(error, S_OK))
}
