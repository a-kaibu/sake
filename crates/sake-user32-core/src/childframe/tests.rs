//! 子の枠の幅の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{captioned_child, captioned_insets, sizing_error, styled};
use crate::sysmetrics::SM_CYCAPTION;
use crate::template::Styles;
use crate::winframe::WS_EX_WINDOWEDGE;

/// 題名の欄と大きさの枠とシステムメニューのある子の様式。
const CAPTIONED: u32 = 0x40CC_0000;

proptest! {
    #[test]
    fn a_captioned_child_gains_the_window_edge(extra in 0u32..0x100, args in any::<[u32; 12]>()) {
        let mut args = args;
        args[0] = 0;
        args[3] = CAPTIONED | extra;
        let captioned = captioned_child(Styles { style: args[3], ex_style: args[0] });
        prop_assert!(captioned);
        let after = styled(args);
        prop_assert_eq!(after[0], WS_EX_WINDOWEDGE);
        prop_assert_eq!(&after[1..], &args[1..]);
    }

    #[test]
    fn only_captioned_children_leave_an_error(style in any::<u32>()) {
        let captioned = captioned_child(Styles { style, ex_style: WS_EX_WINDOWEDGE });
        prop_assert_eq!(sizing_error(style) == WinError::INVALID_HANDLE, captioned);
    }

    #[test]
    fn the_captioned_frame_adds_the_caption(border in -100i32..100) {
        let insets = captioned_insets(border);
        prop_assert_eq!((insets.border, insets.top, insets.edge), (border, border.saturating_add(SM_CYCAPTION), 0));
    }
}
