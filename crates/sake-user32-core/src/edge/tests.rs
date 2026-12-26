use proptest::prelude::*;

use super::{ADJUST, FLAT, MIDDLE, MONO, SOFT, edge};

proptest! {
    #[test]
    fn a_valid_edge_keeps_its_paint_inside_the_rect(
        left in -100i32..100, top in -100i32..100, width in 4i32..100, height in 4i32..100,
        shape in 0u8..16, sides in 0u32..16, style in prop::sample::select(vec![0, SOFT, FLAT, MONO]), middle in prop::bool::ANY,
    ) {
        let rect = [left, top, left.saturating_add(width), top.saturating_add(height)];
        let flags = sides | style | ADJUST | if middle { MIDDLE } else { 0 };
        let done = edge(rect, shape, flags);
        let [l, t, r, b] = rect;
        for ([fill_left, fill_top, fill_right, fill_bottom], _) in &done.fills {
            prop_assert!(*fill_left >= l && *fill_top >= t && *fill_right <= r && *fill_bottom <= b);
        }
        let [new_left, new_top, new_right, new_bottom] = done.rect;
        prop_assert!(new_left >= rect[0] && new_top >= rect[1] && new_right <= rect[2] && new_bottom <= rect[3]);
    }
}
