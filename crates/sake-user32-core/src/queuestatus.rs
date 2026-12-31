//! `GetQueueStatus` と、列にあるメッセージの種類。
//!
//! Windows 実機 (guest/queuestat.golden・inputscan.golden) で測った規則:
//! - 上位の語は列に今あるものの種類、下位の語はその種類のうち最後に確かめた後で入ったもので、尋ねた種類の新しい印だけを降ろす。知らない
//!   種類は 0 で ERROR_INVALID_FLAGS。他は最後のエラーを変えない。
//! - 出せるタイマは、取り除かずに見ても上位の語から消え、次の周期が来ればまた現れる (timer.first・unread)。
//! - 描き直しは、見えるウィンドウに更新の領域がある間ずっと上位の語にある。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::{Instant, ThreadId};
use sake_core::end::{Broken, Case};
use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::bits::Pair;
use crate::cases::User32Case;
use crate::changes::{QS_MOUSEMOVE, QS_PAINT, QS_TIMER};
use crate::masks::Mask;
use crate::paints::Paints;
use crate::queue::Queue;
use crate::queued::QueueAsk;
use crate::queue::Queues;
use crate::timers::TimerTable;
use crate::windows::Windows;

/// GetQueueStatus の知っている種類。
const KNOWN: u32 = 0x5DFF;

/// GetQueueStatus の答え: 列にあるもの `waiting` と新しいもの `fresh` のうち、尋ねた種類 `flags`。
///
/// # 契約
/// - 拒む: 知らない種類があれば `None` @kani(user_queue_status_flags)
/// - 後: 上位の語が列にあるもの、下位の語がそのうち新しいもの。どちらも尋ねた種類だけ @kani(user_queue_status_flags)
const fn status(flags: u32, waiting: u32, fresh: u32) -> Option<u32> {
    if flags & !KNOWN != 0 {
        return None;
    }
    Some(Pair { high: Mask(flags).kept(waiting), low: Mask(flags).kept(fresh) }.value())
}

/// 列の種類を数えるのに読むもの。
pub struct Seen<'a, S> {
    /// スレッドの列。
    pub queue: &'a Queue<S>,
    /// タイマ。
    pub timers: &'a TimerTable,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// ウィンドウの描き直し。
    pub paints: &'a Paints,
    /// 列のスレッド。
    pub thread: ThreadId,
    /// 今の時刻。
    pub now: Instant,
}

impl<S> Seen<'_, S> {
    /// 列に今あるものの種類 (QS_*)。
    ///
    /// # 契約
    /// - 後: 列の持つもの ([`Queue::waiting`])、出せるタイマ、更新の領域のある見えるウィンドウの種類 @test(timers_and_updates_are_waiting) @test(sake::guests queuestat::the_default_host_matches_windows)
    #[must_use]
    pub fn waiting(&self) -> u32 {
        let timer = self.timers.iter().any(|timer| timer.thread == self.thread && timer.fires() <= self.now);
        let paint = self.windows.iter().any(|(hwnd, window)| window.thread == self.thread && self.paints.get(*hwnd).is_some_and(|paint| !paint.update.is_empty()) && self.windows.shown(*hwnd));
        self.queue.waiting() | if timer { QS_TIMER } else { 0 } | if paint { QS_PAINT } else { 0 }
    }

    /// 最後に確かめた後で入ったものの種類 (QS_*)。
    ///
    /// # 契約
    /// - 後: 列の立っている印、最後に確かめた後で出せるようになったタイマ、まだ見ていない更新の領域のある見えるウィンドウの種類 @test(timers_and_updates_are_waiting) @test(sake::guests msgwait::the_default_host_matches_windows)
    #[must_use]
    pub fn fresh(&self) -> u32 {
        let changes = self.queue.changes();
        let timer = self.timers.iter().any(|timer| timer.thread == self.thread && timer.fires() <= self.now && changes.timer(timer.fires()));
        let paint = self.windows.iter().any(|(hwnd, window)| window.thread == self.thread && self.paints.get(*hwnd).is_some_and(|paint| paint.update.fresh()) && self.windows.shown(*hwnd));
        changes.pending(u32::MAX) | if timer { QS_TIMER } else { 0 } | if paint { QS_PAINT } else { 0 }
    }
}

/// `thread` の見えるウィンドウの更新の領域を見たとする (描き直しの新しい印を降ろす)。
///
/// # 契約
/// - 後: 見えるウィンドウの更新の領域が新しくない。領域は変えない @test(noticing_clears_only_the_fresh_mark) @test(sake::guests inputstate::the_default_host_matches_windows)
pub fn painted_noticed(windows: &Windows, paints: &mut Paints, thread: ThreadId) {
    for (hwnd, window) in windows {
        if window.thread == thread && windows.shown(*hwnd) && let Some(paint) = paints.get_mut(*hwnd) && paint.update.fresh() {
            paint.update.noticed();
        }
    }
}

/// 処理の関数に貸す状態。
pub struct View<'a, S> {
    /// スレッドごとの列。
    pub queues: &'a mut Queues<S>,
    /// タイマ。
    pub timers: &'a TimerTable,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// ウィンドウの描き直し。
    pub paints: &'a mut Paints,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 今の時刻。
    pub now: Instant,
    /// このスレッドへのマウスの動きをまだ積んでいないか。
    pub awaited: bool,
}

/// `GetQueueStatus` の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Asking {
    /// 列ができたら、期限の来た動きを積む。
    Opened(u32),
    /// 積んだら、尋ねた種類に答える。
    Due(u32),
}

/// `GetQueueStatus`。
///
/// # 契約
/// - 拒む: マウスの動きを尋ねたときにまだ積んでいない動き (動いた直後の印は Windows で測っていない) があるか、列が無ければ止まる
/// - 後: 期限の来た動きを積んでから、尋ねた種類の列の語を返し、その新しい印を降ろす。知らない種類があれば何も降ろさず ERROR_INVALID_FLAGS で 0 @test(an_unknown_kind_is_refused) @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests inputstate::the_default_host_matches_windows)
pub struct GetQueueStatus<S>(PhantomData<S>);

impl<S: 'static> Operation for GetQueueStatus<S> {
    type Args = (Flags,);
    type State<'a> = View<'a, S>;
    type Ask = QueueAsk;
    type Next = Asking;

    fn start(state: View<'_, S>, (flags,): (Flags,)) -> Result<Step<QueueAsk, Asking>, Halt> {
        Ok(Step::Ask(QueueAsk::Open(state.thread), Asking::Opened(flags.0)))
    }

    fn resume(state: View<'_, S>, next: Asking, (): ()) -> Result<Step<QueueAsk, Asking>, Halt> {
        let flags = match next {
            Asking::Opened(flags) => return Ok(Step::Ask(QueueAsk::Overdue, Asking::Due(flags))),
            Asking::Due(flags) => flags,
        };
        if Mask(flags).kept(QS_MOUSEMOVE) != 0 && state.awaited {
            return Err(Halt::Refused(Case::from(User32Case::UnmeasuredQueueStatus)));
        }
        let queue = state.queues.get(&state.thread).ok_or(Halt::Broken(Broken::State("メッセージの列が無い")))?;
        let seen = Seen { queue, timers: state.timers, windows: state.windows, paints: state.paints, thread: state.thread, now: state.now };
        let Some(answer) = status(flags, seen.waiting(), seen.fresh()) else {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_FLAGS, 0)));
        };
        let queue = state.queues.get_mut(&state.thread).ok_or(Halt::Broken(Broken::State("メッセージの列が無い")))?;
        queue.asked(flags, state.now);
        if Mask(flags).kept(QS_PAINT) != 0 {
            painted_noticed(state.windows, state.paints, state.thread);
        }
        Ok(Step::Done(Answer::new(answer)))
    }
}
