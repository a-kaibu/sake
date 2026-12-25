//! kome の権限だけでは表せない、確定したページごとの印。
//!
//! x86 のページは実行だけを許すことができないので、PAGE_EXECUTE のページは PAGE_EXECUTE_READ と同じに読めて走り、
//! `VirtualQuery` の答えだけが違う (guest/othermem.golden の page protection=0x00000010)。`VirtualLock` で留めたことは
//! `VirtualUnlock` の答えにだけ現れる (同 lock・unlock)。どちらもページの権限を変えるか返すと変わるので、
//! [`super::Windows`] の権限と確保の口だけが [`Marks::changed`] と [`Marks::forget`] で知らせる。

use sake_save::Save;
use std::collections::BTreeSet;

use kome::Prot;

use super::Pages;
use crate::guest::PAGE;

/// 一つのプロセスが一度に留められるページの数 (初めの作業集合の大きさで決まる。guest/othermem.golden の lock limit)。
const LOCKED_LIMIT: usize = 44;

/// ページごとの印。中の番地はページの先頭。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Marks {
    /// PAGE_EXECUTE のページ。
    #[save(1)]
    execute: BTreeSet<u32>,
    /// VirtualLock で留めたページ。
    #[save(2)]
    locked: BTreeSet<u32>,
}

impl Marks {
    /// `pages` の権限を `prot` にした (`execute` なら PAGE_EXECUTE)。
    ///
    /// # 契約
    /// - 後: `pages` の実行だけの印は `execute` のときだけ付く。触れない権限か見張りのある権限なら、留めたページではなくなる (guest/othermem.golden の unlock_protected・unlock_noaccess) @test(marks_follow_the_protection)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages, Prot, bool))]
    pub(super) fn changed(&mut self, pages: Pages, prot: Prot, execute: bool) {
        clear(&mut self.execute, pages);
        if execute {
            fill(&mut self.execute, pages);
        }
        if prot == Prot::NONE || prot.is_guarded() {
            clear(&mut self.locked, pages);
        }
    }

    /// `pages` を返した。
    ///
    /// # 契約
    /// - 後: `pages` には印が無い (guest/othermem.golden の unlock_decommitted・unlock_again) @test(marks_follow_the_protection)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages))]
    pub(super) fn forget(&mut self, pages: Pages) {
        clear(&mut self.execute, pages);
        clear(&mut self.locked, pages);
    }

    /// ページ `at` が PAGE_EXECUTE かと、それが変わる番地 (`end` で切る)。
    ///
    /// # 契約
    /// - 前: `at` と `end` はページの先頭で `at < end` @caller
    /// - 後: `at` の印と、印の有無が `at` と違う最初のページの先頭と `end` の小さい方 @test(marks_follow_the_protection)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    pub(super) fn execute_run(&self, at: u32, end: u32) -> (bool, u32) {
        let mut next = at;
        for &marked in self.execute.range(at..end) {
            if marked != next {
                return if next == at { (false, marked) } else { (true, next) };
            }
            next = marked.wrapping_add(PAGE);
        }
        if next == at { (false, end) } else { (true, next) }
    }

    /// `pages` を留める。
    ///
    /// # 契約
    /// - 拒む: 留めたページが合わせて [`LOCKED_LIMIT`] を超えるなら、何も留めずに偽
    /// - 後: `pages` は全て留めたページ。二度留めても一度と同じ (guest/othermem.golden の lock・unlock) @test(locks_are_counted_by_page)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages) -> bool)]
    pub(super) fn lock(&mut self, pages: Pages) -> bool {
        let held = self.locked.range(pages.first..pages.end).count();
        let asked = crate::guest::host_len(pages.len() / PAGE);
        if self.locked.len().saturating_sub(held).saturating_add(asked) > LOCKED_LIMIT {
            return false;
        }
        fill(&mut self.locked, pages);
        true
    }

    /// `pages` を留めるのをやめる。
    ///
    /// # 契約
    /// - 拒む: 留めていないページが一つでもあれば、何も変えずに偽
    /// - 後: `pages` は全て留めたページではない @test(locks_are_counted_by_page)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages) -> bool)]
    pub(super) fn unlock(&mut self, pages: Pages) -> bool {
        if self.locked.range(pages.first..pages.end).count() != crate::guest::host_len(pages.len() / PAGE) {
            return false;
        }
        clear(&mut self.locked, pages);
        true
    }
}

/// `set` に `pages` を足す。
///
/// # 契約
/// - 後: `set` に `pages` の全てのページの先頭がある @test(marks_follow_the_protection)
/// - 変える: set
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut BTreeSet<u32>, Pages))]
fn fill(set: &mut BTreeSet<u32>, pages: Pages) {
    let mut at = pages.first;
    while at < pages.end {
        set.insert(at);
        at = at.saturating_add(PAGE);
    }
}

/// `set` から `pages` を除く。
///
/// # 契約
/// - 後: `set` に `pages` のページが無い @test(marks_follow_the_protection)
/// - 変える: set
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut BTreeSet<u32>, Pages))]
fn clear(set: &mut BTreeSet<u32>, pages: Pages) {
    let mut after = set.split_off(&pages.first);
    set.append(&mut after.split_off(&pages.end));
}

#[cfg(test)]
mod tests {
    use super::{LOCKED_LIMIT, Marks, Pages};
    use kome::Prot;

    /// 始めの番地とページの数から。
    fn pages(first: u32, count: u32) -> Pages {
        Pages { first, end: first.saturating_add(count.saturating_mul(0x1000)) }
    }

    #[test]
    fn marks_follow_the_protection() {
        let mut marks = Marks::default();
        marks.changed(pages(0x2000, 2), Prot::READ_EXECUTE, true);
        assert_eq!([marks.execute_run(0x1000, 0x9000), marks.execute_run(0x2000, 0x9000), marks.execute_run(0x3000, 0x4000), marks.execute_run(0x4000, 0x9000)], [(false, 0x2000), (true, 0x4000), (true, 0x4000), (false, 0x9000)]);
        assert!(marks.lock(pages(0x2000, 3)));
        marks.changed(pages(0x2000, 1), Prot::READ_EXECUTE, false);
        assert_eq!(marks.execute_run(0x2000, 0x9000), (false, 0x3000));
        marks.changed(pages(0x3000, 1), Prot::READ_WRITE.guarded(), false);
        assert!(!marks.unlock(pages(0x2000, 3)));
        marks.forget(pages(0x4000, 1));
        assert_eq!([marks.unlock(pages(0x2000, 1)), marks.unlock(pages(0x3000, 1)), marks.unlock(pages(0x4000, 1))], [true, false, false]);
    }

    #[test]
    fn locks_are_counted_by_page() {
        let mut marks = Marks::default();
        let limit = u32::try_from(LOCKED_LIMIT).expect("小さい数");
        assert!(!marks.lock(pages(0x1000, limit + 1)));
        assert!(marks.lock(pages(0x1000, limit)));
        assert!(marks.lock(pages(0x1000, limit)));
        assert!(!marks.lock(pages(0x100_0000, 1)));
        assert!(!marks.unlock(pages(0x1000, limit + 1)));
        assert!(marks.unlock(pages(0x1000, 1)));
        assert!(!marks.unlock(pages(0x1000, 1)));
        assert!(marks.lock(pages(0x100_0000, 1)));
    }
}
