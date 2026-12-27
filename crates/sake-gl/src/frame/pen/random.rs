//! 乱数の入力で性質を確かめる。

use sake_geom::Size;
use proptest::prelude::*;

use super::{Pen, writable};
use crate::enable::Cap;
use crate::format::Number;
use crate::frame::Frame;
use crate::state::{Area, Groups};

proptest! {
    /// はさみの検査の範囲は面からはみ出ず、ペンの範囲と同じ。
    #[test]
    fn pens_write_inside_the_scissor(x in -20i32..30, y in -20i32..30, width in 0u32..30, height in 0u32..30, scissored in any::<bool>()) {
        let format = Number::new(1).unwrap().format();
        let mut frame = Frame::new(format, Size { width: 8, height: 8 });
        let mut groups = Groups::new(format, Size { width: 8, height: 8 });
        groups.scissor = Area { x, y, width, height };
        groups.enables.switch(Cap::ScissorTest, scissored);
        let bounds = writable(&frame, &groups);
        let whole = frame.bounds();
        prop_assert!(bounds.left >= whole.left && bounds.bottom >= whole.bottom);
        prop_assert!(bounds.left >= bounds.right || bounds.right <= whole.right);
        prop_assert!(bounds.bottom >= bounds.top || bounds.top <= whole.top);
        if !scissored {
            prop_assert_eq!(bounds, whole);
        }
        prop_assert_eq!(Pen::new(&mut frame, &groups, None).bounds(), bounds);
    }
}
