use std::collections::BTreeSet;

use proptest::prelude::*;
use sake_geom::Rect;

use super::Region;

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (-4..8, -4..8, -4..8, -4..8).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

fn region() -> impl Strategy<Value = Region> {
    proptest::collection::vec(rect(), 0..5).prop_map(|rects| rects.into_iter().fold(Region::default(), |all, rect| all.union(&Region::new(rect))))
}

/// 点を一つずつ並べた形。
fn points(region: &Region) -> BTreeSet<(i32, i32)> {
    region.rects().iter().flat_map(|rect| (rect.top..rect.bottom).flat_map(move |y| (rect.left..rect.right).map(move |x| (y, x)))).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_operations_keep_the_points_of_the_sets(first in region(), second in region()) {
        let (a, b) = (points(&first), points(&second));
        prop_assert_eq!(points(&first.union(&second)), a.union(&b).copied().collect::<BTreeSet<_>>());
        prop_assert_eq!(points(&first.intersection(&second)), a.intersection(&b).copied().collect::<BTreeSet<_>>());
        prop_assert_eq!(points(&first.subtract(&second)), a.difference(&b).copied().collect::<BTreeSet<_>>());
    }

    #[test]
    fn the_same_points_have_the_same_rectangles(first in region(), second in region()) {
        let joined = first.union(&second);
        let other_way = second.subtract(&first).union(&first);
        prop_assert_eq!(&joined, &other_way);
        let listed: usize = joined.rects().iter().map(|rect| usize::try_from(rect.right.abs_diff(rect.left).saturating_mul(rect.bottom.abs_diff(rect.top))).unwrap()).sum();
        prop_assert_eq!(listed, points(&joined).len());
    }
}
