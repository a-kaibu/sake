//! 長方形をまとめて足す関数の性質。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use super::*;

proptest! {
    #[test]
    fn rectangles_are_added_one_by_one(rects in prop::collection::vec((0_u32..50, 0_u32..50, 0_u32..50, 0_u32..50), 1..4)) {
        let mut world = World::new();
        let path = world.new_path(0);
        let mut expected = Path::new(0);
        for (at, &(x, y, width, height)) in (0_u32..).zip(&rects) {
            let place = [x, y, width, height].map(|value| Real::from_int(value.cast_signed()));
            prop_assert_eq!(expected.add_rectangle(place, Arithmetic::Nearest), Status::Ok);
            for (index, value) in (0_u32..).zip([x, y, width, height]) {
                let place = Va::new(BASE.wrapping_add(at.wrapping_mul(16)).wrapping_add(index.wrapping_mul(4)));
                prop_assert_eq!(world.memory.guest().write(place, &value.to_le_bytes()), Ok(()));
            }
        }
        let count = DataLength(u32::try_from(rects.len()).map_err(|_| TestCaseError::fail("多すぎる"))?);
        let rects = Va::new(BASE);
        prop_assert_eq!(add_path_rectangles_i(world.state(true), (path, rects, count)), Ok(status(Status::Ok)));
        prop_assert_eq!(bits(&world.path(path)), bits(&expected));
        prop_assert_eq!(add_path_rectangles(world.state(true), (path, rects, DataLength(0))), Ok(status(Status::InvalidParameter)));
    }
}
