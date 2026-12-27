//! タイマの関数に状態を貸し、WM_TIMER を作る。処理と決まりは [`sake_user32_core::timers`]。

use kome::{Instant, ThreadId};
use sake_user32_core::timers::calls::Timing;
use sake_user32_core::timers::{Taking, earliest};

use sake::win::ctx::Ctx;
use sake::win::ticks::interrupt_at_or_after;
use crate::imewnd::Known;
use crate::seq::Step;
use super::{Filter, Hwnd, Message, TickCount, User, WM_TIMER};

impl User {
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
        let due = self.timers.take(&taking)?;
        Some(Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: sake_user32_core::message::signed(due.proc_addr), time: TickCount::at(now), pt })
    }
}

/// SetTimer と KillTimer の借りる状態。
pub(super) fn timing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Timing<'a, Step, Known<'a>> {
    let (thread, now, wide) = (ctx.thread(), ctx.now(), ctx.view().is_wide());
    let user = ctx.dll_mut();
    Timing { timers: &mut user.timers, windows: &user.windows, handles: Known { ime: &user.ime_windows, inherited: &user.inherited }, queue: user.queues.get_mut(&thread), thread, now, wide }
}
