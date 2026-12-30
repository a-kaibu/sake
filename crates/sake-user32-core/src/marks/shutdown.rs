//! 終了を止める理由: ShutdownBlockReasonCreate・ShutdownBlockReasonDestroy。
//!
//! Windows は終了の画面に理由の文字列を出す。sake に終了の画面は無いので、ゲストに見えるのは答えと最後のエラーだけで、
//! それはウィンドウが理由を持つかで決まる (Windows 実機 guest/shutblock.golden、808): 作るのは持っていても TRUE、
//! 除くのは持つときだけ TRUE で、持たなければ FALSE と ERROR_INVALID_PARAMETER。ウィンドウが無ければどちらも FALSE と
//! ERROR_INVALID_WINDOW_HANDLE。TRUE の時は最後のエラーを変えない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::WindowMarks;
use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// 理由の関数の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ウィンドウごとの印。
    pub marks: &'a mut WindowMarks,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 理由の文字列の長さの上限 (終わりの 0 を含む、MAX_STR_BLOCKREASON)。
const REASON_LIMIT: usize = 256;

/// 理由への操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// 作る。
    Create,
    /// 除く。
    Destroy,
}

/// 理由を持つか `held` のときの操作 `action` の答え。`Ok` は TRUE で、その後に理由を持つか。
/// `Err` は FALSE と最後のエラー (何も変えない)。
///
/// # 契約
/// - 拒む: 除く理由が無ければ、FALSE とともに書く最後のエラー
/// - 後: 作れば持つ。除けば持たず、元から持たなければ ERROR_INVALID_PARAMETER @kani(user32_shutdown_reason) @test(shutdown_reasons_follow_the_table) @test(sake::guests shutblock::the_default_host_matches_windows)
const fn answer(held: bool, action: Action) -> Result<bool, WinError> {
    match (held, action) {
        (_, Action::Create) => Ok(true),
        (true, Action::Destroy) => Ok(false),
        (false, Action::Destroy) => Err(WinError::INVALID_PARAMETER),
    }
}

/// ウィンドウ `hwnd` の理由へ操作 `action` をして答える。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウと、[`missing`] の拒むもの
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば [`answer`] の答え @test(shutdown_reasons_follow_the_table) @test(sake::guests shutblock::the_default_host_matches_windows)
fn change(view: &mut View<'_>, hwnd: Hwnd, action: Action) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    if window.thread != view.thread {
        return Err(refused(User32Case::OtherThreadsWindow));
    }
    Ok(match answer(view.marks.shutdown_reason(hwnd), action) {
        Ok(held) => {
            view.marks.set_shutdown_reason(hwnd, held);
            Answer::new(TRUE)
        }
        Err(error) => Answer::fail(error, FALSE),
    })
}

/// `ShutdownBlockReasonCreate`。
///
/// # Errors
///
/// [`change`] の失敗、NULL か空か 256 語以上の理由。読めない理由は access violation。
///
/// # 契約
/// - 後: [`answer`] の答え @test(shutdown_reasons_follow_the_table) @test(sake::guests shutblock::the_default_host_matches_windows)
pub fn shutdown_block_reason_create(mut view: View<'_>, (hwnd, reason): (Hwnd, Va)) -> Result<Answer, Halt> {
    if reason.get() == 0 || view.guest.wide_string(reason, REASON_LIMIT)?.is_none_or(|text| text.is_empty()) {
        return Err(refused(User32Case::UnmeasuredShutdownReason));
    }
    change(&mut view, hwnd, Action::Create)
}

/// `ShutdownBlockReasonDestroy`。
///
/// # Errors
///
/// [`change`] の失敗。
///
/// # 契約
/// - 後: [`answer`] の答え @test(shutdown_reasons_follow_the_table) @test(sake::guests shutblock::the_default_host_matches_windows)
pub fn shutdown_block_reason_destroy(mut view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    change(&mut view, hwnd, Action::Destroy)
}
