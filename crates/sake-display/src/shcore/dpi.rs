//! 画面の DPI (shcore の `GetDpiForMonitor`)。DPI を意識しないプロセス (印の無い実行ファイル) には、画面の倍率に依らず 96 に見える。
//! Windows 実機 (808、guest/deskname.golden の dpi.*) で測った。画面なら最後のエラーは変えない。画面でない値は最後のエラーを ERROR_INVALID_HANDLE にする (guest/deskname.golden の dpi.bad.error と guest/x64sidedlls.golden の dpi.null)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Hmonitor, ValueType};
use crate::shcore::cases::ShcoreCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::shcore::Shcore;
use sake_user32::monitors::PRIMARY;

/// 画面の DPI の関数。
pub static APIS: [Api; 1] = [
    api!(Shcore, "GetDpiForMonitor", portable get_dpi_for_monitor),
];

/// MDT_EFFECTIVE_DPI。
const EFFECTIVE: u32 = 0;
/// DPI を意識しないプロセスから見た DPI (横と縦)。
const UNAWARE: [u32; 2] = [96, 96];
/// S_OK。
const S_OK: u32 = 0;
/// 画面でない値の答え (HRESULT_FROM_WIN32(ERROR_INVALID_HANDLE))。
const E_HANDLE: u32 = 0x8007_0006;

/// 画面 `monitor` の横と縦の DPI。
///
/// # 契約
/// - 拒む: 画面でない値は E_HANDLE の `Err`
/// - 後: 画面なら DPI を知らないプロセスの横と縦の 96 @kani(dpi_of_monitors)
const fn of_monitor(monitor: u32) -> Result<[u32; 2], u32> {
    if monitor == PRIMARY { Ok(UNAWARE) } else { Err(E_HANDLE) }
}

/// `GetDpiForMonitor(画面, 種類, 横, 縦)`。
///
/// # 契約
/// - 拒む: 0 でない種類 (Windows で測っていない)、書けない受け取り先は `Unsupported`
/// - 後: 画面でない値は何も書かずに最後のエラーを ERROR_INVALID_HANDLE にして E_HANDLE、画面なら横と縦に 96 を書いて S_OK @test(sake::guests deskname::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shcore>, (Hmonitor, ValueType, Va, Va)) -> Result<Reply, End>)]
fn get_dpi_for_monitor(ctx: &mut Ctx<'_, '_, Shcore>, (monitor, kind, x, y): (Hmonitor, ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetDpiForMonitor";
    if kind.0 != EFFECTIVE {
        return Err(unsupported(API, ShcoreCase::OtherDpiType));
    }
    let both = match of_monitor(monitor.0) {
        Ok(both) => both,
        Err(error) => return ctx.fail(WinError::INVALID_HANDLE, error),
    };
    for (out, dpi) in [x, y].into_iter().zip(both) {
        abi::write_u32(ctx.process(), ctx.env(), out, dpi).or_unsupported(API, ShcoreCase::UnwritableReceiver)?;
    }
    Ok(Reply::Return(S_OK))
}

#[cfg(kani)]
mod proofs;
