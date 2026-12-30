//! 中身の数え方と、書いた印。

use super::*;

impl Backings {
    /// 同時に確保していたバイト数の最大。
    ///
    /// # 契約
    /// - 後: 同時に置いていたバイト数の最大 @test(backings_count_what_they_hold)
    #[must_use]
    pub const fn peak_bytes(&self) -> u64 {
        self.peak
    }

    /// 領域 `region` の中の `backing` の内容の全体を `contents` にする (長さが違えば `false`)。
    ///
    /// # 契約
    /// - 後: 置いてある実体で長さが同じなら全体を `contents` にして数え真、そうでなければ何もせず偽 @test(backings_count_what_they_hold)
    #[flux_rs::spec(fn<R>(&mut Self, &mut R, BackingId, &[u8]) -> bool)]
    pub fn fill<R: Region + ?Sized>(&mut self, region: &mut R, backing: BackingId, contents: &[u8]) -> bool {
        self.layout.locate(backing).is_some_and(|(_, len)| len == len64(contents.len())) && self.write(region, backing, 0, contents)
    }

    /// `backing` の `offset` から `len` バイトを書いたことを数える。
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, u64))]
    pub(in crate::mem) fn wrote(&mut self, backing: BackingId, offset: u64, len: u64) {
        if len == 0 {
            return;
        }
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        for page in (offset >> PAGE_BITS)..=last {
            let count = self.writes.entry((backing, page)).or_insert(0);
            *count = count.saturating_add(1);
            self.writes_changed = self.writes_changed.wrapping_add(1);
            if self.watched.binary_search(&(backing, page)).is_ok() {
                self.watch_epoch = self.watch_epoch.saturating_add(1);
            }
        }
    }

    /// `backing` の `offset` から `len` バイトにかかる頁の書き込みの数の和。
    pub(in crate::mem) fn written(&self, backing: BackingId, offset: u64, len: u64) -> u64 {
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        self.writes.range((backing, offset >> PAGE_BITS)..=(backing, last)).map(|(_, count)| *count).fold(0, u64::saturating_add)
    }

    /// 置いてある実体の数。
    ///
    /// # 契約
    /// - 後: 置いてある実体の数 @test(backings_count_what_they_hold)
    #[must_use]
    pub fn len(&self) -> usize {
        self.layout.len()
    }

    /// 置けずに kome の回収を待っている実体の数。
    ///
    /// # 契約
    /// - 後: 台帳で置けなかったものの数 @test(an_unplaced_backing_waits_for_its_reclaim)
    #[must_use]
    pub fn unplaced(&self) -> usize {
        self.ledger.values().filter(|content| **content == Content::Unplaced).count()
    }

    /// 台帳が空か (置いてある実体も、回収を待つ置けなかった実体も無い)。
    ///
    /// # 契約
    /// - 後: 台帳に項目が一つも無ければ真 @test(backings_count_what_they_hold) @test(an_unplaced_backing_waits_for_its_reclaim)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.ledger.is_empty()
    }

    /// 確保してあるバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いてある実体のバイト数の合計 @test(backings_count_what_they_hold)
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.total
    }
}
