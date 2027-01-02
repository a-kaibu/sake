use proptest::prelude::*;
use sake_geom::{Point, Rect};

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

    #[test]
    fn bars_leave_a_small_child_alone(left in -1000i32..1000, top in -1000i32..1000, width in -3i32..40, height in -3i32..40, vertical in any::<bool>(), horizontal in any::<bool>()) {
        let client = sake_geom::Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let style = if vertical { 0x0020_0000 } else { 0 } | if horizontal { 0x0010_0000 } else { 0 };
        let found = barred(client, style);
        prop_assert_eq!(found.is_some(), width >= 0 && height >= 0);
        if let Some(inner) = found {
            let empty = width == 0 || height == 0;
            prop_assert_eq!((inner.left, inner.top), (left, top));
            prop_assert_eq!(client.right.saturating_sub(inner.right), if vertical && !empty && width >= 17 { 17 } else { 0 });
            prop_assert_eq!(client.bottom.saturating_sub(inner.bottom), if horizontal && !empty && height > 17 { 17 } else { 0 });
        }
    }
}

proptest! {
    #[test]
    fn a_child_keeps_small_clients_and_others_refuse_them(size in 0i32..40, vertical in any::<bool>(), horizontal in any::<bool>()) {
        let client = Rect { left: 0, top: 0, right: size, bottom: size };
        let style = if vertical { 0x0020_0000 } else { 0 } | if horizontal { 0x0010_0000 } else { 0 };
        let child = client_after_bars(client, style, true);
        prop_assert!(child.is_some());
        let other = client_after_bars(client, style, false);
        prop_assert_eq!(other, without_bars(client, style));
        prop_assert_eq!(other.is_none(), (vertical || horizontal) && size <= 17);
    }
}

proptest! {
    #[test]
    fn bars_give_their_room_back(width in 0u32..1000, height in 0u32..1000, vertical: bool, horizontal: bool) {
        let style = if vertical { 0x0020_0000 } else { 0 } | if horizontal { 0x0010_0000 } else { 0 };
        let full = super::unbarred(sake_geom::Size { width, height }, style);
        prop_assert_eq!(full.width, width.saturating_add(if vertical { 17 } else { 0 }));
        prop_assert_eq!(full.height, height.saturating_add(if horizontal { 17 } else { 0 }));
    }
}
