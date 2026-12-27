//! タイマ (SetTimer・KillTimer) を user32 の状態に置き、WM_TIMER を作る。決まりは [`sake_user32_core::timers`]。

use kome::{Instant, ThreadId};
use sake_user32_core::timers::{Key, Setting, Taking, Timers, earliest, expired, take};

use sake::win::ticks::interrupt_at_or_after;
use super::{Filter, Hwnd, Message, TickCount, User, WM_TIMER};

impl User {
    /// タイマを置き、置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 後: [`Timers::set`] @test(taking_follows_the_windows_order)
    /// - 変える: self.next_order, self.next_thread_timer, self.timers
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(sake_user32_core::running_out_of_thread_timer_numbers)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Hwnd, u32, Setting, Instant) -> Option<u32>)]
    pub fn set_timer(&mut self, thread: ThreadId, hwnd: Hwnd, id: u32, setting: Setting, now: Instant) -> Option<u32> {
        self.timer_table().set(Key { thread, hwnd: hwnd.0, id }, setting, now)
    }

    /// タイマが時刻 `now` までに出せるようになっていて、`thread` の列がその印をまだ降ろしていないか。外しても列の新しい印は残る。
    ///
    /// # 契約
    /// - 拒む: 列かタイマが無いか、期限の前なら偽
    /// - 後: 印が新しければ真 @test(sake::guests msgwaitex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn leaves_timer_mark(&self, thread: ThreadId, hwnd: u32, id: u32, now: Instant) -> bool {
        let fired = expired(&self.timers, Key { thread, hwnd, id }, now);
        fired.zip(self.queues.get(&thread)).is_some_and(|(fired, queue)| queue.changes().timer(fired))
    }

    /// タイマを外す。あったか。
    ///
    /// # 契約
    /// - 後: [`Timers::kill`] @test(taking_follows_the_windows_order)
    /// - 変える: self.timers
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Hwnd, u32) -> bool)]
    pub fn kill_timer(&mut self, thread: ThreadId, hwnd: Hwnd, id: u32) -> bool {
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
        let caret = super::control::caret::due(self, thread, filter);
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
    /// - 変える: self.timers
    pub fn take_timer(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        let pt = self.desktop.cursor;
        let taking = Taking { thread, remove, now, accepts: |hwnd| filter.accepts(Hwnd(hwnd), WM_TIMER), interrupt: interrupt_at_or_after };
        let due = take(&mut self.timers, &taking)?;
        Some(Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: due.proc_addr, time: TickCount::at(now), pt })
    }
}
