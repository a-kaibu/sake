//! `NSIndexSet`。作り方は空・一つの番号・一つの範囲なので、中身は一続き。

use sake_num::{Absent, OrAbsent as _};

/// `NSNotFound`。
pub const NOT_FOUND: u64 = 0x7FFF_FFFF_FFFF_FFFF;

/// `first` から `count` 個の番号の範囲 (`NSRange`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// 最初の番号。
    pub first: u64,
    /// 番号の数。
    pub count: u64,
}

/// 番号の集合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Indexes {
    first: u64,
    count: u64,
}

impl Indexes {
    /// `run` の番号の集合。
    ///
    /// # 契約
    /// - 拒む: `NSNotFound` 以上の番号を含むものは `None` (Foundation は例外を投げる)
    /// - 後: 空はどこから始めても同じ @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub fn new(Run { first, count }: Run) -> Option<Self> {
        let end = first.checked_add(count)?;
        (end <= NOT_FOUND).then_some(if count == 0 { Self::default() } else { Self { first, count } })
    }

    /// `count`
    #[must_use]
    pub const fn count(self) -> u64 {
        self.count
    }

    /// `containsIndex:`
    ///
    /// # 契約
    /// - 後: 範囲の中だけ真 @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub fn contains(self, index: u64) -> bool {
        index.checked_sub(self.first).is_some_and(|offset| offset < self.count)
    }

    /// `firstIndex`
    ///
    /// # 契約
    /// - 後: 一番小さい番号。無ければ `NSNotFound` @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub const fn first(self) -> u64 {
        if self.count == 0 { NOT_FOUND } else { self.first }
    }

    /// `lastIndex`
    ///
    /// # 契約
    /// - 後: 一番大きい番号。無ければ `NSNotFound` @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub fn last(self) -> u64 {
        self.count.checked_sub(1).and_then(|offset| self.first.checked_add(offset)).absent(Absent::Empty, NOT_FOUND)
    }

    /// `indexGreaterThanIndex:`
    ///
    /// # 契約
    /// - 後: `index` より大きい最小の番号。無ければ `NSNotFound` @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub fn greater_than(self, index: u64) -> u64 {
        let next = index.saturating_add(1).max(self.first);
        if self.contains(next) { next } else { NOT_FOUND }
    }

    /// `indexLessThanIndex:`
    ///
    /// # 契約
    /// - 後: `index` より小さい最大の番号。無ければ `NSNotFound` @test(sake-mac-core foundation::indexes::tests::questions_match_the_numbers)
    #[must_use]
    pub fn less_than(self, index: u64) -> u64 {
        let below = index.checked_sub(1).map(|below| below.min(self.last()));
        match below {
            Some(below) if self.contains(below) => below,
            Some(_) | None => NOT_FOUND,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Indexes, NOT_FOUND, Run};

    proptest! {
        #[test]
        fn questions_match_the_numbers(first in 0_u64..20, count in 0_u64..20, index in 0_u64..50) {
            let set = Indexes::new(Run { first, count }).unwrap();
            let numbers: Vec<u64> = (first..first.saturating_add(count)).collect();
            let or_not = |found: Option<&u64>| found.copied().unwrap_or(NOT_FOUND);
            prop_assert_eq!(set.count(), u64::try_from(numbers.len()).unwrap());
            prop_assert_eq!(set.contains(index), numbers.contains(&index));
            prop_assert_eq!(set.first(), or_not(numbers.first()));
            prop_assert_eq!(set.last(), or_not(numbers.last()));
            prop_assert_eq!(set.greater_than(index), or_not(numbers.iter().find(|number| **number > index)));
            prop_assert_eq!(set.less_than(index), or_not(numbers.iter().rev().find(|number| **number < index)));
            prop_assert_eq!(Indexes::new(Run { first: NOT_FOUND, count: count.saturating_add(1) }), None);
        }
    }
}
