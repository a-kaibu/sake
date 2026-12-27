//! 展開した文字を入れ物に書く分。

use std::ops::Range;

/// 展開した文字のうち、`room` 単位の入れ物に書く分の終わり。一文字ずつ入るだけ書くが、変数の値 (`values` はその範囲) は
/// 全体が入らなければ一文字も書かず、そこで打ち切る (Windows 実機の ExpandEnvironmentStringsW)。
///
/// # 契約
/// - 後: `room` 以下で、どの値の途中でもない一番後ろの位置 @test(the_cut_never_splits_a_value)
#[must_use]
pub fn whole_before(room: usize, values: &[Range<usize>]) -> usize {
    match values.iter().find(|value| value.start < room && room < value.end) {
        Some(value) => value.start,
        None => room,
    }
}

#[cfg(test)]
mod tests {
    use super::whole_before;
    use proptest::prelude::*;

    proptest! {
        /// 切れ目は入れ物の大きさ以下で値の途中に無く、それより後ろで大きさ以下の位置はどれも値の途中にある。
        #[test]
        fn the_cut_never_splits_a_value(pieces in prop::collection::vec((0_usize..5, 0_usize..5), 0..6), room in 0_usize..60) {
            let mut at = 0_usize;
            let values: Vec<_> = pieces.iter().map(|&(gap, len)| {
                let start = at.saturating_add(gap);
                at = start.saturating_add(len);
                start..at
            }).collect();
            let inside = |place: usize| values.iter().any(|value| value.start < place && place < value.end);
            let cut = whole_before(room, &values);
            prop_assert!(cut <= room);
            prop_assert!(!inside(cut));
            prop_assert!((cut..=room).skip(1).all(inside));
        }
    }
}
