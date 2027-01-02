use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::*;
use crate::offscreen::resized;

fn rects() -> impl Strategy<Value = Rect<i32>> {
    (-1000..1000_i32, -1000..1000_i32, 0..1000_i32, 0..1000_i32).prop_map(|(left, top, width, height)| Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) })
}

proptest! {
    #[test]
    fn a_rect_splits_into_place_and_size(rect in rects()) {
        let [x, y, width, height] = xywh(rect);
        prop_assert_eq!(resized(Rect { left: x, top: y, right: 0, bottom: 0 }, Size { width, height }), rect);
    }

    #[test]
    fn a_move_is_the_difference(a in -1000..1000_i32, b in -1000..1000_i32) {
        let found = Move { from: Point { x: a, y: b }, to: Point { x: b, y: a } }.offset();
        prop_assert_eq!((found.x, found.y), (b.wrapping_sub(a), a.wrapping_sub(b)));
    }

    #[test]
    fn a_rect_takes_a_new_size(rect in rects(), height in 0..1000_i32) {
        let tall = heightened(rect, height);
        prop_assert_eq!(xywh(tall), [rect.left, rect.top, xywh(rect)[2], height]);
        prop_assert_eq!(resized(rect, Size { width: xywh(rect)[2], height }), tall);
    }

    #[test]
    fn an_area_shifts_by_the_origin(origin in rects(), area in rects()) {
        let placed = placed_in(origin, area);
        prop_assert_eq!((placed.left, placed.top), (origin.left.wrapping_add(area.left), origin.top.wrapping_add(area.top)));
        prop_assert_eq!((xywh(placed)[2], xywh(placed)[3]), (xywh(area)[2], xywh(area)[3]));
    }

    #[test]
    fn a_point_is_nudged(x: i32, y: i32, dx in -10..10_i32, dy in -10..10_i32) {
        let found = nudged(Point { x, y }, Size { width: dx, height: dy });
        prop_assert_eq!((found.x, found.y), (x.saturating_add(dx), y.saturating_add(dy)));
    }

    #[test]
    fn a_rect_is_seen_from_an_origin(rect in rects(), x in -1000..1000_i32, y in -1000..1000_i32) {
        let (at, size) = relative(Point { x, y }, rect);
        prop_assert_eq!((at.x, at.y), (i64::from(rect.left).saturating_sub(i64::from(x)), i64::from(rect.top).saturating_sub(i64::from(y))));
        prop_assert_eq!((size.width, size.height), (i64::from(rect.size().width), i64::from(rect.size().height)));
        prop_assert_eq!((backwards(Point { x, y }).x, backwards(Point { x, y }).y), (i64::from(x).saturating_neg(), i64::from(y).saturating_neg()));
    }

    #[test]
    fn a_tab_body_is_inside(rect in rects(), font: i32, row: i32) {
        let body = TabBody { font, row }.inside(rect);
        prop_assert_eq!([body.left.wrapping_sub(rect.left), rect.right.wrapping_sub(body.right), rect.bottom.wrapping_sub(body.bottom)], [4; 3]);
        prop_assert_eq!(body.top.wrapping_sub(rect.top), font.wrapping_add(row));
    }
}
