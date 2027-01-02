//! 成分の等しさと並び順。畳んだ時期は値の違いではないので見ない。

use super::Cell;

impl Cell {
    /// 値を表す欄。
    ///
    /// # 契約
    /// - 後: 畳んだ時期を除いた欄 @test(when_a_word_folded_is_not_its_identity)
    const fn identity(self) -> (super::Base, bool, bool) {
        (self.base, self.negative, self.absolute)
    }
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl Eq for Cell {}

impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Cell {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.identity().cmp(&other.identity())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn when_a_word_folded_is_not_its_identity(word in any::<u32>()) {
            let cell = Cell::word(word);
            prop_assert_eq!(Cell { late: true, ..cell }, cell);
        }
    }
}
