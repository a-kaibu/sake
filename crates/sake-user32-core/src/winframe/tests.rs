//! 様式の枠の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::word::TRUE;
use sake_winapi::step::Answer;

use super::calls::{View, adjust_window_rect, adjust_window_rect_ex};
use super::{Frames, TOOL_STYLES, WS_EX_CLIENTEDGE, WS_EX_TOOLWINDOW, modal_window, tool_window, window_frame};
use crate::insets::Widths;
use crate::spi::{Once, Preparation};
use crate::styles::{WS_CAPTION, WS_MAXIMIZEBOX, WS_THICKFRAME, WS_VISIBLE};
use crate::template::Styles;
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x1000;

fn frames() -> Frames {
    Frames { widths: Widths { border: 1, dialog: 3, captioned: 8, sizing: 7, caption: 23, menu: 20 }, edge: 2 }
}

struct Prepared(Once);

impl Preparation for Prepared {
    fn called(&self) -> Once {
        self.0
    }

    fn sized(&self) -> Once {
        self.0
    }

    fn done(&mut self, _sized: bool) {
        self.0 = Once::Done;
    }
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> i32 {
    let mut bytes = [0; 4];
    for (offset, byte) in (0u32..).zip(bytes.iter_mut()) {
        *byte = memory.get(&at.saturating_add(offset)).copied().unwrap_or_default();
    }
    i32::from_le_bytes(bytes)
}

proptest! {
    /// WS_EX_CLIENTEDGE の他は縁を足さない。
    #[test]
    fn only_the_client_edge_adds_an_edge(style in any::<u32>(), ex_style in 0u32..0x1_0000, menu in any::<bool>()) {
        if let Ok(insets) = window_frame(frames(), Styles { style, ex_style }, menu) {
            prop_assert_eq!(insets.edge, if ex_style & WS_EX_CLIENTEDGE != 0 { 2 } else { 0 });
        }
    }

    /// 道具のウィンドウは、題名の欄の様式と WS_EX_TOOLWINDOW だけを持つ。
    #[test]
    fn a_tool_window_has_only_the_caption_styles(style in any::<u32>(), ex_style in 0u32..0x400) {
        if tool_window(Styles { style, ex_style }) {
            prop_assert_eq!(style & !(TOOL_STYLES | WS_VISIBLE), 0);
            prop_assert!(ex_style & WS_EX_TOOLWINDOW != 0);
        }
    }

    /// ダイアログの枠のウィンドウは、題名の欄があり、大きさを変える枠も最大化のボタンも無い。
    #[test]
    fn a_modal_window_has_a_caption_and_no_sizing(style in any::<u32>(), ex_style in 0u32..0x400) {
        if modal_window(Styles { style, ex_style }) {
            prop_assert_eq!(style & WS_CAPTION, WS_CAPTION);
            prop_assert_eq!(style & (WS_THICKFRAME | WS_MAXIMIZEBOX), 0);
        }
    }

    /// 長方形は枠だけ外へ広がり、最初の呼び出しだけが最後のエラーを 0 にする。
    #[test]
    fn a_rectangle_grows_by_its_frame(left in -100i32..100, top in -100i32..100, width in 0i32..500, height in 0i32..500, first in any::<bool>()) {
        let rect = [left, top, left.saturating_add(width), top.saturating_add(height)];
        let mut memory = memory_at(AT, &rect.map(i32::cast_unsigned));
        let mut once = Prepared(if first { Once::Pending } else { Once::Done });
        let view = View { once: &mut once, frames: Ok(frames()), guest: guest_of(&mut memory) };
        let answer = adjust_window_rect_ex(view, (Va::new(AT), Flags(WS_CAPTION), Bool32(0), Flags(0)));
        prop_assert_eq!(answer, Ok(if first { Answer::fail(WinError::SUCCESS, TRUE) } else { Answer::new(TRUE) }));
        prop_assert_eq!(once.0, Once::Done);
        prop_assert!(word(&memory, AT) <= rect[0] && word(&memory, AT.saturating_add(4)) <= rect[1]);
        prop_assert!(word(&memory, AT.saturating_add(8)) >= rect[2] && word(&memory, AT.saturating_add(12)) >= rect[3]);
    }

    /// AdjustWindowRect は拡張の様式 0 の AdjustWindowRectEx と同じ長方形と答え。
    #[test]
    fn the_plain_form_has_no_extended_style(style in any::<u32>(), menu in any::<bool>()) {
        let rect = [10, 20, 300, 400];
        let (mut plain, mut extended) = (memory_at(AT, &rect), memory_at(AT, &rect));
        let first = {
            let mut once = Prepared(Once::Done);
            adjust_window_rect(View { once: &mut once, frames: Ok(frames()), guest: guest_of(&mut plain) }, (Va::new(AT), Flags(style), Bool32(u32::from(menu))))
        };
        let second = {
            let mut once = Prepared(Once::Done);
            adjust_window_rect_ex(View { once: &mut once, frames: Ok(frames()), guest: guest_of(&mut extended) }, (Va::new(AT), Flags(style), Bool32(u32::from(menu)), Flags(0)))
        };
        prop_assert_eq!(first, second);
        prop_assert_eq!(plain, extended);
    }
}

proptest! {
    /// 枠の無いポップアップの拡張の様式は、重ねる旗を除いて三通り。
    #[test]
    fn a_bare_popup_takes_one_measured_style(ex_style in any::<u32>(), base in prop::sample::select(vec![0u32, 0x8, 0x80, 0x88])) {
        let layered = 0x0008_0000;
        prop_assert_eq!(super::bare_popup(base), base != 0x88);
        prop_assert_eq!(super::bare_popup(base | layered), super::bare_popup(base));
        prop_assert!(!super::bare_popup(ex_style) || [0, 0x8, 0x80].contains(&(ex_style & !layered)));
    }
}
