//! `GetWindowThreadProcessId`: ウィンドウを作ったスレッドとプロセスの番号。
//!
//! Windows 実機の guest/wndthread.golden。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::User32Case;
use crate::stray::{Strays, absent};
use crate::windowstate::ImeThreads;
use crate::windows::Windows;

/// 照会の関数が借りる状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// IME のウィンドウ。
    pub ime: &'a dyn ImeThreads,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// スレッドのプロセスの番号とスレッドの番号を尋ねる。
#[derive(Clone, Copy, Debug)]
pub struct Ids(pub ThreadId);

/// プロセスとスレッドの番号。
#[derive(Clone, Copy, Debug)]
pub struct Numbers {
    /// プロセスの番号。
    pub process: u32,
    /// スレッドの番号。
    pub thread: u32,
}

impl Ask for Ids {
    type Reply = Numbers;
}

/// `GetWindowThreadProcessId`。
///
/// # 契約
/// - 拒む: 開く一覧・シェル・IME のウィンドウの扱わない使い方、書けない受け取り先は止まる
/// - 後: ウィンドウ (IME のウィンドウも) を作ったスレッドの番号を返し、受け取り先が NULL でなければプロセスの番号を書く。最後のエラーは変えない。無いウィンドウは受け取り先に触れず ERROR_INVALID_WINDOW_HANDLE で 0 @test(a_window_answers_its_thread_and_process) @test(sake::guests wndthread::the_default_host_matches_windows)
pub struct GetWindowThreadProcessId;

impl Operation for GetWindowThreadProcessId {
    type Args = (Hwnd, Va);
    type State<'a> = View<'a>;
    type Ask = Ids;
    type Next = Va;

    fn start(state: View<'_>, (hwnd, process): (Hwnd, Va)) -> Result<Step<Ids, Va>, Halt> {
        let owner = state.windows.get(&hwnd).map(|window| window.thread).or_else(|| state.ime.ime_thread(hwnd));
        let Some(thread) = owner else {
            let error = absent(&state.strays, hwnd).map_err(|case: User32Case| Halt::Refused(Case::from(case)))?;
            return Ok(Step::Done(Answer::fail(error, 0)));
        };
        Ok(Step::Ask(Ids(thread), process))
    }

    fn resume(mut state: View<'_>, process: Va, ids: Numbers) -> Result<Step<Ids, Va>, Halt> {
        if process.get() != 0 {
            refuse_fault(state.guest.write_words(process, &[ids.process]), User32Case::UnwritableProcessIdOut)?;
        }
        Ok(Step::Done(Answer::new(ids.thread)))
    }
}
