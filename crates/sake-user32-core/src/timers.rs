//! タイマ (SetTimer・KillTimer) の置き方と、期限・出る順の決まり。
//!
//! 時計の割り込みの番号と、選び方に合うかは呼ぶ側が渡す。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::cmp::Reverse;
use core::num::NonZeroU64;

use kome::{Instant, ThreadId};
use sake_save::Save;

/// タイマの最も短い周期 (USER_TIMER_MINIMUM、ミリ秒)。
pub const TIMER_MINIMUM: u32 = 0x0A;
/// タイマの最も長い周期 (USER_TIMER_MAXIMUM、ミリ秒)。
pub const TIMER_MAXIMUM: u32 = 0x7FFF_FFFF;
/// 最初のスレッドのタイマの番号。
pub const FIRST_THREAD_TIMER: u32 = 0x7FFF;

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
#[must_use]
pub fn following(due: Instant, period: NonZeroU64, now: Instant) -> Instant {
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
    /// - 後: 期限を周期の倍数だけ進め、`now` より後の最も近い期限にする (何周期過ぎても一つだけ) @test(timers_agree_with_a_model)
    /// - 変える: self.due, self.looked
    pub fn restart(&mut self, now: Instant) {
        self.looked = None;
        self.due = following(self.due, self.period, now);
    }
}

/// タイマを一つに定める組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// 持ち主のスレッド。
    pub thread: ThreadId,
    /// ウィンドウ (0 ならスレッドのタイマ)。
    pub hwnd: u32,
    /// 番号。
    pub id: u32,
}

impl Timer {
    /// `key` のタイマか。
    fn is(&self, key: Key) -> bool {
        self.thread == key.thread && self.hwnd == key.hwnd && self.id == key.id
    }
}

/// SetTimer に渡す中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// 周期 (ミリ秒。範囲の外は端に収める)。
    pub millis: u32,
    /// TIMERPROC (0 なら無し)。
    pub proc_addr: u32,
}

/// タイマの列と、次に配る番号。
pub struct Timers<'a> {
    /// 置いてあるタイマ。
    pub list: &'a mut Vec<Timer>,
    /// 次に配るスレッドのタイマの番号 (0 ならまだ配っていない)。
    pub next_thread: &'a mut u32,
    /// 次の作った順の番号。
    pub next_order: &'a mut u64,
}

impl Timers<'_> {
    /// タイマを置く。同じ持ち主・ウィンドウ・番号のタイマがあれば置き換える。スレッドのタイマで
    /// 番号が既存のどれでもなければ、新しい番号を作る。置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: スレッドのタイマの番号が尽きれば `None`
    /// - 後: 周期を 10 ms から 2^31 - 1 ms に収め、同じ持ち主・ウィンドウ・番号のタイマは作った順を保って周期・期限・TIMERPROC を置き換え、他は新しい作った順の番号で新しく置いて (スレッドのタイマは新しい番号で) その番号を返す。期限は `now` から一周期後 @test(timers_agree_with_a_model)
    /// - 変える: self.next_order, self.next_thread, self.list
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(running_out_of_thread_timer_numbers)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn set(&mut self, key: Key, setting: Setting, now: Instant) -> Option<u32> {
        let Key { thread, hwnd, id } = key;
        let Setting { millis, proc_addr } = setting;
        let millis = millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM);
        let period = NonZeroU64::new(u64::from(millis).saturating_mul(1_000_000))?;
        let due = Instant::from_nanos(now.nanos().saturating_add(period.get()));
        let existing = self.list.iter_mut().find(|timer| timer.is(key) && (hwnd != 0 || id != 0));
        if let Some(timer) = existing {
            // 置き直したタイマは列の位置 (作った順) を保つ (Windows 実機の msgq2 の t3)。
            *timer = Timer { period, due, proc_addr, looked: None, ..*timer };
            return Some(id);
        }
        let order = *self.next_order;
        *self.next_order = order.saturating_add(1);
        let id = if hwnd == 0 {
            let fresh = if *self.next_thread == 0 { FIRST_THREAD_TIMER } else { *self.next_thread };
            *self.next_thread = fresh.checked_sub(1).filter(|next| *next > 0)?;
            fresh
        } else {
            id
        };
        self.list.push(Timer { thread, hwnd, id, period, due, proc_addr, order, looked: None });
        Some(id)
    }

    /// タイマを外す。あったか。
    ///
    /// # 契約
    /// - 後: その持ち主・ウィンドウ・番号のタイマを外し、あったかを返す @test(timers_agree_with_a_model)
    /// - 変える: self.list
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn kill(&mut self, key: Key) -> bool {
        let before = self.list.len();
        self.list.retain(|timer| !timer.is(key));
        self.list.len() != before
    }
}

/// `key` のタイマが時刻 `now` までに出せるようになっていれば、その時刻。
///
/// # 契約
/// - 拒む: そのタイマが無いか、期限が `now` より後なら `None`
/// - 後: [`Timer::fires`] の時刻 @test(an_expired_timer_is_the_one_asked_for)
#[must_use]
pub fn expired(timers: &[Timer], key: Key, now: Instant) -> Option<Instant> {
    timers.iter().find(|timer| timer.is(key)).map(Timer::fires).filter(|fires| *fires <= now)
}

/// `thread` のタイマのうち `accepts` がウィンドウを選ぶもので最も近い期限。
///
/// # 契約
/// - 拒む: 合うタイマが無ければ `None`
/// - 後: そのスレッドの合うタイマの最も近い期限 @test(timers_agree_with_a_model)
#[must_use]
pub fn earliest(timers: &[Timer], thread: ThreadId, accepts: impl Fn(u32) -> bool) -> Option<Instant> {
    let mut next: Option<Instant> = None;
    for timer in timers {
        if timer.thread == thread && accepts(timer.hwnd) && next.is_none_or(|next| timer.due < next) {
            next = Some(timer.due);
        }
    }
    next
}

/// 取り出すときの条件。
pub struct Taking<A, I> {
    /// 取り出すスレッド。
    pub thread: ThreadId,
    /// 取り除くか (取り除くなら次の期限へ進める)。
    pub remove: bool,
    /// 今の時刻。
    pub now: Instant,
    /// ウィンドウが選び方に合うか。
    pub accepts: A,
    /// 時刻以後で最初の時計の割り込みの番号。
    pub interrupt: I,
}

/// 期限を過ぎた合うタイマのうち、期限の後の時計の割り込みが最も早く、同じなら最も後に作ったもの
/// (Windows 実機の guest/timerorder.golden)。
///
/// # 契約
/// - 拒む: 期限を過ぎた合うタイマが無ければ `None` で何も変えない
/// - 後: 上のタイマを進める前の姿で返し、`remove` なら期限を進め、他は見た時刻を覚える @test(timers_agree_with_a_model)
/// - 変える: timers
pub fn take<A: Fn(u32) -> bool, I: Fn(Instant) -> u64>(timers: &mut [Timer], taking: &Taking<A, I>) -> Option<Timer> {
    // 作った順は一つずつ違うので鍵も一つずつ違い、最も小さい鍵のタイマは一つに決まる。
    let mut first: Option<((u64, Reverse<u64>), usize)> = None;
    for (at, timer) in timers.iter().enumerate() {
        if timer.thread == taking.thread && timer.due <= taking.now && (taking.accepts)(timer.hwnd) {
            let candidate = (((taking.interrupt)(timer.due), Reverse(timer.order)), at);
            first = Some(match first {
                Some(best) => best.min(candidate),
                None => candidate,
            });
        }
    }
    let due = timers.get_mut(first?.1)?;
    let taken = *due;
    if taking.remove {
        due.restart(taking.now);
    } else {
        due.looked = Some(taking.now);
    }
    Some(taken)
}
