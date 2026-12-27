//! timeSetEvent の時計の期限。

#[cfg(test)]
mod tests;

use kome::{Duration, Instant};
use sake_save::Save;

/// 期限の範囲 (ミリ秒)。
pub const PERIOD_MIN: u32 = 1;
/// 期限の範囲の終わり。
pub const PERIOD_MAX: u32 = 1_000_000;

/// 一つの時計。
#[derive(Clone, Copy, Debug, Save)]
pub struct Event {
    /// 次の期限。
    #[save(1)]
    pub due: Instant,
    /// 周期 (一度だけなら `None`)。
    #[save(2)]
    pub period: Option<Duration>,
    /// 手続き (LPTIMECALLBACK)。
    #[save(3)]
    pub callback: u32,
    /// 手続きへ渡す値。
    #[save(4)]
    pub user: u32,
}

/// 期限 `delay` ミリ秒の時間。
///
/// # 契約
/// - 拒む: 範囲の外の期限は `None`
/// - 後: ミリ秒の時間 @test(a_delay_in_range_is_that_many_milliseconds)
#[must_use]
pub fn span(delay: u32) -> Option<Duration> {
    (PERIOD_MIN..=PERIOD_MAX).contains(&delay).then(|| Duration::from_nanos(u64::from(delay).saturating_mul(1_000_000)))
}

/// 前に渡した時計の番号 `last` (初めは 0) の次の番号。
///
/// # 契約
/// - 拒む: 32 ビットを越えれば `None`
/// - 後: 次の番号は 0 にならない @test(a_timer_number_follows_the_last_one)
#[must_use]
pub const fn next_number(last: u32) -> Option<u32> {
    last.checked_add(1)
}

/// 今の時刻 `now` から `span` 後の期限。
///
/// # 契約
/// - 拒む: 期限が時計を越えれば `None`
/// - 後: 時刻に時間を足した期限 @test(a_due_time_follows_now)
#[must_use]
pub const fn due_after(now: Instant, span: Duration) -> Option<Instant> {
    now.checked_add(span)
}

/// 期限が来た時計の次の姿。
#[derive(Clone, Copy, Debug)]
pub enum Fired {
    /// 次の期限を持つ周期の時計。
    Again(Event),
    /// 一度だけの時計 (消す)。
    Once,
}

impl Event {
    /// 期限が来た時計の次の姿。
    ///
    /// # 契約
    /// - 拒む: 次の期限が時計を越えれば `None`
    /// - 後: 周期の時計は期限を周期だけ先へ、一度だけの時計は `Once` @test(a_periodic_timer_advances_by_its_period)
    #[must_use]
    pub fn fired(self) -> Option<Fired> {
        match self.period {
            Some(period) => self.due.checked_add(period).map(|due| Fired::Again(Event { due, ..self })),
            None => Some(Fired::Once),
        }
    }
}
