//! 待機 (kernel32 の WaitForSingleObject・WaitForSingleObjectEx)。
//!
//! 警告可能な待ちは、積まれた APC を [`super::apc::listen`] が配ってから始める。積まれた APC が無ければ、警告可能でない待ちと
//! 同じ答えになる (Windows 実機: guest/waittimer.golden の ex_*)。

use kome::{Deadline, Instant};

use crate::win::ticks::Periods;

use crate::win::error::INFINITE;

/// 今から `millis` ミリ秒の待ちの期限 (INFINITE なら無し)。0 は今 (待たずに確かめるだけ)、他は時計の割り込みで
/// 解ける ([`Periods::wake_after`]、Windows 実機: guest/sleepgrid.golden)。
///
/// # 契約
/// - 後: INFINITE なら `Deadline::Never`、0 なら今、他は今から `millis` ミリ秒の後の最初の時計の割り込み @test(sake::guests sleepgrid::the_default_host_matches_windows)
#[must_use]
pub fn deadline_after(periods: &Periods, now: Instant, millis: u32) -> Deadline {
    match millis {
        INFINITE => Deadline::Never,
        0 => Deadline::At(now),
        _ => Deadline::At(periods.wake_after(now, millis)),
    }
}

impl crate::win::Core {
    /// 時刻 `now` から `millis` ミリ秒の待ちの期限 ([`deadline_after`])。
    #[must_use]
    pub fn deadline(&self, now: Instant, millis: u32) -> Deadline {
        deadline_after(&self.periods, now, millis)
    }
}

