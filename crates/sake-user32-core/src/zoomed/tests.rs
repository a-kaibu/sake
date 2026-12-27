use proptest::prelude::*;
use sake_geom::Rect;

use super::{Frame, zoomed};

proptest! {
    #[test]
    fn a_zoomed_window_covers_the_work_area_by_its_frame(left in -4000_i32..4000, top in -4000_i32..4000, width in 0_i32..4000, height in 0_i32..4000, frame in 0_i32..32) {
        let work = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let rect = zoomed(work, Frame(frame));
        let out = [work.left.checked_sub(rect.left), work.top.checked_sub(rect.top), rect.right.checked_sub(work.right), rect.bottom.checked_sub(work.bottom)];
        prop_assert_eq!(out, [Some(frame); 4]);
    }
}
