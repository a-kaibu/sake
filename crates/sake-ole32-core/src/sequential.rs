//! rpcrt4 の `UuidCreateSequential` の時刻と版 1 の UUID。
//!
//! Windows 実機 (guest/uuid.golden) で測った。続けて呼んだ UUID は時刻だけが一つ (100 ナノ秒) 増える。

use sake_save::Save;

use crate::guid::Clsid;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 1582-10-15 (版 1 の時刻の起点) から 1601-01-01 (FILETIME の起点) までの、100 ナノ秒の数。
const GREGORIAN: u64 = 6653 * 24 * 60 * 60 * 10_000_000;
/// 一度に取り置く時刻の数。
const TICKS: u64 = 1000;

/// `UuidCreateSequential` のために取り置いた時刻。Windows と同じに、時計を見るごとにまとめて取り、一つずつ渡す。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
pub struct Ticks {
    /// 次に渡す時刻。
    #[save(1)]
    next: u64,
    /// 取り置いた時刻の終わり (これは渡さない)。
    #[save(2)]
    end: u64,
}

impl Ticks {
    /// 今が `now` (FILETIME) のときに渡す版 1 の時刻。
    ///
    /// # 契約
    /// - 後: 前に渡したどの時刻よりも後の時刻。取り置きが残っていれば前の次、無ければ `now` から取り直す @kani(rpc_ticks_only_grow) @test(ticks_match_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (64 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u64) -> u64)]
    pub fn take(&mut self, now: u64) -> u64 {
        if self.next == self.end {
            self.next = now.wrapping_add(GREGORIAN).max(self.end);
            self.end = self.next.wrapping_add(TICKS);
        }
        let tick = self.next;
        self.next = tick.wrapping_add(1);
        tick
    }
}

/// 時刻 `ticks` の版 1 の UUID。`node` は時計の列と番地の元の UUID。
///
/// # 契約
/// - 後: 時刻の 60 ビットと版 1、`node` の後ろの 8 バイト (変種はそのまま) に番地の組の印を立てたもの @kani(rpc_sequential_uuid) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻とバイトはどの値でも (写すだけ)
#[must_use]
pub const fn sequential(ticks: u64, node: Clsid) -> Clsid {
    let [t0, t1, t2, t3, t4, t5, t6, t7] = ticks.to_le_bytes();
    let [.., s0, s1, n0, n1, n2, n3, n4, n5] = node;
    [t0, t1, t2, t3, t4, t5, t6, (t7 & 0x0F) | 0x10, s0, s1, n0 | 1, n1, n2, n3, n4, n5]
}
