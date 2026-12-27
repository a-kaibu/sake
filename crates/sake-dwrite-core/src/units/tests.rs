//! 単位の位置の計算の試験。

use super::{Origin, Reach, is_selector};
use proptest::prelude::*;

proptest! {
    #[test]
    fn the_reach_holds_the_rest_of_the_window(window in proptest::collection::vec(any::<u16>(), 0..8), length in 0_usize..20, from in 0_usize..20, at in 0_usize..20) {
        match (Reach { length, from, at }).held(&window) {
            None => prop_assert!(at >= length),
            Some((left, held)) => {
                prop_assert_eq!(left, length.strict_sub(at));
                let expected: Vec<u16> = window.iter().copied().skip(at.checked_sub(from).unwrap_or(window.len())).collect();
                prop_assert_eq!(held, expected.as_slice());
            }
        }
    }

    #[test]
    fn a_position_is_counted_from_the_origin(origin in 0_u32..1000, by in 0_u32..1000) {
        prop_assert_eq!(Origin(origin).at(by), origin.strict_add(by));
    }

    #[test]
    fn the_basic_multilingual_selectors_are_one_run(point in 0xFE00_u32..=0xFE0F) {
        prop_assert!(is_selector(point));
    }
}
