//! イメージの書くまでの写しのページの表 ([`crate::copies::Copies`]) への口。

use kome::{BackingId, ProcessId};

use super::Backings;
use crate::copies::Copies;

impl Backings {
    /// 写しのページの表 (`VirtualQuery` が読む)。
    ///
    /// # 契約
    /// - 後: 写しのページの表 @test(sake::guests imgwrite::the_default_host_matches_windows)
    #[must_use]
    pub const fn copies(&self) -> &Copies {
        &self.copies
    }

    /// `process` の、基底 `base`・内容の実体 `backing` のイメージの書くまでの写しのページ (立ったビット) を覚える。
    ///
    /// # 契約
    /// - 前: 立ったビットのページはイメージの置いたページ @caller
    /// - 後: そのページは書いていない写し @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 変える: self.copies
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, ProcessId, BackingId, u32, Vec<u64>))]
    pub fn defer_copies(&mut self, process: ProcessId, backing: BackingId, base: u32, unwritten: Vec<u64>) {
        self.copies.defer(process, backing, base, unwritten);
    }
}
