use proptest::prelude::*;
use sake_geom::Point;

use super::*;

proptest! {
    #[test]
    fn children_are_placed_from_the_parent(left in any::<i32>(), top in any::<i32>(), x in any::<u32>(), y in any::<u32>(), cx in any::<u32>(), cy in any::<u32>()) {
        let got = placed(Point { x: left, y: top }, Asked { x, y, cx, cy });
        let refused = cx >= 0x8000_0000 || cy >= 0x8000_0000 || x == 0x8000_0000 || y == 0x8000_0000;
        prop_assert_eq!(got.is_none(), refused);
        if let Some(rect) = got {
            prop_assert_eq!(rect.left, left.wrapping_add(x.cast_signed()));
            prop_assert_eq!(rect.top, top.wrapping_add(y.cast_signed()));
            prop_assert_eq!(rect.right.wrapping_sub(rect.left), cx.cast_signed());
            prop_assert_eq!(rect.bottom.wrapping_sub(rect.top), cy.cast_signed());
        }
    }

    #[test]
    fn born_children_keep_no_negative_size(left in any::<i32>(), top in any::<i32>(), x in any::<u32>(), y in any::<u32>(), cx in any::<u32>(), cy in any::<u32>()) {
        let rect = born(Point { x: left, y: top }, Asked { x, y, cx, cy });
        prop_assert_eq!(rect.left, left.wrapping_add(x.cast_signed()));
        prop_assert_eq!(rect.top, if y == 0x8000_0000 { -32768 } else { top.wrapping_add(y.cast_signed()) });
        prop_assert_eq!(rect.right.wrapping_sub(rect.left), cx.cast_signed().max(0));
        prop_assert_eq!(rect.bottom.wrapping_sub(rect.top), cy.cast_signed().max(0));
    }

    #[test]
    fn defaults_replace_pairs(x in any::<u32>(), y in any::<u32>(), cx in any::<u32>(), cy in any::<u32>()) {
        for (x, cx) in [(x, cx), (0x8000_0000, 0x8000_0000)] {
            let got = defaulted(Asked { x, y, cx, cy });
            prop_assert_eq!((got.x, got.y), if x == 0x8000_0000 { (0, 0) } else { (x, y) });
            prop_assert_eq!((got.cx, got.cy), if cx == 0x8000_0000 { (0, 0) } else { (cx, cy) });
        }
    }

    #[test]
    fn the_notification_packs_the_id(message in any::<u32>(), id in any::<u32>()) {
        let got = notification(Notice { message, id });
        prop_assert_eq!(got & 0xFFFF, message & 0xFFFF);
        prop_assert_eq!(got >> 16, id & 0xFFFF);
    }
}
