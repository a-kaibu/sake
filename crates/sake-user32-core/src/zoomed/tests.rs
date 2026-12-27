use proptest::prelude::*;
use sake_geom::Rect;

use super::{Frame, zoomed};

proptest! {
    #[test]
    fn a_zoomed_window_covers_the_work_area_by_its_frame(left in -4000_i32..4000, top in -4000_i32..4000, width in 0_i32..4000, height in 0_i32..4000, frame in 0_i32..32) {
        let work = Rect { left, top, right: left + width, bottom: top + height };
        let rect = zoomed(work, Frame(frame));
        prop_assert_eq!([work.left - rect.left, work.top - rect.top, rect.right - work.right, rect.bottom - work.bottom], [frame; 4]);
    }
}
