//! 時計の割り込みの格子: GetTickCount・timeGetTime・待ち・待機可能タイマが分け合う、割り込みの時刻の計算と、分解能の要求。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;
use std::num::{NonZeroU32, NonZeroU64};

use kome::Instant;

use crate::clock::calls::PERFORMANCE_FREQUENCY;
use crate::counts::{Per, Tally};


/// プロセスの時計の分解能の要求 (`timeBeginPeriod` の数から `timeEndPeriod` の数を引いた数、分解能ごと)。
/// 待ち (Sleep・WaitForSingleObject) が解ける時計の割り込みの間隔を決めるので、DLL に属さずプロセスの核に置く。
#[derive(Debug, Default, Save)]
pub struct Periods(BTreeMap<NonZeroU32, u32>);

impl Periods {
    /// 分解能 `period` ミリ秒の要求を一つ数える。
    ///
    /// # 契約
    /// - 拒む: 同じ分解能の要求が 2^32 になれば `None` で何も変えない
    /// - 後: `period` の要求が一つ増える @test(sake::guests mmtimer::the_default_host_matches_windows)
    #[must_use]
    pub fn request(&mut self, period: NonZeroU32) -> Option<()> {
        let count = self.0.get(&period).copied().absent(Absent::NotFound, 0).checked_add(1)?;
        self.0.insert(period, count);
        Some(())
    }

    /// 分解能 `period` ミリ秒の要求を一つ取り消す。
    ///
    /// # 契約
    /// - 拒む: 要求が無ければ `None`
    /// - 後: `period` の要求が一つ減る @test(sake::guests mmtimer::the_default_host_matches_windows)
    #[must_use]
    pub fn withdraw(&mut self, period: NonZeroU32) -> Option<()> {
        let count = self.0.get_mut(&period)?;
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.0.remove(&period);
        }
        Some(())
    }

    /// 待ちが解ける時計の割り込みの間隔のナノ秒。要求が無ければ既定の 15.625 ミリ秒、あれば最も細かい要求
    /// (15.625 ミリ秒より粗くはしない)。Windows 実機の timeBeginPeriod(1) の間、Sleep(n) は n + 1 ミリ秒で
    /// 解ける (guest/sleepgrid.golden の period1.*)。
    ///
    /// # 契約
    /// - 後: 要求の最小のミリ秒をナノ秒にした数と 15.625 ミリ秒の小さい方 (要求が無ければ 15.625 ミリ秒) @test(sake::guests sleepgrid::the_default_host_matches_windows)
    #[must_use]
    pub fn interval_nanos(&self) -> NonZeroU64 {
        self.0.keys().next().map(|millis| NonZeroU64::from(*millis).saturating_mul(MILLI).min(TICK)).absent(Absent::Empty, TICK)
    }

    /// 待ちを今 `now` から `millis` ミリ秒にしたときに解ける時刻: `now + millis` の後 (同じ時刻は含まない) の
    /// 最初の時計の割り込み。Windows 実機は割り込みの直後からの Sleep(1) で割り込み 1 つ、Sleep(15) で 1 つ、
    /// Sleep(16) で 2 つ、Sleep(31) で 2 つ、Sleep(32) で 3 つ待ち、timeBeginPeriod(1) の間は Sleep(n) で n + 1
    /// ミリ秒待つ (guest/sleepgrid.golden)。
    ///
    /// # 契約
    /// - 後: 位相を足した `now + millis` ミリ秒を割り込みの間隔で切り捨て、一つ進めた割り込みの時刻 @test(sake::guests sleepgrid::the_default_host_matches_windows)
    #[must_use]
    pub fn wake_after(&self, now: Instant, millis: u32) -> Instant {
        let interval = self.interval_nanos();
        let due = now.nanos().saturating_add(u64::from(millis).saturating_mul(1_000_000)).saturating_add(TICK_PHASE_NANOS);
        let next = (due / interval).saturating_add(1).saturating_mul(interval.get());
        Instant::from_nanos(next.saturating_sub(TICK_PHASE_NANOS))
    }

    /// 期限 `due` の待機可能タイマが通知する時刻: `due` 以後 (同じ時刻を含む) の最初の時計の割り込み
    /// (guest/waittimer.golden、808 の guest/waitgrid の測り)。
    ///
    /// # 契約
    /// - 後: 位相を足した `due` を割り込みの間隔で切り上げた割り込みの時刻 @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_expiry_on_the_grid)
    #[must_use]
    pub fn expiry(&self, due: Instant) -> Instant {
        Instant::from_nanos(expiry_nanos(due.nanos(), self.interval_nanos()))
    }
}

/// 今 `now` までに過ぎた最後の割り込みの時刻 (まだ無ければ 0)。
///
/// # 契約
/// - 後: `now` 以前で、位相を足すと `interval` の倍数になる最大のナノ秒 (無ければ 0) @kani(cycle_passed_interrupt)
#[must_use]
pub fn passed_nanos(now: u64, interval: NonZeroU64) -> u64 {
    (now.saturating_add(TICK_PHASE_NANOS) / interval).saturating_mul(interval.get()).saturating_sub(TICK_PHASE_NANOS)
}

/// [`Periods::expiry`] の計算: 位相を足した `due` を `interval` で切り上げ、位相を戻したナノ秒。
///
/// # 契約
/// - 後: `due` 以上で、位相を足すと `interval` の倍数になる最小のナノ秒 (溢れれば飽和) @kani(waitable_expiry_on_the_grid)
#[must_use]
pub const fn expiry_nanos(due: u64, interval: NonZeroU64) -> u64 {
    due.saturating_add(TICK_PHASE_NANOS).div_ceil(interval.get()).saturating_mul(interval.get()).saturating_sub(TICK_PHASE_NANOS)
}

/// 実行を始めてからのミリ秒 (winmm の timeGetTime の値)。
///
/// # 契約
/// - 後: 時刻のミリ秒 (32 ビットで回る) @test(sake::guests mmtimer::the_default_host_matches_windows)
#[must_use]
pub const fn time_millis(now: Instant) -> u32 {
    let [b0, b1, b2, b3, ..] = (now.nanos() / 1_000_000).to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// GetTickCount が進む間隔 (時計の割り込み、15.625 ミリ秒) のナノ秒。Windows 実機の GetTickCount は
/// 起動からの割り込みの数 × 15.625 ミリ秒の切り捨てで、15 か 16 ずつ進み、timeBeginPeriod(1) の後も同じ (guest/tickcount.golden)。
const TICK_NANOS: u64 = 15_625_000;

/// [`TICK_NANOS`] の 0 でない形 (割り込みの間隔で割るとき)。
const TICK: NonZeroU64 = match NonZeroU64::new(TICK_NANOS) {
    Some(tick) => tick,
    None => panic!("割り込みの間隔は 0 でない"),
};

/// 1 ミリ秒のナノ秒。
const MILLI: NonZeroU64 = match NonZeroU64::new(1_000_000) {
    Some(milli) => milli,
    None => panic!("1 ミリ秒は 0 でない"),
};
/// 割り込み 8 回分のミリ秒 (15.625 × 8)。
const EIGHT_TICKS_MILLIS: u64 = 125;
/// GetTickCount の格子を timeGetTime の時計より進める量のナノ秒。
///
/// Windows 実機の二つの時計の位相は起動ごとに違い、
/// GetTickCount が timeGetTime より大きいことも、17 以上小さいことが無いことも測った (guest/tickcount.golden の far)。
/// 実機でも位相によって切り捨ての差が 16 になる起動がまれにある (2026-12-21 の CI で一度)。sake は 1 ミリ秒進めた
/// 位相に決め、差を 15 以下にする。
pub const TICK_PHASE_NANOS: u64 = 1_000_000;

/// x86 の 64 ビット整数を戻す二語 (EAX、EDX の順)。
#[must_use]
pub const fn return_words_64(value: u64) -> (u32, u32) {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = value.to_le_bytes();
    (u32::from_le_bytes([b0, b1, b2, b3]), u32::from_le_bytes([b4, b5, b6, b7]))
}

/// 周期の次の期限を求める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lapse {
    /// 名目の期限。
    pub due: u64,
    /// 周期。
    pub period: NonZeroU64,
    /// これより後の期限を探す時刻。
    pub after: u64,
}

impl Lapse {
    /// 期限 `due` から `period` ごとの期限のうち、`after` より後の最初のもの。
    ///
    /// # 契約
    /// - 前: `due` は `after` 以前 @caller
    /// - 後: `due` に周期の倍数を足した、`after` より後で `after` から周期より遠くない時刻 (溢れれば u64 の最大) @test(tests::the_next_due_time_follows_the_cycle)
    #[must_use]
    pub fn next_due(self) -> u64 {
        let periods = (self.after.saturating_sub(self.due) / self.period).saturating_add(1);
        self.due.saturating_add(periods.saturating_mul(self.period.get()))
    }
}

/// 今の壁時計と仮想時刻と、過ぎた仮想時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Past {
    /// 今の壁時計 (1601 年からの 100 ナノ秒)。
    pub wall: u64,
    /// 今の仮想時刻 (ナノ秒)。
    pub now: u64,
    /// 過ぎた仮想時刻 (ナノ秒)。
    pub at: u64,
}

/// 過ぎた仮想時刻の壁時計 (1601 年からの 100 ナノ秒)。
///
/// # 契約
/// - 後: `wall` から `now - at` の 100 ナノ秒の数を引いた値 (0 で止める) @test(tests::a_past_moment_is_earlier_on_the_wall)
#[must_use]
pub const fn filetime_at(past: Past) -> u64 {
    past.wall.saturating_sub(past.now.saturating_sub(past.at) / 100)
}

/// GetTickCount と GetTickCount64 が共有する、割り込みの格子上のミリ秒。
#[must_use]
pub const fn tick_count_millis(now: Instant) -> u64 {
    let ticks = now.nanos().saturating_add(TICK_PHASE_NANOS) / TICK_NANOS;
    ticks.wrapping_mul(EIGHT_TICKS_MILLIS) / 8
}

/// `at` 以後で最初の時計の割り込みの番号 (GetTickCount と同じ格子)。
///
/// Windows 実機のタイマは期限の後の割り込みで
/// 出せる状態になり、同じ割り込みで出せる状態になったものは後に作ったものから出る (guest/timerorder.golden)。
///
/// # 契約
/// - 後: 位相を足した `at` を割り込みの間隔で切り上げた番号 @test(sake::guests timerorder::the_default_host_matches_windows)
#[must_use]
pub const fn interrupt_at_or_after(at: Instant) -> u64 {
    at.nanos().saturating_add(TICK_PHASE_NANOS).div_ceil(TICK_NANOS)
}

/// 高分解能の時計の 1 刻みのナノ秒。
const PERFORMANCE_TICK_NANOS: u64 = 1_000_000_000 / PERFORMANCE_FREQUENCY;

/// 高分解能の時計の値: GetTickCount と同じ位相を足した kome の時刻を 100 ナノ秒で数える (起動からの時計で、
/// GetTickCount の増え方と 32 ミリ秒より離れない。guest/perfcounter.golden の sleep.near_tick)。
///
/// # 契約
/// - 後: (kome の時刻 + 1 ミリ秒) / 100 ナノ秒 (0 にならず、時刻とともに減らない) @kani(performance_count_is_monotonic_and_never_zero) @test(sake::guests perfcounter::the_default_host_matches_windows)
#[must_use]
pub const fn performance_count(now: Instant) -> u64 {
    Per { value: Tally { sum: now.nanos(), more: TICK_PHASE_NANOS }.total(), unit: PERFORMANCE_TICK_NANOS }.whole()
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
