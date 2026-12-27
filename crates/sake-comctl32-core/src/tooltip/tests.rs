use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn the_window_is_a_layered_tool_popup(style: u32, ex_style: u32) {
        let worn = worn(Styles { style, ex_style });
        prop_assert_eq!(worn.style & POPUP, POPUP);
        prop_assert_eq!(worn.ex_style & TOOL_LAYERED, TOOL_LAYERED);
        prop_assert_eq!(worn.style & CAPTION, 0);
        prop_assert_eq!(worn.ex_style & WINDOWEDGE, 0);
        prop_assert_eq!(worn.style & !(POPUP | CAPTION), style & !(POPUP | CAPTION));
        prop_assert_eq!(worn.ex_style & !(TOOL_LAYERED | WINDOWEDGE), ex_style & !(TOOL_LAYERED | WINDOWEDGE));
    }

    #[test]
    fn each_width_is_answered_by_the_next(widths: Vec<i32>) {
        let mut tip = ToolTip::NEW;
        let mut last = -1;
        for width in widths {
            prop_assert_eq!(tip.limit(width), last);
            last = width;
        }
    }
}
