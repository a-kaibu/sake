//! タイマ (SetTimer・KillTimer) を user32 の状態に置き、WM_TIMER を作る。決まりは [`sake_user32_core::timers`]。

use kome::{Instant, ThreadId};
use sake_user32_core::timers::{Key, Setting, Taking, Timers, earliest, expired, take};

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::Millis;
use sake::win::ctx::Ctx;
use sake::win::portable::{CodeAt, LongPtr};
use sake::win::ticks::interrupt_at_or_after;
use crate::api::window_or_fail;
use crate::cases::User32Case;
use super::{Filter, Hwnd, Message, TickCount, User, WM_TIMER};

impl User {
    /// タイマを置き、置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 後: [`Timers::set`] @test(taking_follows_the_windows_order)
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(sake_user32_core::running_out_of_thread_timer_numbers)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Hwnd, u64, Setting, Instant) -> Option<u64>)]
    pub fn set_timer(&mut self, thread: ThreadId, hwnd: Hwnd, id: u64, setting: Setting, now: Instant) -> Option<u64> {
        self.timer_table().set(Key { thread, hwnd: hwnd.0, id }, setting, now)
    }

    /// タイマが時刻 `now` までに出せるようになっていて、`thread` の列がその印をまだ降ろしていないか。外しても列の新しい印は残る。
    ///
    /// # 契約
    /// - 拒む: 列かタイマが無いか、期限の前なら偽
    /// - 後: 印が新しければ真 @test(sake::guests msgwaitex::the_default_host_matches_windows)
    pub(super) fn leaves_timer_mark(&self, thread: ThreadId, hwnd: u32, id: u64, now: Instant) -> bool {
        let fired = expired(&self.timers, Key { thread, hwnd, id }, now);
        fired.zip(self.queues.get(&thread)).is_some_and(|(fired, queue)| queue.changes().timer(fired))
    }

    /// タイマを外す。あったか。
    ///
    /// # 契約
    /// - 後: [`Timers::kill`] @test(taking_follows_the_windows_order)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Hwnd, u64) -> bool)]
    pub fn kill_timer(&mut self, thread: ThreadId, hwnd: Hwnd, id: u64) -> bool {
        self.timer_table().kill(Key { thread, hwnd: hwnd.0, id })
    }

    /// タイマの列と番号。
    const fn timer_table(&mut self) -> Timers<'_> {
        Timers { list: &mut self.timers, next_thread: &mut self.next_thread_timer, next_order: &mut self.next_order }
    }

    /// `thread` のタイマとキャレットの点滅のうち `filter` が選ぶもので最も近い期限。
    ///
    /// # 契約
    /// - 拒む: 選び方に合うタイマも点滅も無ければ `None`
    /// - 後: そのスレッドの選び方に合うタイマと点滅の最も近い期限 @test(taking_follows_the_windows_order)
    #[must_use]
    pub fn next_due(&self, thread: ThreadId, filter: Filter) -> Option<Instant> {
        let caret = super::control::pressing::system_due(self, thread, filter);
        let timer = earliest(&self.timers, thread, |hwnd| filter.accepts(Hwnd(hwnd), WM_TIMER));
        match (caret, timer) {
            (Some(caret), Some(timer)) => Some(caret.min(timer)),
            (caret, None) => caret,
            (None, timer) => timer,
        }
    }

    /// `thread` の期限を過ぎた `filter` に合うタイマのうち、期限の後の時計の割り込みが最も早く、同じなら最も後に
    /// 作ったものの WM_TIMER (Windows 実機の guest/timerorder.golden)。`remove` なら次の期限へ進める。
    ///
    /// # 契約
    /// - 拒む: 期限を過ぎた合うタイマが無ければ `None` で何も変えない
    /// - 後: 期限を過ぎた合うタイマのうち、期限の後の割り込みが最も早く、同じなら最も後に作ったものの WM_TIMER。`remove` なら期限を進め、他は見た時刻を覚える @test(taking_follows_the_windows_order) @test(sake::guests timerorder::the_default_host_matches_windows)
    pub fn take_timer(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        let pt = self.desktop.cursor;
        let taking = Taking { thread, remove, now, accepts: |hwnd| filter.accepts(Hwnd(hwnd), WM_TIMER), interrupt: interrupt_at_or_after };
        let due = take(&mut self.timers, &taking)?;
        Some(Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: sake_user32_core::message::signed(due.proc_addr), time: TickCount::at(now), pt })
    }
}

/// 置いたタイマに SetTimer が返す値。
///
/// Windows 実機 (guest/timerzero.golden): ウィンドウのタイマの番号 0 は番号 0 のまま置き (WM_TIMER の wParam は 0)、
/// SetTimer は 1 を返す。他のウィンドウのタイマはその番号、スレッドのタイマは作った番号。
///
/// # 契約
/// - 後: ウィンドウのタイマ (`hwnd` が 0 でない) の番号 0 は 1、他は `id` @test(sake::guests timerzero::the_default_host_matches_windows) @kani(user_timer_reply)
#[must_use]
pub(super) const fn timer_reply(hwnd: u32, id: u64) -> u64 {
    if hwnd != 0 && id == 0 { 1 } else { id }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、またはタイマを覚えられなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければタイマを置いて (同じ番号は置き直して) その番号。ウィンドウのタイマの番号 0 は番号 0 のまま置いて 1 を返す (Windows 実機) @test(sake::guests timerzero::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, LongPtr, Millis, CodeAt)) -> Result<Reply, End>)]
pub(super) fn set_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, elapse, proc_addr): (Hwnd, LongPtr, Millis, CodeAt)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetTimer";
    if hwnd.0 != 0 {
        let window = match window_or_fail(ctx, hwnd.0, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        if window.thread != at.thread {
            return Err(unsupported(API, User32Case::OtherThreadWindowTimer));
        }
    }
    let now = ctx.now();
    let id = ctx.dll_mut().set_timer(at.thread, hwnd, id.0, Setting { millis: elapse.0, proc_addr: proc_addr.at().get() }, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
    let id = timer_reply(hwnd.0, id);
    // UINT_PTR の答え。32 ビットのプログラムの番号は 32 ビットに収まる。
    if ctx.view().is_wide() {
        return Ok(Reply::Return64(id));
    }
    let (low, _) = sake::win::ticks::return_words_64(id);
    Ok(Reply::Return(low))
}

/// 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。タイマがあれば消して TRUE、無ければ最後のエラーを変えずに FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, LongPtr)) -> Result<Reply, End>)]
pub(super) fn kill_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, LongPtr)) -> Result<Reply, End> {
    let at = ctx.at();
    if hwnd.0 != 0
        && let Err(reply) = window_or_fail(ctx, hwnd.0, FALSE)?
    {
        return Ok(reply);
    }
    let now = ctx.now();
    let user = ctx.dll_mut();
    if user.leaves_timer_mark(at.thread, hwnd.0, id.0, now) {
        crate::msg::queue(user, at.thread)?.timer_left();
    }
    // 無いタイマでは FALSE を返し、最後のエラーは変えない (Windows 実機)。
    Ok(Reply::Return(if ctx.dll_mut().kill_timer(at.thread, hwnd, id.0) { TRUE } else { FALSE }))
}
