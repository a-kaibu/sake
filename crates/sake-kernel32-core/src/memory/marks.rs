//! kome の権限だけでは表せない、確定したページごとの印。
//!
//! x86 のページは実行だけを許すことができないので、PAGE_EXECUTE のページは PAGE_EXECUTE_READ と同じに読めて走り、
//! `VirtualQuery` の答えだけが違う (guest/othermem.golden の page protection=0x00000010)。`VirtualLock` で留めたことは
//! `VirtualUnlock` の答えにだけ現れる (同 lock・unlock)。どちらもページの権限を変えるか返すと変わるので、
//! kernel32 の権限と確保の口だけが [`Marks::changed`] と [`Marks::forget`] で知らせる。

use std::ops::Range;
use sake_ordered::BTreeSet;
use sake_save::Save;

use super::pages::{PAGE, Pages};

/// 一つのプロセスが一度に留められるページの数 (初めの作業集合の大きさで決まる。guest/othermem.golden の lock limit)。
const LOCKED_LIMIT: usize = 44;

/// ページごとの印。中の番地はページの先頭。
#[derive(Debug, Default, Save)]
pub struct Marks {
    /// PAGE_EXECUTE のページ。
    #[save(1)]
    execute: BTreeSet<u32>,
    /// VirtualLock で留めたページ。
    #[save(2)]
    locked: BTreeSet<u32>,
}

/// 変えた後の権限のうち、印に響く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// PAGE_EXECUTE にした。
    pub execute: bool,
    /// 触ると例外になる権限 (PAGE_NOACCESS か見張りあり) にした。
    pub faults: bool,
}

impl Marks {
    /// `pages` の権限を変えた。
    ///
    /// # 契約
    /// - 後: `pages` の実行だけの印は `execute` のときだけ付く。`faults` なら、留めたページではなくなる (guest/othermem.golden の unlock_protected・unlock_noaccess) @test(marks_follow_the_protection)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages, Changed))]
    pub fn changed(&mut self, pages: Pages, Changed { execute, faults }: Changed) {
        clear(&mut self.execute, pages);
        if execute {
            fill(&mut self.execute, pages);
        }
        if faults {
            clear(&mut self.locked, pages);
        }
    }

    /// `pages` を返した。
    ///
    /// # 契約
    /// - 後: `pages` には印が無い (guest/othermem.golden の unlock_decommitted・unlock_again) @test(marks_follow_the_protection)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Pages))]
    pub fn forget(&mut self, pages: Pages) {
        clear(&mut self.execute, pages);
        clear(&mut self.locked, pages);
    }

    /// `range` の先頭のページが PAGE_EXECUTE かと、それが変わる番地 (`range` の終わりで切る)。
    ///
    /// # 契約
    /// - 前: `range` はページの境で、空でない @caller
    /// - 後: 先頭の印と、印の有無が先頭と違う最初のページの先頭と終わりの小さい方 @test(marks_follow_the_protection)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub fn execute_run(&self, &Range { start: at, end }: &Range<u32>) -> (bool, u32) {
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
    pub fn lock(&mut self, pages: Pages) -> bool {
        let held = self.locked.range(pages.first..pages.end).count();
        let asked = sake_num::host_len(pages.len() / PAGE);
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
    pub fn unlock(&mut self, pages: Pages) -> bool {
        if self.locked.range(pages.first..pages.end).count() != sake_num::host_len(pages.len() / PAGE) {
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
mod tests;
