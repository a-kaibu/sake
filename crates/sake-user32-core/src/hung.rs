//! スレッドが列を最後に読んだ時と、そこから応えないかを決める規則 (Windows 実機 guest/hungwin.golden)。

#[cfg(kani)]
mod proofs;

use kome::Instant;
use sake_save::Save;

/// 列を読まないスレッドが応えないとされるまでのナノ秒。
const PATIENCE: u64 = 5_000_000_000;
/// 列を待っている間の、最後に読んだ時刻 (どの時刻も、これより後にならない)。
const FOREVER: Instant = Instant::from_nanos(u64::MAX);

/// スレッドが列を最後に読んだ時。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Read {
    /// 最後に読んだと分かっている時刻。
    #[save(1)]
    from: Instant,
    /// 境界を出ずに答える PeekMessageA ([`super::peek`]) が、まだ読んでいたかもしれない終わりの時刻 (無ければ `from` と同じ)。
    #[save(2)]
    to: Instant,
}

impl Read {
    /// 時刻 `now` に読んだ (列を作ったときも)。
    ///
    /// # 契約
    /// - 後: 待っておらず、`now` から 5 秒までは応える @kani(user_hung_after_five_seconds)
    #[must_use]
    pub const fn at(now: Instant) -> Read {
        Read { from: now, to: now }
    }

    /// 列を待ち始めた。
    ///
    /// # 契約
    /// - 後: 次に [`Read::at`] で替えるまで応える @kani(user_hung_after_five_seconds)
    #[flux_rs::spec(fn(&mut Read))]
    pub const fn wait(&mut self) {
        *self = Read::at(FOREVER);
    }

    /// 境界を出ずに答える PeekMessageA が、時刻 `now` まで読んでいたかもしれない。
    ///
    /// # 契約
    /// - 後: 最後に読んだのは前に分かっている時刻から `now` までのどこか。待っているなら変えない @kani(user_hung_after_five_seconds)
    #[flux_rs::spec(fn(&mut Read, Instant))]
    pub fn skimmed_until(&mut self, now: Instant) {
        self.to = self.to.max(now);
    }

    /// 時刻 `now` に応えないか。
    ///
    /// # 契約
    /// - 拒む: 最後に読んだ時が 5 秒の前か後か分からなければ `None`
    /// - 後: 待っているか、最後に読んでから 5 秒までなら偽、5 秒を過ぎていれば真 @kani(user_hung_after_five_seconds) @test(sake::guests hungwin::the_default_host_matches_windows)
    #[must_use]
    pub fn hung(&self, now: Instant) -> Option<bool> {
        let silent = |since: Instant| now.nanos().saturating_sub(since.nanos()) > PATIENCE;
        let (longest, shortest) = (silent(self.from), silent(self.to));
        (longest == shortest).then_some(longest)
    }
}
