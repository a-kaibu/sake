//! 画面の外のウィンドウの計算の性質の試験。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::{Sizes, Sizing, delta, resized, sizing};
use crate::rects::offset;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ずれの分だけ動かすと左上が目当てになる。
    #[test]
    fn the_delta_moves_the_corner_there(left in any::<i32>(), top in any::<i32>(), x in any::<i32>(), y in any::<i32>()) {
        let rect = Rect { left, top, right: left, bottom: top };
        let moved = offset(rect, delta(rect, Point { x, y }));
        prop_assert_eq!((moved.left, moved.top), (x, y));
    }

    /// 大きさを変えても左上は同じ。
    #[test]
    fn a_resized_rect_keeps_its_corner(left in any::<i32>(), top in any::<i32>(), width in any::<i32>(), height in any::<i32>()) {
        let got = resized(Rect { left, top, right: 0, bottom: 0 }, Size { width, height });
        prop_assert_eq!((got.left, got.top, got.right, got.bottom), (left, top, left.wrapping_add(width), top.wrapping_add(height)));
    }

    /// 今と同じ大きさは何も変えない。
    #[test]
    fn the_same_size_changes_nothing(width in 0u32..5000, height in 0u32..5000) {
        let now = Size { width, height };
        let wanted = Size { width: width.cast_signed(), height: height.cast_signed() };
        let got = sizing(Sizes { now, client: now }, wanted);
        prop_assert!(got == Sizing::Same);
    }
}
