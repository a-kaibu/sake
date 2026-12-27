use super::{Span, Stretched, whole_rect};
use proptest::prelude::*;
use sake_vector::real::Real;

proptest! {
    #[test]
    fn the_same_size_copies_each_pixel(side in 1u32..5000, offset in 0u32..5000) {
        let want = (offset < side).then_some(offset);
        prop_assert_eq!(Stretched { source: side, dest: side }.nearest(i64::from(offset)), want);
    }

    #[test]
    fn the_nearest_pixel_is_inside_and_does_not_go_back(source in 1u32..2000, dest in 1u32..2000, offset in 0i64..2000) {
        let stretched = Stretched { source, dest };
        let (here, next) = (stretched.nearest(offset), stretched.nearest(offset.saturating_add(1)));
        prop_assert!(here.is_none_or(|at| at < source));
        if let (Some(here), Some(next)) = (here, next) {
            prop_assert!(here <= next);
        }
    }

    #[test]
    fn outside_the_drawn_side_nothing_is_read(source in 1u32..100, dest in 1u32..100, offset in -100i64..0) {
        prop_assert_eq!(Stretched { source, dest }.nearest(offset), None);
    }

    #[test]
    fn a_span_starts_reading_at_its_corner(corner in -100i32..100, pixel in 0u32..300, side in 1u32..100) {
        let span = Span { corner, stretched: Stretched { source: side, dest: side } };
        let want = i64::from(pixel).checked_sub(i64::from(corner)).and_then(|offset| u32::try_from(offset).ok()).filter(|at| *at < side);
        prop_assert_eq!(span.source_of(pixel), want);
    }

    #[test]
    fn only_whole_rectangles_are_taken(rect in proptest::array::uniform4(-1000i32..1000)) {
        prop_assert_eq!(whole_rect(rect.map(Real::from_int)), Some(rect));
        prop_assert_eq!(whole_rect(rect.map(|value| Real::from_int(value) + Real::HALF)), None);
    }
}

/// 7 画素を 10 画素に伸ばすと、ちょうど半分に見える 5 番目の画素は、固定小数点の進みが小さいので手前を取る。
#[test]
fn a_tie_is_decided_by_the_fixed_point_step() {
    let stretched = Stretched { source: 7, dest: 10 };
    assert_eq!((0..10).map(|at| stretched.nearest(at)).collect::<Vec<_>>(), [0, 1, 1, 2, 3, 3, 4, 5, 6, 6].map(Some));
}
