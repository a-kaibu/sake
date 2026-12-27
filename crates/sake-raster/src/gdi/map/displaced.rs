//! 装置の座標をずらした写像の性質。

use super::*;
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_displaced_map_moves_every_point((x, y) in (-1000i32..1000, -1000i32..1000), (across, down) in (-1000i32..1000, -1000i32..1000), (ox, oy) in (-100i32..100, -100i32..100)) {
        let mut map = Mapping::INITIAL;
        map.set_origin(Side::Window, Point { x: ox, y: oy });
        let by = Point { x: across, y: down };
        let [before, after] = [map, map.displaced(by)].map(|map| map.shift().unwrap());
        prop_assert_eq!(after.x, before.x.wrapping_add(i64::from(by.x)));
        prop_assert_eq!(after.y, before.y.wrapping_add(i64::from(by.y)));
        let at = Point { x, y };
        let first = map.to_device(at, Bits::Wide);
        let second = map.displaced(by).to_device(at, Bits::Wide);
        prop_assert_eq!(i64::from(second.x), i64::from(first.x).wrapping_add(i64::from(by.x)));
        prop_assert_eq!(i64::from(second.y), i64::from(first.y).wrapping_add(i64::from(by.y)));
    }
}
