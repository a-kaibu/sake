//! GDEF の組の読み方の試験。

use proptest::prelude::*;

use super::is_mark;

/// GDEF のグリフの組の、並びの形と範囲の形。
#[test]
fn marks_are_read_from_their_table() {
    let table = |classes: &[u16]| [1, 0, 6].iter().chain(classes).flat_map(|word| word.to_be_bytes()).collect::<Vec<u8>>();
    let listed = table(&[1, 10, 3, 1, 3, 2]);
    assert_eq!([9, 10, 11, 12, 13].map(|glyph| is_mark(&listed, glyph)), [false, false, true, false, false].map(Some));
    let ranged = table(&[2, 2, 5, 6, 3, 8, 9, 1]);
    assert_eq!([4, 5, 6, 7, 8].map(|glyph| is_mark(&ranged, glyph)), [false, true, true, false, false].map(Some));
    assert_eq!((is_mark(&[0, 1, 0, 0, 0, 0], 3), is_mark(&[0, 1, 0, 0], 3), is_mark(&table(&[2, 1]), 3)), (Some(false), None, None));
}

/// グリフの組の表 `classes` を持つ GDEF の表。
fn gdef(classes: &[u16]) -> Vec<u8> {
    [1u16, 0, 6].iter().chain(classes).flat_map(|word| word.to_be_bytes()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 並びの形の表は、置いた組を読み戻す。
    #[test]
    fn listed_classes_are_read_back(start in 0u16..20, classes in prop::collection::vec(0u16..5, 0..8), glyph in 0u16..32) {
        let table = gdef(&[[1, start, u16::try_from(classes.len()).unwrap()].as_slice(), &classes].concat());
        let held = glyph.checked_sub(start).and_then(|index| classes.get(usize::from(index))).copied();
        prop_assert_eq!(is_mark(&table, glyph), Some(held == Some(3)));
    }

    /// 範囲の形の表は、置いた範囲を読み戻す。
    #[test]
    fn ranged_classes_are_read_back(ranges in prop::collection::vec((0u16..4, 0u16..4, 0u16..5), 0..5), glyph in 0u16..40) {
        let mut at = 0_u16;
        let ranges: Vec<(u16, u16, u16)> = ranges.into_iter().map(|(gap, length, class)| {
            let first = at.saturating_add(gap);
            at = first.saturating_add(length).saturating_add(1);
            (first, first.saturating_add(length), class)
        }).collect();
        let mut words = vec![2, u16::try_from(ranges.len()).unwrap()];
        words.extend(ranges.iter().flat_map(|(first, last, class)| [*first, *last, *class]));
        let held = ranges.iter().find(|(first, last, _)| (*first..=*last).contains(&glyph)).map(|(_, _, class)| *class);
        prop_assert_eq!(is_mark(&gdef(&words), glyph), Some(held == Some(3)));
    }

    /// 切れた表や乱れた表でも止まらない。
    #[test]
    fn broken_tables_are_refused_or_answered(table in prop::collection::vec(any::<u8>(), 0..40), glyph in any::<u16>()) {
        std::hint::black_box(is_mark(&table, glyph));
    }
}
