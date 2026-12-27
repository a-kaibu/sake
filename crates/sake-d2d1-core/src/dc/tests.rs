use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};
use sake_vector::form::{BGRA, Format, PREMULTIPLIED};
use sake_vector::image::Image;

use super::{Bound, Overlap, Shared, Side, bound, covered, overlap};

#[test]
fn an_inverted_rectangle_is_bound_as_the_upright_one() {
    assert_eq!(bound(Rect { left: 6, top: 5, right: 2, bottom: 1 }), Bound { origin: Point { x: 2, y: 1 }, pixels: Size { width: 4, height: 4 } });
    assert_eq!(bound(Rect { left: 3, top: 3, right: 3, bottom: 6 }), Bound { origin: Point { x: 3, y: 3 }, pixels: Size { width: 0, height: 3 } });
}

proptest! {
    #[test]
    fn bound_is_the_same_for_either_direction(left in -99i32..99, top in -99i32..99, right in -99i32..99, bottom in -99i32..99) {
        let turned = bound(Rect { left: right, top: bottom, right: left, bottom: top });
        prop_assert_eq!(bound(Rect { left, top, right, bottom }), turned);
    }

    #[test]
    fn overlap_stays_inside_both(origin in -100i32..100, moved in -100i64..100, length in 0u32..100, surface in 0u32..100) {
        let found = overlap(Side { origin, moved, length, surface });
        let first = i64::from(origin).saturating_add(moved);
        let expected = (0..i64::from(length)).filter(|at| (0..i64::from(surface)).contains(&first.saturating_add(*at))).count();
        prop_assert_eq!(usize::try_from(found.count), Ok(expected));
        if found.count > 0 {
            prop_assert_eq!(first.saturating_add(i64::from(found.target)), i64::from(found.surface));
        }
    }

    #[test]
    fn covered_needs_a_rectangle_holding_the_point(x in -9i64..9, y in -9i64..9, left in -9i64..9, top in -9i64..9) {
        let (right, bottom) = (left.saturating_add(3), top.saturating_add(3));
        let inside = x >= left && x < right && y >= top && y < bottom;
        prop_assert_eq!(covered(&[Rect { left, top, right, bottom }], Point { x, y }), inside);
    }

    #[test]
    fn storing_what_was_loaded_changes_nothing(values in proptest::collection::vec(any::<u32>(), 12), left in 0u32..3, count in 0u32..2) {
        let across = Overlap { surface: left, target: 0, count };
        let down = Overlap { surface: 1, target: 0, count: 3 };
        let shared = Shared { across, down, width: 4 };
        let mut image = Image::new([2, 3], Format { code: BGRA, alpha: PREMULTIPLIED }).ok_or_else(|| TestCaseError::fail("image"))?;
        shared.load(&mut image, &values);
        let mut after = values.clone();
        shared.store(&image, &mut after, &[Rect { left: 0, top: 0, right: 9, bottom: 9 }]);
        prop_assert_eq!(after, values);
        prop_assert_eq!(shared.rows(), 1..4);
        prop_assert_eq!(shared.is_empty(), count == 0);
    }
}
