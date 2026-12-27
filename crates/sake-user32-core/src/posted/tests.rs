use proptest::prelude::*;
use sake_geom::Point;

use super::*;

proptest! {
    #[test]
    fn a_posted_mouse_message_carries_its_own_point(message in prop_oneof![0x1f0u32..0x220, any::<u32>()], x in any::<i16>(), y in any::<i16>(), left in any::<i32>(), top in any::<i32>(), upper in any::<u32>()) {
        let [a, b] = x.to_le_bytes();
        let [c, d] = y.to_le_bytes();
        let cursor = Point { x: left, y: top };
        let found = point(Posted { message, lparam: u64::from(upper) << 32 | u64::from(u32::from_le_bytes([a, b, c, d])) }, cursor);
        let mouse = (0x200..=0x20E).contains(&message);
        let expected = if mouse { (i32::from(x), i32::from(y)) } else { (left, top) };
        prop_assert_eq!((found.x, found.y), expected);
    }
}
