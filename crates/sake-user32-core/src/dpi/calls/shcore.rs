//! shcore の `SetProcessDpiAwareness`・`GetProcessDpiAwareness` の処理。意識は user32 の関数と同じ状態を使う。
//!
//! Windows 実機 (guest/shcoredpi.golden) で測った。どちらも HRESULT を返し、成功では最後のエラーを変えず、失敗では対応する Win32 のエラーにする。

use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::process::CURRENT_PROCESS;
use super::{DpiCase, View};
use crate::dpi::context::{Context, Level};

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_ACCESSDENIED。
const E_ACCESSDENIED: u32 = 0x8007_0005;

/// `SetProcessDpiAwareness(PROCESS_DPI_AWARENESS)`。
///
/// # 契約
/// - 後: 0 から 2 でなければ E_INVALIDARG と ERROR_INVALID_PARAMETER、意識が決まっていれば E_ACCESSDENIED と ERROR_ACCESS_DENIED、他は決めて S_OK
///   @test(the_first_awareness_stays) @test(sake::guests shcoredpi::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn set_awareness(mut view: View<'_>, (value,): (Number,)) -> Result<Answer, Halt> {
    let context = match value.0 {
        0 => Context::UNAWARE,
        1 => Context::SYSTEM,
        2 => Context::PER_MONITOR,
        _ => return Ok(Answer::fail(WinError::INVALID_PARAMETER, E_INVALIDARG)),
    };
    if view.process().is_some() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, E_ACCESSDENIED));
    }
    view.choose(context);
    Ok(Answer::new(S_OK))
}

/// `GetProcessDpiAwareness` の借りる状態。
pub struct Report<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 引数がプロセスのハンドルか。
    pub process: bool,
    /// プロセスの意識の段。
    pub level: Level,
}

/// `GetProcessDpiAwareness(プロセス, 受け取り先)`。NULL は呼んだプロセス。
///
/// # 契約
/// - 拒む: NULL と書けない受け取り先 (Windows は落ちる)
/// - 後: プロセスでないハンドルは -1 を書いて最後のエラーを ERROR_INVALID_PARAMETER にして E_INVALIDARG、他は段を書いて S_OK
///   @test(the_first_awareness_stays) @test(sake::guests shcoredpi::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けない受け取り先。
pub fn get_awareness(report: Report<'_>, (process, out): (Handle, Va)) -> Result<Answer, Halt> {
    let Report { mut guest, process: known, level } = report;
    let known = known || matches!(process.0, 0 | CURRENT_PROCESS);
    let value = if known { level.value() } else { u32::MAX };
    refuse_fault(guest.write_words(out, &[value]), DpiCase::UnwritableAwareness)?;
    Ok(if known { Answer::new(S_OK) } else { Answer::fail(WinError::INVALID_PARAMETER, E_INVALIDARG) })
}
