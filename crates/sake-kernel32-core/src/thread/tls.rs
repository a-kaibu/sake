//! TLS の番号の割り当て (`TlsAlloc`・`TlsFree`)。値はゲストのスレッド環境にあり、ここは使っている番号だけを持つ。Windows 実機との
//! 照合は sake の guest/tls.c の縦断試験。

use sake_ordered::BTreeSet;
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 番号の数 (直接の欄 64 と追加の欄 1024)。
pub const INDEXES: u32 = 1088;

/// 使っている番号。
#[derive(Debug, Default, Save)]
pub struct Slots {
    #[save(1)]
    used: BTreeSet<u32>,
}

impl Slots {
    /// 使っていない最も小さい番号を使う。
    ///
    /// # 契約
    /// - 拒む: [`INDEXES`] の番号が全て使われていれば `None`
    /// - 後: 使っていなかった最も小さい番号 @test(calls_match_the_flag_table)
    pub fn take(&mut self) -> Option<u32> {
        let index = (0..INDEXES).find(|index| !self.used.contains(index))?;
        self.used.insert(index);
        Some(index)
    }

    /// 番号 `index` を空ける。
    ///
    /// # 契約
    /// - 拒む: 使っていない番号は `false` で何も変えない
    /// - 後: 空けて `true` @test(calls_match_the_flag_table)
    ///
    /// 篩型で絞らない: 番号はゲストが決める
    #[must_use]
    pub fn free(&mut self, index: u32) -> bool {
        self.used.remove(&index)
    }
}
