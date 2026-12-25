//! 使った資源の量 (rusage と tms)。
//!
//! 時間は利用者の命令を実行した時間で、カーネルの中の時間は数えない (システムの時間は 0)。メモリの量は内容を置いたページの最大。
//! 装置との入出力は無いので、読み込みを要した失敗とブロックの入出力は 0。

use crate::abi::Abi;

/// clock_t の一刻み (USER_HZ = 100) のナノ秒。
pub(crate) const TICK_NANOS: u64 = 10_000_000;
/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 一つのプロセス (か、受け取った子の全て) の使った量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    /// 利用者の命令を実行した時間 (ナノ秒)。
    pub time: u64,
    /// 内容を置いていたバイト数の最大。
    pub peak: u64,
    /// ページを置いて続けた失敗の数。
    pub faults: u64,
    /// 待つために順番を譲った数。
    pub voluntary: u64,
    /// 順番を使い切って替わった数。
    pub involuntary: u64,
}

impl Usage {
    /// 二つの量を合わせる。
    ///
    /// # 契約
    /// - 後: 時間と数は和、最大のメモリは大きい方 @test(sake-linux usage::tests::usages_are_added)
    #[must_use]
    pub(crate) fn joined(self, other: Usage) -> Usage {
        Usage {
            time: self.time.saturating_add(other.time),
            peak: self.peak.max(other.peak),
            faults: self.faults.saturating_add(other.faults),
            voluntary: self.voluntary.saturating_add(other.voluntary),
            involuntary: self.involuntary.saturating_add(other.involuntary),
        }
    }

    /// 時間の clock_t の刻みの数。
    pub(crate) const fn ticks(self) -> u64 {
        self.time / TICK_NANOS
    }

    /// struct rusage の並び。
    ///
    /// # 契約
    /// - 後: 二つの timeval (利用者とシステム) と、14 個の `long` (KiB の最大のメモリ、失敗の数、順番の替わった数。他は 0) @test(sake-linux usage::tests::usages_are_written_as_rusage)
    pub(crate) fn rusage(self, abi: Abi) -> Vec<u8> {
        let [seconds, micros] = [self.time / SECOND, self.time % SECOND / 1000];
        abi.encode(&[seconds, micros, 0, 0, self.peak / 1024, 0, 0, 0, self.faults, 0, 0, 0, 0, 0, 0, 0, self.voluntary, self.involuntary])
    }
}

/// 一つのプロセスの帳簿。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Account {
    /// このプロセスの使った量。
    pub own: Usage,
    /// 受け取った子と、その子が受け取った子の使った量。
    pub children: Usage,
}

impl Account {
    /// 自分と受け取った子を合わせた量 (親が受け取るもの)。
    pub(crate) fn whole(self) -> Usage {
        self.own.joined(self.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usages_are_added() {
        let one = Usage { time: 1, peak: 8, faults: 2, voluntary: 3, involuntary: 4 };
        let other = Usage { time: 10, peak: 5, faults: 20, voluntary: 30, involuntary: 40 };
        assert_eq!(one.joined(other), Usage { time: 11, peak: 8, faults: 22, voluntary: 33, involuntary: 44 });
    }

    #[test]
    fn usages_are_written_as_rusage() {
        let usage = Usage { time: 2 * SECOND + 3_000, peak: 4096, faults: 5, voluntary: 6, involuntary: 7 };
        let bytes = usage.rusage(Abi::I386);
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        assert_eq!(words, [2, 3, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 6, 7]);
        assert_eq!(usage.ticks(), 200);
    }
}
