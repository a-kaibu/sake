//! 進み具合の棒の矩形の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn only_measured_heights_have_a_width(left in -100i64..100, width in -5i64..200, height in 0i64..60) {
        let area = Area { left, top: 0, right: left.saturating_add(width), bottom: height };
        prop_assert_eq!(bar_width(area), (width > 0 && (10..=48).contains(&height)).then_some(width));
    }

    #[test]
    fn the_inside_is_within_the_area(width in 3i64..200, height in 10i64..48) {
        let area = Area { left: 0, top: 0, right: width, bottom: height };
        let inner = inside(area, margins(width));
        prop_assert!(inner.left >= area.left && inner.right <= area.right && inner.top == 1 && inner.bottom < height);
        prop_assert!(inner.left < inner.right);
    }
}
