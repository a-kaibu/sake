//! SetTimer と KillTimer の処理。
//!
//! Windows 実機 (guest/timerzero.golden・msgwaitex.golden) で測った規則。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。
//! 無いタイマの KillTimer は 0 で、最後のエラーを変えない。

#[cfg(test)]
mod tests;

use kome::{Instant, ThreadId};
use sake_core::end::Case;
use sake_winapi::args::{Hwnd, Millis};
use sake_winapi::portable::{CodeAt, LongPtr};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Key, Setting, TimerTable, expired};
use crate::cases::User32Case;
use crate::queue::Queue;
use crate::stray::{Handles, absent};
use crate::windows::Windows;

/// タイマの関数の借りる状態。
pub struct Timing<'a, S, H> {
    /// タイマ。
    pub timers: &'a mut TimerTable,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub handles: H,
    /// 呼んだスレッドのメッセージの列 (まだ無ければ `None`)。
    pub queue: Option<&'a mut Queue<S>>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 今の時刻。
    pub now: Instant,
    /// 64 ビットの呼び出しか (UINT_PTR の答えの幅)。
    pub wide: bool,
}

/// 扱わない使い方で止める。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 置いたタイマに SetTimer が返す値。
///
/// Windows 実機 (guest/timerzero.golden): ウィンドウのタイマの番号 0 は番号 0 のまま置き (WM_TIMER の wParam は 0)、
/// SetTimer は 1 を返す。他のウィンドウのタイマはその番号、スレッドのタイマは作った番号。
///
/// # 契約
/// - 後: ウィンドウのタイマ (`hwnd` が 0 でない) の番号 0 は 1、他は `id` @test(sake::guests timerzero::the_default_host_matches_windows) @kani(user_timer_reply)
#[must_use]
pub(super) const fn timer_reply(hwnd: Hwnd, id: u64) -> u64 {
    if hwnd.0 != 0 && id == 0 { 1 } else { id }
}

/// `SetTimer(hwnd, id, elapse, proc)`。
///
/// # Errors
///
/// 別のスレッドのウィンドウと、[`absent`] の拒むハンドルは扱わない。タイマを覚えられなければ資源の上限。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`absent`] の拒むハンドル、またはタイマを覚えられない
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。そうでなければタイマを置いて (同じ番号は置き直して) [`timer_reply`] の値 @test(set_and_kill_agree_with_the_table) @test(sake::guests timerzero::the_default_host_matches_windows)
pub fn set_timer<S, H: Handles>(state: Timing<'_, S, H>, (hwnd, id, elapse, proc_addr): (Hwnd, LongPtr, Millis, CodeAt)) -> Result<Answer, Halt> {
    if hwnd.0 != 0 {
        let Some(window) = state.windows.get(&hwnd) else {
            return Ok(Answer::fail(absent(&state.handles, hwnd).map_err(refused)?, 0));
        };
        if window.thread != state.thread {
            return Err(refused(User32Case::OtherThreadWindowTimer));
        }
    }
    let key = Key { thread: state.thread, hwnd: hwnd.0, id: id.0 };
    let setting = Setting { millis: elapse.0, proc_addr: proc_addr.at().get() };
    let placed = state.timers.set(key, setting, state.now).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
    let answer = timer_reply(hwnd, placed);
    // 32 ビットのプログラムの番号は 32 ビットに収まる。
    let [a, b, c, d, ..] = answer.to_le_bytes();
    Ok(if state.wide { Answer::wide(None, answer) } else { Answer::new(u32::from_le_bytes([a, b, c, d])) })
}

/// `KillTimer(hwnd, id)`。
///
/// # Errors
///
/// [`absent`] の拒むハンドルは扱わない。
///
/// # 契約
/// - 拒む: [`absent`] の拒むハンドル
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。タイマがあれば外して TRUE、無ければ最後のエラーを変えずに FALSE。出せるようになっていた印の新しさは列に残る @test(set_and_kill_agree_with_the_table) @test(sake::guests msgwaitex::the_default_host_matches_windows)
pub fn kill_timer<S, H: Handles>(state: Timing<'_, S, H>, (hwnd, id): (Hwnd, LongPtr)) -> Result<Answer, Halt> {
    if hwnd.0 != 0 && !state.windows.contains_key(&hwnd) {
        return Ok(Answer::fail(absent(&state.handles, hwnd).map_err(refused)?, FALSE));
    }
    let key = Key { thread: state.thread, hwnd: hwnd.0, id: id.0 };
    if let (Some(queue), Some(fired)) = (state.queue, expired(state.timers, key, state.now))
        && queue.changes().timer(fired)
    {
        queue.timer_left();
    }
    Ok(Answer::new(if state.timers.kill(key) { TRUE } else { FALSE }))
}
