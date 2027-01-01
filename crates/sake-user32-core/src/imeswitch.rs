//! WINNLSEnableIME: スレッドの IME の入り切り。
//!
//! 1252 の Windows (CI、guest/winnls.golden) の WINNLSEnableIME は、いつも FALSE と ERROR_CALL_NOT_IMPLEMENTED で何も送らない。
//!
//! 日本語版 Windows (808、guest/winnls.ja-golden・imewnd.ja-golden) の規則: スレッドの IME は初め入っている。WINNLSEnableIME は前の状態を
//! 返す。状態が変わらなければ何も送らず、最後のエラーも変えない。変わるなら、引数のウィンドウ (フォーカスが無くても。NULL ならフォーカスの
//! あるウィンドウ) へ WM_IME_SETCONTEXT を 0・1 の順に送り、最後のエラーは 0 になる。無いウィンドウと、フォーカスの無いスレッドの NULL は、
//! 状態だけを変えて最後のエラーを 0 にする。ウィンドウの無いスレッドの NULL は、最後のエラーも変えない。切ったままでも、フォーカスの
//! 移りは入っているときと同じ WM_IME_SETCONTEXT を送る。フォーカスを得たことの無いプロセスで初めて送ったときだけ、最後のエラーは
//! ERROR_INVALID_HANDLE で終わる。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Bool32, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::FALSE;

use crate::cases::User32Case;
use crate::stray::{Strays, absent};
use crate::switches::Switches;
use crate::windows::Windows;

/// WINNLSEnableIME の引数のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// NULL。
    Null,
    /// 無いウィンドウ。
    Missing,
    /// 呼んだスレッドのウィンドウ。
    Own(Hwnd),
    /// 他のスレッドのウィンドウ。
    Foreign,
}

/// 状態の変わる WINNLSEnableIME がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// ウィンドウへ WM_IME_SETCONTEXT を 0・1 の順に送る。
    Announce(Hwnd),
    /// 何も送らず、最後のエラーを 0 にする。
    Silent,
    /// 何も送らず、最後のエラーも変えない。
    Untouched,
}

/// 引数のウィンドウ `named` で状態を変えるときにすること。`focus` はスレッドのフォーカスのあるウィンドウ、`windows` はスレッドに
/// ウィンドウがあるか。
///
/// # 契約
/// - 拒む: 他のスレッドのウィンドウと、ウィンドウの無いスレッドの無いウィンドウなら、その場合 @kani(user_ime_switch)
/// - 後: 指したウィンドウか、NULL ならフォーカスのあるウィンドウへ送る。無いウィンドウと、フォーカスの無いスレッドの NULL は送らない @kani(user_ime_switch) @test(only_a_change_announces) @test(sake::guests japan::imewnd::the_japanese_host_matches_windows)
pub const fn switch(named: Named, focus: Option<Hwnd>, windows: bool) -> Result<Switch, User32Case> {
    match (named, focus) {
        (Named::Own(window), _) | (Named::Null, Some(window)) => Ok(Switch::Announce(window)),
        (Named::Null, None) if !windows => Ok(Switch::Untouched),
        (Named::Missing, _) if !windows => Err(User32Case::ImeWindowlessThread),
        (Named::Null | Named::Missing, _) => Ok(Switch::Silent),
        (Named::Foreign, _) => Err(User32Case::ImeOtherThreadsWindow),
    }
}

/// WINNLSEnableIME の状態。
pub struct Enabling<'a> {
    /// 既定の ANSI コードページ。
    pub page: CodePage,
    /// スレッドごとの IME の入り切り。
    pub ime: &'a mut Switches,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// スレッドのフォーカスのあるウィンドウ。
    pub focus: Option<Hwnd>,
    /// このスレッドに WM_IME_SETCONTEXT を送ったことがあるか。
    pub started: bool,
    /// どれかのスレッドに送ったことがあるか。
    pub announced: bool,
}

/// DLL が送る知らせ: `target` へ WM_IME_SETCONTEXT を 0・1 の順に送り、`was` を返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Announce {
    /// 送るウィンドウ。
    pub target: Hwnd,
    /// 返す値 (前の状態)。
    pub was: u32,
    /// プロセスで初めての知らせで、最後のエラーが ERROR_INVALID_HANDLE で終わるか。
    pub first: bool,
}

impl Ask for Announce {
    type Reply = ();
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `WINNLSEnableIME(ウィンドウ, 入れるか)`。
///
/// # 契約
/// - 拒む: 状態が変わるときに [`switch`] の拒む形、既定の IME のウィンドウ、このスレッドで初めて送るのに他のスレッドが受けたことのあるとき
/// - 後: 1252 なら FALSE と ERROR_CALL_NOT_IMPLEMENTED。932 なら前の状態 (初めは TRUE)。このモジュールの頭の規則 @test(only_a_change_announces) @test(sake::guests winnls::the_default_host_matches_windows) @test(sake::guests japan::winnls::the_japanese_host_matches_windows)
/// - 順序: 状態を変えてからメッセージを送る
pub struct EnableIme;

impl Operation for EnableIme {
    type Args = (Hwnd, Bool32);
    type State<'a> = Enabling<'a>;
    type Ask = Announce;
    type Next = u32;

    fn start(view: Enabling<'_>, (hwnd, enable): Self::Args) -> Result<Step<Announce, u32>, Halt> {
        match view.page {
            CodePage::Western => return Ok(Step::Done(Answer::fail(WinError::CALL_NOT_IMPLEMENTED, FALSE))),
            CodePage::Japanese => {}
        }
        let was = view.ime.is_on(view.thread);
        let on = enable.0 != 0;
        let was_value = u32::from(was);
        if was == on {
            return Ok(Step::Done(Answer::new(was_value)));
        }
        absent(&view.strays, hwnd).map_err(refused)?;
        let named = match (hwnd.0, view.windows.get(&hwnd).map(|window| window.thread == view.thread)) {
            (0, _) => Named::Null,
            (_, None) => Named::Missing,
            (_, Some(true)) => Named::Own(hwnd),
            (_, Some(false)) => Named::Foreign,
        };
        let windows = view.windows.values().any(|window| window.thread == view.thread);
        let form = switch(named, view.focus, windows).map_err(refused)?;
        if matches!(form, Switch::Announce(_)) && view.announced && !view.started {
            return Err(refused(User32Case::ImeFirstOnThread));
        }
        view.ime.set(view.thread, on);
        Ok(match form {
            Switch::Announce(target) => Step::Ask(Announce { target, was: was_value, first: !view.announced }, was_value),
            Switch::Silent => Step::Done(Answer::fail(WinError::SUCCESS, was_value)),
            Switch::Untouched => Step::Done(Answer::new(was_value)),
        })
    }

    fn resume(_: Enabling<'_>, was: u32, (): ()) -> Result<Step<Announce, u32>, Halt> {
        Ok(Step::Done(Answer::new(was)))
    }
}
