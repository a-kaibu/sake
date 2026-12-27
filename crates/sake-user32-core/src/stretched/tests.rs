use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_geom::Point;

use super::{DRAWN, source};

proptest! {
    #[test]
    fn a_small_icon_is_doubled(x in 0..DRAWN, y in 0..DRAWN) {
        let at = Point { x, y };
        prop_assert_eq!(source(at, DRAWN), Some(at));
        let small = source(at, 16);
        prop_assert!(small.is_some_and(|small| small.x == x / 2 && small.y == y / 2));
        prop_assert_eq!(source(at, 48), None);
    }
}
