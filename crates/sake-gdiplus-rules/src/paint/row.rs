//! 一行の塗りの、触れる列と、行の写しの中の位置。

use std::ops::Range;

/// 一行のうち、読んで書き戻す列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touched(pub Range<u32>);

impl Touched {
    /// 列の数。
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.0.end.wrapping_sub(self.0.start)
    }

    /// 塗る最初の列 `column` が、始めの列から何列目か。
    #[must_use]
    pub const fn before(&self, column: u32) -> u32 {
        column.wrapping_sub(self.0.start)
    }

    /// 位置 `left` から並ぶ値のうち、始めの列より前にある数。始めの列が `left` より前なら `None`。
    #[must_use]
    pub fn past(&self, left: i64) -> Option<usize> {
        usize::try_from(i64::from(self.0.start).saturating_sub(left)).ok()
    }
}

/// 塗る画素の、散らす表の中の位置を決める値。
#[derive(Clone, Copy, Debug)]
pub struct Scattered {
    /// 表の原点。
    pub origin: [u32; 2],
    /// 画素の列。
    pub column: u32,
    /// 画素の行。
    pub line: u32,
}

impl Scattered {
    /// 原点から数えた (列, 行)。
    #[must_use]
    pub const fn phase(self) -> (u32, u32) {
        let [left, top] = self.origin;
        (self.column.wrapping_sub(left), self.line.wrapping_sub(top))
    }
}

/// 行の写しの、番地 `at` から `len` バイトの所。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 始めの番地。
    pub at: u32,
    /// バイト数。
    pub len: usize,
}

impl Slot {
    /// 写しの中の範囲。終わりが数えられなければ `None`。
    #[must_use]
    pub fn range(self) -> Option<Range<usize>> {
        let start = usize::try_from(self.at).ok()?;
        start.checked_add(self.len).map(|end| start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::{Scattered, Slot, Touched};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn the_painted_columns_lie_inside_the_touched_ones(start in 0u32..10_000, before in 0u32..100, after in 0u32..100) {
            let column = start.wrapping_add(before);
            let touched = Touched(start..column.wrapping_add(after));
            prop_assert_eq!(touched.before(column), before);
            prop_assert_eq!(touched.count(), before.wrapping_add(after));
            let past = touched.past(i64::from(start).wrapping_sub(i64::from(before)));
            prop_assert_eq!(past, usize::try_from(before).ok());
            prop_assert_eq!(touched.past(i64::from(start).wrapping_add(1)), None);
        }

        #[test]
        fn a_slot_is_as_long_as_asked_and_the_phase_counts_from_the_origin(at in any::<u32>(), len in 0usize..4096, origin in any::<[u32; 2]>(), column in any::<u32>(), line in any::<u32>()) {
            let range = Slot { at, len }.range();
            let found = range.map(|range| (u64::try_from(range.start).ok(), range.len()));
            prop_assert_eq!(found, Some((Some(u64::from(at)), len)));
            let (across, down) = Scattered { origin, column, line }.phase();
            let [left, top] = origin;
            prop_assert_eq!((across.wrapping_add(left), down.wrapping_add(top)), (column, line));
        }
    }
}
