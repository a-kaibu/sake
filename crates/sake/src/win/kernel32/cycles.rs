//! 周期のある待機可能タイマの繰り返し。
//!
//! 周期のタイマは、始めの期限に周期を足していった名目の期限を持ち、名目の期限以後の最初の時計の割り込みで合図を立てる。割り込みの間隔が
//! 周期の約数でなければ (既定の 15.625 ミリ秒と 20 ミリ秒の周期など)、合図の間隔は割り込み 1 つ分と 2 つ分が混ざり、平均が周期になる。周期が
//! 間隔より短ければ割り込みのたびに立つ。遅れて待っても、溜まる合図は一つだけで、次の期限はずれない
//! (Windows 実機: guest/waitcycle.golden、docs/measured/kernel32.md)。
//!
//! kome のタイマは、合図を立てる割り込み一つ分だけを予約する。立った後、実行の回し手が次の割り込みを予約し直す ([`Cycles::renew`])。

use sake_save::Save;
use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroU64};

use kome::{Instant, Kernel, ObjectId, ProcessId, SignalOp, TimerId};

use crate::end::End;
use crate::win::{Core, Windows};
use crate::win::kernel32::waitable::Reached;
use crate::win::ticks::{Periods, expiry_nanos, passed_nanos};

/// 動いている周期のタイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Cycle {
    /// タイマを作ったプロセス。
    #[save(1)]
    pub(in crate::win) process: ProcessId,
    /// 立てる合図。
    #[save(2)]
    pub(in crate::win) object: ObjectId,
    /// 期限を合わせる時計。
    #[save(3)]
    pub(in crate::win) grid: Grid,
    /// 進み方。
    #[save(4)]
    pub(in crate::win) pace: Pace,
}

/// タイマの期限を合わせる時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Grid {
    /// プロセスの分解能の要求で決まる間隔の、時計の割り込み。
    #[save(1)]
    Interrupts,
    /// 期限そのもの (CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)。分解能の要求によらない。
    #[save(2)]
    Fine,
}

impl Grid {
    /// 合わせる間隔のナノ秒。
    ///
    /// # 契約
    /// - 後: 割り込みなら `periods` の間隔、期限そのものなら 1 @test(sake::guests waitcycle::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows)
    pub(super) fn interval(self, periods: &Periods) -> NonZeroU64 {
        match self {
            Grid::Interrupts => periods.interval_nanos(),
            Grid::Fine => NonZeroU64::MIN,
        }
    }
}

/// 周期のタイマの進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Pace {
    /// 予約した割り込みで立てる名目の期限のナノ秒。
    #[save(1)]
    pub(in crate::win) due: u64,
    /// 周期のナノ秒。
    #[save(2)]
    pub(in crate::win) period: NonZeroU64,
    /// 時計の割り込みの間隔のナノ秒 (プロセスの分解能の要求で決まる)。
    #[save(3)]
    pub(in crate::win) interval: NonZeroU64,
}

/// 全てのプロセスの、動いている周期のタイマ。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Cycles {
    #[save(1)]
    running: BTreeMap<TimerId, Cycle>,
}

/// 名目の期限 `due` から `period` ごとの期限のうち、`after` より後の最初のもの。
///
/// # 契約
/// - 前: `due` は `after` 以前 @kani(cycle_next_due)
/// - 後: `due` に周期の倍数を足した、`after` より後で `after` から周期より遠くない時刻 (溢れれば u64 の最大) @kani(cycle_next_due)
///
/// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
fn next_due(due: u64, period: NonZeroU64, after: u64) -> u64 {
    let periods = (after.saturating_sub(due) / period).saturating_add(1);
    due.saturating_add(periods.saturating_mul(period.get()))
}

/// 周期のタイマの、今までに過ぎた割り込みの処理の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Renewal {
    /// 次に予約する名目の期限。
    due: u64,
    /// 予約した割り込みより後にも、合図を立てる割り込みが過ぎていた。
    late: bool,
}

impl Pace {
    /// 予約した割り込みの時刻。
    ///
    /// # 契約
    /// - 後: 名目の期限以後の最初の割り込み @kani(waitable_expiry_on_the_grid)
    ///
    /// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
    pub(super) const fn expiry(&self) -> u64 {
        expiry_nanos(self.due, self.interval)
    }

    /// 予約した割り込みが `now` までに過ぎていれば、次に予約する期限。
    ///
    /// # 契約
    /// - 拒む: 割り込みがまだなら `None`
    /// - 後: 次の期限は、今までに過ぎた最後の割り込みより後の最初の名目の期限。予約した割り込みの後から今までの割り込みにも名目の期限があれば `late` @kani(cycle_renewal)
    ///
    /// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
    fn renewal(&self, now: u64) -> Option<Renewal> {
        let expiry = self.expiry();
        if expiry > now {
            return None;
        }
        let passed = passed_nanos(now, self.interval);
        Some(Renewal { due: next_due(self.due, self.period, passed), late: next_due(self.due, self.period, expiry) <= passed })
    }
}

impl Cycles {
    /// `timer` を周期 `cycle` で動かし始める (前の周期は置き換える)。周期の無い設定なら外す。
    ///
    /// # 契約
    /// - 後: `cycle` があれば `timer` の周期になり、無ければ `timer` の周期は無い @test(sake::guests waitcycle::the_default_host_matches_windows)
    /// - 変える: self.running
    pub(in crate::win) fn set(&mut self, timer: TimerId, cycle: Option<Cycle>) {
        match cycle {
            Some(cycle) => drop(self.running.insert(timer, cycle)),
            None => drop(self.running.remove(&timer)),
        }
    }

    /// 周期のタイマ `timer` の、予約した割り込みの時刻。周期が無ければ `None`。
    pub(super) fn expiry(&self, timer: TimerId) -> Option<Instant> {
        self.running.get(&timer).map(|cycle| Instant::from_nanos(cycle.pace.expiry()))
    }

    /// `timer` の周期を外す。
    ///
    /// # 契約
    /// - 拒む: 周期が無ければ None
    /// - 後: 外した周期 (無ければ `None`) で、`timer` の周期は無い @test(sake::guests waitcycle::the_default_host_matches_windows)
    /// - 変える: self.running
    pub(in crate::win) fn take(&mut self, timer: TimerId) -> Option<Cycle> {
        self.running.remove(&timer)
    }

    /// `process` の分解能の要求が `periods` に変わったので、そのタイマの割り込みを予約し直す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: `process` の、割り込みに合わせる各タイマは、名目の期限 (過ぎていれば今) 以後の、新しい間隔の最初の割り込みで合図を立てる @test(sake::guests waitcycle::the_default_host_matches_windows)
    /// - 変える: self.running, kernel
    /// - 失敗: 変えうる self.running, kernel — 幾つか予約し直した後で止まる
    fn regrid(&mut self, kernel: &mut Kernel, process: ProcessId, periods: &Periods) -> Result<(), End> {
        let interval = periods.interval_nanos();
        let now = kernel.now().nanos();
        for (timer, cycle) in &mut self.running {
            if cycle.process == process && cycle.grid == Grid::Interrupts && cycle.pace.interval != interval {
                cycle.pace.interval = interval;
                kernel.arm_timer(*timer, Instant::from_nanos(cycle.pace.expiry().max(expiry_nanos(now, interval))), None)?;
            }
        }
        Ok(())
    }

    /// 予約した割り込みが過ぎたタイマの、次の割り込みを予約する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 予約した割り込みが今までに過ぎたタイマは、合図が立っていて (kome がまだ立てていないか、その後にも立つ割り込みが過ぎていれば、ここで立てる)、次の名目の期限の割り込みを予約している @test(sake::guests waitcycle::the_default_host_matches_windows)。動いている周期のタイマが無ければ何もしない
    /// - 変える: self.running, kernel
    /// - 失敗: 変えうる self.running, kernel — 幾つか予約し直した後で止まる
    pub(in crate::win) fn renew(&mut self, kernel: &mut Kernel) -> Result<(), End> {
        if self.running.is_empty() {
            return Ok(());
        }
        let now = kernel.now().nanos();
        for (timer, cycle) in &mut self.running {
            let Some(renewal) = cycle.pace.renewal(now) else { continue };
            let waiting = kernel.disarm_timer(*timer)?;
            if waiting || renewal.late {
                kernel.signal(cycle.process, cycle.object, SignalOp::Set(1))?;
            }
            cycle.pace.due = renewal.due;
            kernel.arm_timer(*timer, Instant::from_nanos(cycle.pace.expiry()), None)?;
        }
        Ok(())
    }
}

impl Core {
    /// 分解能 `period` ミリ秒の要求を一つ数え、周期の待機可能タイマの割り込みを新しい間隔で予約し直す。
    ///
    /// # 契約
    /// - 拒む: 同じ分解能の要求が 2^32 になれば `None`。kome の失敗なら `End`
    /// - 後: 要求が一つ増え、動いている周期のタイマは、次の名目の期限以後の、新しい間隔の最初の割り込みで合図を立てる @test(sake::guests waitcycle::the_default_host_matches_windows) @test(sake::guests mmtimer::the_default_host_matches_windows)
    /// - 変える: self, kernel
    /// - 失敗: 変えうる self, kernel — 幾つか予約し直した後で止まる
    pub fn request_period(&mut self, kernel: &mut Kernel, period: NonZeroU32) -> Result<Option<()>, End> {
        let requested = self.periods.request(period);
        self.cycles.regrid(kernel, self.process, &self.periods)?;
        Ok(requested)
    }

    /// 分解能 `period` ミリ秒の要求を一つ取り消し、周期の待機可能タイマの割り込みを新しい間隔で予約し直す。
    ///
    /// # 契約
    /// - 拒む: 要求が無ければ `None`。kome の失敗なら `End`
    /// - 後: 要求が一つ減り、動いている周期のタイマは、次の名目の期限以後の、新しい間隔の最初の割り込みで合図を立てる @test(sake::guests waitcycle::the_default_host_matches_windows) @test(sake::guests mmtimer::the_default_host_matches_windows)
    /// - 変える: self, kernel
    /// - 失敗: 変えうる self, kernel — 幾つか予約し直した後で止まる
    pub fn withdraw_period(&mut self, kernel: &mut Kernel, period: NonZeroU32) -> Result<Option<()>, End> {
        let withdrawn = self.periods.withdraw(period);
        self.cycles.regrid(kernel, self.process, &self.periods)?;
        Ok(withdrawn)
    }
}

impl Windows {
    /// 予約した割り込みが過ぎた周期のタイマの、次の割り込みを予約し ([`Cycles::renew`])、完了の手続きを積むタイマを返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: [`Cycles::renew`] の後 @test(sake::guests waitcycle::the_default_host_matches_windows)
    /// - 変える: self.core, kernel
    /// - 失敗: 変えうる self.core, kernel — 幾つか予約し直した後で止まる
    pub(crate) fn renew_timers(&mut self, kernel: &mut Kernel) -> Result<Vec<Reached>, End> {
        let reached = self.own.kernel32.waitables.reached(&self.core.cycles, kernel.now());
        self.core.cycles.renew(kernel)?;
        Ok(reached)
    }
}

#[cfg(kani)]
mod proofs;
