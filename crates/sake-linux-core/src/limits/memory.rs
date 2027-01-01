//! 番地の範囲とデータの大きさの上限 (`RLIMIT_AS`・`RLIMIT_DATA`)。

use super::{Limit, PAGE, UNLIMITED};

/// データの大きさの資源の番号 (`RLIMIT_DATA`)。
pub const DATA: u32 = 2;
/// 番地の範囲の資源の番号 (`RLIMIT_AS`)。
pub const SPACE: u32 = 9;

/// 一つのプロセスのメモリの今の上限。比べるのはページの数で、ページに満たない分の上限は無いのと同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryLimit {
    space: u64,
    data: Limit,
}

impl Default for MemoryLimit {
    fn default() -> MemoryLimit {
        MemoryLimit { space: UNLIMITED, data: Limit { soft: UNLIMITED, hard: UNLIMITED } }
    }
}

/// `limit` バイトの中に収まるページのバイト数。
const fn whole_pages(limit: u64) -> u64 {
    (limit / PAGE).saturating_mul(PAGE)
}

impl MemoryLimit {
    /// 番地の範囲の今の上限が `space` で、データの上限が `data` のときのもの。
    #[must_use]
    pub const fn new(space: u64, data: Limit) -> MemoryLimit {
        MemoryLimit { space, data }
    }

    /// 対応づけた量を `total` バイトに増やせるか。
    ///
    /// # 契約
    /// - 後: 番地の範囲の上限の中のページに収まれば真 @test(sake-linux-core limits::tests::memory_is_limited_in_whole_pages)
    #[must_use]
    pub const fn holds(self, total: u64) -> bool {
        total <= whole_pages(self.space)
    }

    /// 書ける自分だけの所 (スタックを除く) を `total` バイトに増やせるか。
    ///
    /// # 契約
    /// - 後: データの上限の中のページに収まれば真。今の上限が 0 なら、上げられる上限まで収まる (Linux の `may_expand_vm` が、0 にする
    ///   古い道具を通すために認める動き) @test(sake-linux-core limits::tests::memory_is_limited_in_whole_pages) @test(sake-linux::native processes_behave_like_linux)
    #[must_use]
    pub const fn holds_data(self, total: u64) -> bool {
        total <= whole_pages(self.data.soft) || self.data.soft == 0 && total <= whole_pages(self.data.hard)
    }

    /// ヒープの終わりを先へ動かせるか。データの今の上限が 0 なら動かせない。
    #[must_use]
    pub const fn extends_break(self) -> bool {
        self.data.soft != 0
    }
}
