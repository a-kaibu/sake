//! 応えないウィンドウの判定 (user32 の `IsHungAppWindow`)。
//!
//! Windows 実機 (guest/hungwin.golden) で測った規則: ウィンドウのスレッドが、列を最後に読んでから 5 秒を過ぎれば TRUE。列に何かが
//! 残るかも、ウィンドウが見えるかも関わらない。
//! - 列を読むのは GetMessageA と PeekMessageA (空でも、取り除かなくても)、WaitMessage と MsgWaitForMultipleObjects の始まりと終わり。
//!   一度も読んでいなければ、列を作ったときから数える。SendMessageA・PostMessageA・DefWindowProcA は数えない。
//! - 列を待っている間 (GetMessageA・WaitMessage・MsgWaitForMultipleObjects) は、何秒でも FALSE。
//! - デスクトップは FALSE (guest/deskinfo.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。他は最後のエラーを変えない。

#[cfg(test)]
mod tests;

use kome::{Instant, ThreadId};
use sake_core::end::Case;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::FALSE;

use super::Read;
use crate::cases::User32Case;
use crate::queue::Queues;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// スレッドが列を最後に読んだ時を知る状態。
pub trait Reads {
    /// `thread` が列を最後に読んだ時 (列が無ければ `None`)。
    fn read(&self, thread: ThreadId) -> Option<Read>;
}

impl<S> Reads for Queues<S> {
    fn read(&self, thread: ThreadId) -> Option<Read> {
        self.get(&thread).map(|queue| queue.read)
    }
}

/// IsHungAppWindow の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// スレッドが列を読んだ時。
    pub reads: &'a dyn Reads,
    /// 今の時刻。
    pub now: Instant,
}

/// `IsHungAppWindow`。
///
/// # Errors
///
/// 境界を出ずに答える PeekMessageA の後で最後に読んだ時が分からないときと、ウィンドウのスレッドの列が無いとき。
///
/// # 契約
/// - 後: ウィンドウのスレッドが応えないか ([`Read::hung`])。デスクトップは FALSE。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_thread_hangs_after_five_quiet_seconds) @test(sake::guests hungwin::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
pub fn is_hung_app_window(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if hwnd == view.desktop {
        return Ok(Answer::new(FALSE));
    }
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    let read = view.reads.read(window.thread).ok_or(Halt::Broken(sake_core::end::Broken::State("ウィンドウのスレッドの列が無い")))?;
    let hung = read.hung(view.now).ok_or_else(|| Halt::Refused(Case::from(User32Case::HungAfterQuietPeeks)))?;
    Ok(Answer::new(u32::from(hung)))
}
