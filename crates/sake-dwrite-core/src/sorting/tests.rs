use super::{sorted, split};
use proptest::prelude::*;

/// 長さ 1 から 8 の、三つの値の全ての並びで、分けた後は、範囲の前が軸より小さく、中が同じで、後が大きく、要素を失わない。
#[test]
fn every_small_list_splits_around_its_middle() {
    for length in 1..=8 {
        for number in 0..3usize.pow(length) {
            let given: Vec<(usize, u32)> = (0..length).map(|at| (number / 3usize.pow(at) % 3, at)).collect();
            let mut items = given.clone();
            let same = split(&mut items, &|(a, _): (usize, u32), (b, _): (usize, u32)| a < b);
            let (pivot, _) = items[same.start];
            assert!(items[..same.start].iter().all(|(value, _)| *value < pivot), "{given:?}");
            assert!(items[same.clone()].iter().all(|(value, _)| *value == pivot), "{given:?}");
            assert!(items[same.end..].iter().all(|(value, _)| *value > pivot), "{given:?}");
            items.sort_by_key(|(_, at)| *at);
            assert_eq!(items, given);
        }
    }
}

/// 32 を超える並びも、分けて差し込んだ後は小さい順。
#[test]
fn a_long_list_ends_in_order() {
    let mut items: Vec<usize> = (0..41).map(|at| at * 17 % 41 / 2).collect();
    sorted(&mut items, &|a, b| a < b);
    assert!(items.is_sorted());
}

proptest! {
    /// 弱い順序なら、どの長さでも、並べた結果は同じ要素の小さい順。
    #[test]
    fn any_list_ends_as_the_same_values_in_order(mut items in proptest::collection::vec(0..6_u8, 0..80)) {
        let mut expected = items.clone();
        expected.sort_unstable();
        sorted(&mut items, &|a, b| a < b);
        prop_assert_eq!(items, expected);
    }
}
