//! 使った資源の量 (`getrusage`)。
//!
//! 時間は、利用者の時間がゲストの命令を実行した時間、システムの時間がシステムコールを処理した時間。メモリは置いてあるページの
//! バイト数の最大。装置との入出力は無いので、読み込みを要した失敗とブロックの入出力は 0。

/// `struct rusage` の長さ。
pub const BYTES: usize = 144;
/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 一つのプロセス (か、受け取った子の全て) の使った量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// 利用者の時間 (ナノ秒)。
    pub user: u64,
    /// システムの時間 (ナノ秒)。
    pub system: u64,
    /// 置いてあったバイト数の最大。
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
    /// - 後: 時間と数は和、最大のメモリは大きい方 @test(usages_are_added)
    #[must_use]
    pub fn joined(self, other: Usage) -> Usage {
        Usage {
            user: self.user.saturating_add(other.user),
            system: self.system.saturating_add(other.system),
            peak: self.peak.max(other.peak),
            faults: self.faults.saturating_add(other.faults),
            voluntary: self.voluntary.saturating_add(other.voluntary),
            involuntary: self.involuntary.saturating_add(other.involuntary),
        }
    }

    /// `struct rusage` の並び: 二つの `timeval` と 14 個の `long`。macOS の `ru_maxrss` はバイトで数える。
    ///
    /// # 契約
    /// - 後: 時間は秒とマイクロ秒、`long` の 1 番目が最大のメモリ、5 番目が小さい失敗、13・14 番目が順番の替わった数で、他は 0
    ///   @test(a_usage_is_written_as_rusage)
    #[must_use]
    pub fn written(self) -> [u8; BYTES] {
        let time = |nanos: u64| [nanos / SECOND, nanos % SECOND / 1000];
        let [[user, user_micros], [system, system_micros]] = [time(self.user), time(self.system)];
        let words = [user, user_micros, system, system_micros, self.peak, 0, 0, 0, self.faults, 0, 0, 0, 0, 0, 0, 0, self.voluntary, self.involuntary];
        let mut bytes = [0; BYTES];
        for (to, from) in bytes.iter_mut().zip(words.into_iter().flat_map(u64::to_le_bytes)) {
            *to = from;
        }
        bytes
    }
}

/// 一つのプロセスの帳簿。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Account {
    /// このプロセスの使った量。
    pub own: Usage,
    /// 受け取った子と、その子が受け取った子の使った量。
    pub children: Usage,
}

impl Account {
    /// 自分と受け取った子を合わせた量 (親が受け取るもの)。
    #[must_use]
    pub fn whole(self) -> Usage {
        self.own.joined(self.children)
    }
}

#[cfg(test)]
mod tests;
