//! タイマ (SetTimer・KillTimer) と、その期限と WM_TIMER の選び方。

use sake_save::Save;
use core::cmp::Reverse;
use core::num::NonZeroU64;

use kome::{Instant, ThreadId};

use crate::win::ticks::interrupt_at_or_after;
use super::{Filter, Message, TickCount, User, WM_TIMER};

/// タイマの最も短い周期 (USER_TIMER_MINIMUM、ミリ秒)。
pub const TIMER_MINIMUM: u32 = 0x0A;
/// タイマの最も長い周期 (USER_TIMER_MAXIMUM、ミリ秒)。
pub const TIMER_MAXIMUM: u32 = 0x7FFF_FFFF;
/// 最初のスレッドのタイマの番号。
const FIRST_THREAD_TIMER: u32 = 0x7FFF;

/// タイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Timer {
    /// 持ち主のスレッド。
    #[save(1)]
    pub thread: ThreadId,
    /// ウィンドウ (0 ならスレッドのタイマ)。
    #[save(2)]
    pub hwnd: u32,
    /// 番号。
    #[save(3)]
    pub id: u32,
    /// 周期 (ナノ秒)。
    #[save(4)]
    pub period: NonZeroU64,
    /// 次の期限。
    #[save(5)]
    pub due: Instant,
    /// TIMERPROC (0 なら無し)。
    #[save(6)]
    pub proc_addr: u32,
    /// 作った順。同じ時計の割り込みで出せる状態になったタイマは後に作ったものから出る (置き直しても変わらない。
    /// Windows 実機の guest/timerorder.golden)。
    #[save(7)]
    pub order: u64,
    /// 取り除かずに最後に見た時刻 (まだなら `None`)。その後の期限が来るまで、出せるタイマの印は立たない。
    #[save(8)]
    pub looked: Option<Instant>,
}

/// 期限 `due` から周期 `period` の倍数だけ進めた、`now` より後の最も近い時刻 (何周期過ぎても一つだけ)。
///
/// # 契約
/// - 後: `due` から周期の倍数だけ後で、`now` より後の一周期以内 (`now` が期限の前なら期限の一周期後) @kani(user_timer_fires_again)
///
/// 篩型で絞らない: 時刻はどの値でも (端で止まる)
pub(super) fn following(due: Instant, period: NonZeroU64, now: Instant) -> Instant {
    let late = now.nanos().saturating_sub(due.nanos());
    let periods = (late / period).saturating_add(1);
    Instant::from_nanos(due.nanos().saturating_add(periods.saturating_mul(period.get())))
}

impl Timer {
    /// 出せるタイマの印 (QS_TIMER) が次に立つ (もう過ぎていれば立った) 時刻。
    ///
    /// # 契約
    /// - 後: まだ見ていないか期限の前に見たなら期限、期限の後に見たならその後の最初の周期の時刻 @kani(user_timer_fires_again) @test(sake::guests inputscan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (端で止まる)
    #[must_use]
    pub fn fires(&self) -> Instant {
        match self.looked {
            Some(looked) if looked >= self.due => following(self.due, self.period, looked),
            Some(_) | None => self.due,
        }
    }

    /// 期限を、`now` より後になるまで周期の倍数だけ進める。
    ///
    /// # 契約
    /// - 後: 期限を周期の倍数だけ進め、`now` より後の最も近い期限にする (何周期過ぎても一つだけ) @test(taking_follows_the_windows_order)
    /// - 変える: self.due, self.looked
    pub fn restart(&mut self, now: Instant) {
        self.looked = None;
        self.due = following(self.due, self.period, now);
    }
}

impl User {
    /// タイマを置く。同じ持ち主・ウィンドウ・番号のタイマがあれば置き換える。スレッドのタイマで
    /// 番号が既存のどれでもなければ、新しい番号を作る。置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: スレッドのタイマの番号が尽きれば `None`
    /// - 後: 周期を 10 ms から 2^31 - 1 ms に収め、同じ持ち主・ウィンドウ・番号のタイマは作った順を保って周期・期限・TIMERPROC を置き換え、他は新しい作った順の番号で新しく置いて (スレッドのタイマは新しい番号で) その番号を返す。期限は `now` から一周期後 @test(taking_follows_the_windows_order)
    /// - 変える: self.next_order, self.next_thread_timer, self.timers
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(taking_follows_the_windows_order)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u32, u32, u32, u32, Instant) -> Option<u32>)]
    pub fn set_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32, millis: u32, proc_addr: u32, now: Instant) -> Option<u32> {
        let millis = millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM);
        let period = NonZeroU64::new(u64::from(millis).saturating_mul(1_000_000))?;
        let due = Instant::from_nanos(now.nanos().saturating_add(period.get()));
        let existing = self.timers.iter_mut().find(|timer| timer.thread == thread && timer.hwnd == hwnd && timer.id == id && (hwnd != 0 || id != 0));
        if let Some(timer) = existing {
            // 置き直したタイマは列の位置 (作った順) を保つ (Windows 実機の msgq2 の t3)。
            *timer = Timer { period, due, proc_addr, looked: None, ..*timer };
            return Some(id);
        }
        let order = self.next_order;
        self.next_order = order.saturating_add(1);
        let id = if hwnd == 0 {
            let fresh = if self.next_thread_timer == 0 { FIRST_THREAD_TIMER } else { self.next_thread_timer };
            self.next_thread_timer = fresh.checked_sub(1).filter(|next| *next > 0)?;
            fresh
        } else {
            id
        };
        self.timers.push(Timer { thread, hwnd, id, period, due, proc_addr, order, looked: None });
        Some(id)
    }

    /// タイマを外す。あったか。
    ///
    /// # 契約
    /// - 後: その持ち主・ウィンドウ・番号のタイマを外し、あったかを返す @test(taking_follows_the_windows_order)
    /// - 変える: self.timers
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u32, u32) -> bool)]
    pub fn kill_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32) -> bool {
        let before = self.timers.len();
        self.timers.retain(|timer| !(timer.thread == thread && timer.hwnd == hwnd && timer.id == id));
        self.timers.len() != before
    }

    /// `thread` のタイマとキャレットの点滅のうち `filter` が選ぶもので最も近い期限。
    ///
    /// # 契約
    /// - 拒む: 選び方に合うタイマも点滅も無ければ `None`
    /// - 後: そのスレッドの選び方に合うタイマと点滅の最も近い期限 @test(taking_follows_the_windows_order)
    #[must_use]
    pub fn next_due(&self, thread: ThreadId, filter: Filter) -> Option<Instant> {
        // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で比べる。
        let mut next: Option<Instant> = super::control::caret::due(self, thread, filter);
        for timer in &self.timers {
            if timer.thread == thread && filter.accepts(timer.hwnd, WM_TIMER) && next.is_none_or(|next| timer.due < next) {
                next = Some(timer.due);
            }
        }
        next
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
        // 閉包で選ぶ繰り返し (`filter`・`min_by_key`) は Flux が扱えないので、`for` で最初のものの位置を探す。
        // 作った順は一つずつ違うので鍵も一つずつ違い、最も小さい鍵のタイマは一つに決まる。
        let mut first: Option<((u64, Reverse<u64>), usize)> = None;
        for (at, timer) in self.timers.iter().enumerate() {
            if timer.thread == thread && timer.due <= now && filter.accepts(timer.hwnd, WM_TIMER) {
                let candidate = ((interrupt_at_or_after(timer.due), Reverse(timer.order)), at);
                first = Some(match first {
                    Some(best) => best.min(candidate),
                    None => candidate,
                });
            }
        }
        let due = self.timers.get_mut(first?.1)?;
        let message = Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: due.proc_addr, time: TickCount::at(now), pt };
        if remove {
            due.restart(now);
        } else {
            due.looked = Some(now);
        }
        Some(message)
    }
}
