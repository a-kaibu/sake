use proptest::prelude::*;

use super::{Stops, average, placed, split, total};

proptest! {
    /// 区切りはタブを含まず、タブで繋ぐと元の並びに戻る。
    #[test]
    fn joining_the_segments_restores_the_text(bytes in proptest::collection::vec(prop_oneof![Just(9_u8), any::<u8>()], 0..12)) {
        let segments = split(bytes.clone());
        prop_assert!(segments.iter().all(|segment| !segment.contains(&9)));
        prop_assert_eq!(segments.join(&9), bytes);
    }

    /// 和は 64 ビットで足した値と同じで、32 ビットに収まらなければ無い。
    #[test]
    fn the_total_is_the_sum_of_the_widths(widths in proptest::collection::vec(any::<i32>(), 0..2)) {
        let wide = widths.iter().fold(0_i64, |sum, width| sum.saturating_add(i64::from(*width)));
        prop_assert_eq!(total(&widths), i32::try_from(wide).ok());
    }

    /// 平均の幅は、和を 26 で割って 1 を足し 2 で割った数。
    #[test]
    fn the_average_rounds_half_of_the_alphabet(sum in 0_i32..10_000) {
        let rounded = sum.checked_div(26).and_then(|half| half.checked_add(1)).and_then(|count| count.checked_div(2));
        prop_assert_eq!(average(sum), rounded);
        prop_assert_eq!(average(sum.saturating_neg().saturating_sub(1)), None);
    }

    /// 後の区切りは前の終わりより左から始まらず、終わりは文字の幅だけ先。
    #[test]
    fn the_segments_never_overlap(widths in proptest::collection::vec(0_i32..80, 1..6), at in proptest::collection::vec(-200_i32..200, 0..4), origin in -50_i32..150, every in 8_i32..80, x in -20_i32..100) {
        prop_assume!(at.len() != 1 || at.first() != Some(&0));
        let stops = Stops { at: &at, origin, every };
        let Ok(places) = placed(&widths, stops, x) else { return Err(TestCaseError::fail("置けない")) };
        prop_assert_eq!(places.len(), widths.len());
        prop_assert_eq!(places.first().map(|place| place.start), Some(x));
        for (place, width) in places.iter().zip(&widths) {
            prop_assert_eq!(place.end.checked_sub(place.start), Some(*width));
        }
        for pair in places.windows(2) {
            let [before, after] = pair else { return Err(TestCaseError::fail("二つでない")) };
            prop_assert!(after.start >= before.end);
        }
    }
}
