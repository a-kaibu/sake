//! 内容を置く所を変える操作と、置いてある所を調べる操作。

use std::ops::Range;
use kome::{GuestAddr, Prot, Resource};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use crate::abort::{Abort, limited, state};
use super::{Space, guest_range};

impl<R: Region> Space<'_, R> {
    /// 内容を置いてあるバイト数。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 置いてある所の長さの和 @test(filling_places_only_the_holes)
    pub fn resident(&self) -> Result<u64, Abort> {
        self.resident_between(&(0..u64::MAX))
    }

    /// `range` の、内容を置いてある所の長さの和。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 範囲の中の置いてある長さの和 @test(filling_places_only_the_holes)
    pub fn resident_between(&self, range: &Range<u64>) -> Result<u64, Abort> {
        let mut total = 0_u64;
        for placed in self.placed_between(range)? {
            total = total.saturating_add(placed.end.saturating_sub(placed.start));
        }
        Ok(total)
    }

    /// `range` の中で、内容を置いてある所を、番地の順に。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 範囲で切った、置いてある所 @test(filling_places_only_the_holes)
    pub fn placed_between(&self, &Range { start, end }: &Range<u64>) -> Result<Vec<Range<u64>>, Abort> {
        let (mut from, mut found) = (start, Vec::new());
        while let Some((first, last)) = self.placed_from(from)? {
            // 範囲が空なら、それを含む所があっても何も無い。
            let first = first.max(start);
            if first >= end {
                break;
            }
            found.push(first..last.min(end));
            if last <= from {
                break;
            }
            from = last;
        }
        Ok(found)
    }

    /// `from` を含むか、その上の、内容を置いてある最初の所 (先頭と、含まない終わり)。
    fn placed_from(&self, from: u64) -> Result<Option<(u64, u64)>, Abort> {
        let found = self.all.kernel.next_mapping(self.process, GuestAddr::new(from))?;
        Ok(found.map(|mapping| (mapping.range().start().get(), mapping.range().last().get().saturating_add(1))))
    }

    /// 空いている `start` から `end` までに、`contents` で始まり残りが 0 のページを置く。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空いていて、`contents` は範囲より長くない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、資源の上限なら `Ok(Err(資源))`
    /// - 後: 範囲は権限 `prot` で、内容は `contents` の後に 0 が続く @test(a_space_follows_a_page_map)
    /// - 失敗: 変えうる self — 実体を作った後で止まる (放した実体は kome が回収を知らせる) @test(a_space_out_of_resources_still_ends_clean)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot, &[u8]) -> Result<Result<(), Resource>, Abort>)]
    pub fn place(&mut self, range: &Range<u64>, prot: Prot, contents: &[u8]) -> Result<Result<(), Resource>, Abort> {
        // (空の範囲は、内容を作る前に断る)
        guest_range(range)?;
        let shared = match self.share(range.end.wrapping_sub(range.start))? {
            Ok(shared) => shared,
            Err(resource) => return Ok(Err(resource)),
        };
        self.write_shared(&shared, 0, contents)?;
        let placed = self.place_shared(range, prot, &shared, 0)?;
        self.release(shared)?;
        Ok(placed)
    }

    /// `range` の対応を外す。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲には何も対応していない @test(a_space_follows_a_page_map)
    /// - 失敗: 変えうる self — kome が拒めば何も変えない @test(a_space_out_of_resources_still_ends_clean)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>) -> Result<Result<(), Resource>, Abort>)]
    pub fn unmap(&mut self, range: &Range<u64>) -> Result<Result<(), Resource>, Abort> {
        let range = guest_range(range)?;
        Ok(limited(self.all.backings.unmap(&mut self.all.kernel, self.process, range))?.map(|_| ()))
    }

    /// `range` の、内容を置いてある所の権限を `prot` にする。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲の、内容を置いてある所の権限は `prot` で、内容は変わらない @test(a_space_follows_a_page_map)
    /// - 失敗: 変えうる self — 前の部分を変えた後で止まる @test(a_space_out_of_resources_still_ends_clean)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot) -> Result<Result<(), Resource>, Abort>)]
    pub fn protect(&mut self, &Range { start, end }: &Range<u64>, prot: Prot) -> Result<Result<(), Resource>, Abort> {
        let mut from = start;
        while let Some((first, last)) = self.placed_from(from)?.filter(|(first, _)| *first < end) {
            let range = guest_range(&(first.max(start)..last.min(end)))?;
            if let Err(resource) = limited(self.all.backings.protect(&mut self.all.kernel, self.process, range, prot))? {
                return Ok(Err(resource));
            }
            from = last;
        }
        Ok(Ok(()))
    }

    /// `window` の中の、`at` の周りの内容を置いていない所に、権限 `prot` の 0 のページを置く。
    ///
    /// # 契約
    /// - 前: `at` は範囲の中で、範囲はページの境 @caller
    /// - 拒む: 既に内容を置いてあれば内部の状態の誤り、資源の上限なら `Abort::Limit`、kome の失敗なら `Abort`
    /// - 後: `at` の上下の、置いてある所か範囲の端までが、権限 `prot` の 0 のページ @test(a_space_follows_a_page_map)
    /// - 失敗: 変えうる self — 実体を作った後で止まる @test(a_space_out_of_resources_still_ends_clean)
    #[flux_rs::spec(fn(&mut Self, u64, &Range<u64>, Prot) -> Result<(), Abort>)]
    pub fn populate(&mut self, at: u64, window: &Range<u64>, prot: Prot) -> Result<(), Abort> {
        let (mut start, mut end, mut from) = (window.start, window.end, window.start);
        while let Some((first, last)) = self.placed_from(from)?.filter(|(first, _)| *first < end) {
            if at < first {
                end = first;
            } else {
                start = last;
                from = last;
            }
        }
        if at < start {
            return Err(state("置いてあるページへのアクセスが、無いと言われた"));
        }
        self.place(&(start..end), prot, &[])?.map_err(Abort::Limit)
    }

    /// `range` の、まだ内容を置いていない所に、権限 `prot` の 0 のページを置く。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: 資源の上限なら `Abort::Limit`、kome の失敗なら `Abort`
    /// - 後: 範囲の全てに内容があり、置いてあった内容は変わらない @test(filling_places_only_the_holes)
    /// - 失敗: 変えうる self — 前の部分を置いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot) -> Result<(), Abort>)]
    pub fn fill(&mut self, &Range { start, end }: &Range<u64>, prot: Prot) -> Result<(), Abort> {
        let mut from = start;
        while from < end {
            let (first, last) = self.placed_from(from)?.map(|(first, last)| (first.min(end), last)).absent(Absent::NotFound, (end, end));
            if from < first {
                self.place(&(from..first), prot, &[])?.map_err(Abort::Limit)?;
            }
            from = last.max(first);
        }
        Ok(())
    }
}
