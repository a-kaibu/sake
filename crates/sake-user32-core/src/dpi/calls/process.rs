//! プロセスの意識を決める関数と、それを読む関数の処理。

use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{DpiCase, View, invalid, refused};
use crate::dpi::context::{Context, Level};
use crate::dpi::metrics::SCREEN_DPI;

/// 現在のプロセスの疑似ハンドル。
pub(super) const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;

/// `SetProcessDpiAwarenessContext(文脈)`。決まっていれば ERROR_ACCESS_DENIED。
///
/// # Errors
///
/// 測っていない値で決めようとした。
pub fn set_process(mut view: View<'_>, (raw,): (Handle,)) -> Result<Answer, Halt> {
    if view.process().is_some() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    let Some(context) = Context::of(raw.0) else {
        return Ok(invalid(FALSE));
    };
    if context.is_inherited() || !matches!(context.dpi(), 0 | SCREEN_DPI) {
        return Err(refused(DpiCase::ProcessContext.into()));
    }
    view.choose(context);
    Ok(Answer::new(TRUE))
}

/// `SetProcessDPIAware()`。決まっていなければ主な画面の DPI を意識する。いつも TRUE。
///
/// # Errors
///
/// 止まらない。
pub const fn set_aware(mut view: View<'_>, (): ()) -> Result<Answer, Halt> {
    if view.process().is_none() {
        view.choose(Context::SYSTEM);
    }
    Ok(Answer::new(TRUE))
}

/// `IsProcessDPIAware()`。呼んだスレッドの意識が非対応でなければ TRUE。
///
/// # Errors
///
/// 止まらない。
pub fn is_aware(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(view.level() != Level::Unaware)))
}

/// `GetSystemDpiForProcess(プロセス)` の借りる状態。
#[derive(Clone, Copy, Debug)]
pub struct Handles {
    /// 引数がプロセスのハンドルか。
    pub process: bool,
}

/// `GetSystemDpiForProcess(プロセス)`。どのプロセスも画面の DPI で、NULL は呼んだプロセス。
///
/// # Errors
///
/// 止まらない。
pub const fn system_dpi_for_process(handles: Handles, (process,): (Handle,)) -> Result<Answer, Halt> {
    let known = handles.process || matches!(process.0, 0 | CURRENT_PROCESS);
    Ok(if known { Answer::new(SCREEN_DPI) } else { invalid(0) })
}

/// `EnableNonClientDpiScaling(ウィンドウ)`。どのウィンドウでも FALSE で、最後のエラーは変えない。
///
/// # Errors
///
/// 止まらない。
pub fn enable_scaling(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let Some(_) = view.window_context(hwnd) else {
        return Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, FALSE));
    };
    Ok(Answer::new(FALSE))
}
