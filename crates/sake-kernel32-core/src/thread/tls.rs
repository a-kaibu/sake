//! TLS の番号の割り当て (`TlsAlloc`・`TlsFree`)。値はゲストのスレッド環境にあり、ここは使っている番号だけを持つ。Windows 実機との
//! 照合は sake の guest/tls.c の縦断試験。

use sake_ordered::BTreeSet;
use sake_save::Save;

/// スレッド環境の中と、追加の欄に分かれて置く、番号ごとの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 番号。
    pub index: u32,
    /// 欄の幅。
    pub width: u32,
}

impl Field {
    /// スレッド環境の中の欄の並びの先頭 `slots` からの番地。
    ///
    /// # 契約
    /// - 後: `slots + index * width` (2^32 を法とする) @test(tests::fields_are_evenly_spaced)
    #[must_use]
    pub const fn direct(self, slots: u32) -> u32 {
        slots.wrapping_add(self.index.wrapping_mul(self.width))
    }

    /// 追加の欄の中の位置。`direct` はスレッド環境の中に置ける欄の数。
    ///
    /// # 契約
    /// - 前: `index >= direct` @caller
    /// - 後: `(index - direct) * width` (2^32 を法とする) @test(tests::fields_are_evenly_spaced)
    #[must_use]
    pub const fn expanded(self, direct: u32) -> u32 {
        self.index.wrapping_sub(direct).wrapping_mul(self.width)
    }
}

pub mod calls;
#[cfg(test)]
mod tests;

/// 番号の数 (直接の欄 64 と追加の欄 1024)。
pub const INDEXES: u32 = 1088;

/// 使っている番号。
#[derive(Debug, Default, Save)]
pub struct Slots {
    used: BTreeSet<u32>,
}

impl Slots {
    /// 使っていない最も小さい番号を使う。
    ///
    /// # 契約
    /// - 拒む: [`INDEXES`] の番号が全て使われていれば `None`
    /// - 後: 使っていなかった最も小さい番号 @test(calls_match_the_flag_table)
    pub fn take(&mut self) -> Option<u32> {
        // 小さい順に並ぶので、数とずれる所が初めの空き。
        let index = (0..INDEXES).zip(&self.used).find(|(index, used)| index != *used);
        let index = index.map(|(index, _)| index).or_else(|| u32::try_from(self.used.len()).ok().filter(|next| *next < INDEXES))?;
        self.used.insert(index);
        Some(index)
    }

    /// 番号 `index` を空ける。
    ///
    /// # 契約
    /// - 拒む: 使っていない番号は `false` で何も変えない
    /// - 後: 空けて `true` @test(calls_match_the_flag_table)
    #[must_use]
    pub fn free(&mut self, index: u32) -> bool {
        self.used.remove(&index)
    }
}
