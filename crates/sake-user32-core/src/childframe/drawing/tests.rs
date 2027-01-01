//! 子が縁と棒を描くかの性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::Hwnd;

use super::{Painter, barred, edged_field, frame_style, framed_itself, open_frame};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VISIBLE, WS_VSCROLL};
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

const PARENT: Hwnd = Hwnd(0x1_0010);
const CHILD: Hwnd = Hwnd(0x1_0020);

/// 親 (`parent_shown` なら見える) と、様式 `style`・`ex_style` の子がある表。
fn family_of(parent_shown: bool, style: u32, ex_style: u32) -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: 100, bottom: 100 }.wrapped(Point { x: 0, y: 0 });
    let thread: ThreadId = thread_of(1);
    let parent = NewWindow { atom: 0xC001, thread, proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: parent_shown, text: Wide::default(), life: Life::Alive, family: Family::Top, children: vec![CHILD] };
    let child = NewWindow { atom: 0xC001, thread, proc_addr: 0, style, ex_style, instance: 0, window: at, client: at, visible: style & WS_VISIBLE != 0, text: Wide::default(), life: Life::Alive, family: Family::Child { parent: PARENT, id: 1 }, children: Vec::new() };
    windows.open(&mut surfaces, PARENT, parent);
    windows.open(&mut surfaces, CHILD, child);
    windows
}

fn any_painter() -> impl Strategy<Value = Painter> {
    prop_oneof![Just(Painter::Guest), Just(Painter::LineEdit), Just(Painter::Other)]
}

/// 測った形が出る様式も多く出るように、縁と棒と見える旗を混ぜる。
fn any_style() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), (any::<[bool; 4]>()).prop_map(|[border, vertical, horizontal, visible]| {
        0x4000_0000 | if border { WS_BORDER } else { 0 } | if vertical { WS_VSCROLL } else { 0 } | if horizontal { WS_HSCROLL } else { 0 } | if visible { WS_VISIBLE } else { 0 }
    })]
}

proptest! {
    #[test]
    fn a_child_of_a_hidden_parent_loses_the_visible_bit(shown in any::<bool>(), style in any_style()) {
        let windows = family_of(shown, style, 0);
        let expected = if shown { style } else { style & !WS_VISIBLE };
        prop_assert_eq!(windows.get(&CHILD).map(|window| frame_style(&windows, window)), Some(expected));
    }

    #[test]
    fn only_visible_guest_children_with_edges_draw_them(style in any_style(), painter in any_painter()) {
        let windows = family_of(true, style, 0);
        let drawn = windows.get(&CHILD).map(|window| framed_itself(window, painter));
        let edges = style & (WS_BORDER | WS_VSCROLL | WS_HSCROLL) != 0;
        prop_assert_eq!(drawn, Some(painter == Painter::Guest && style & WS_VISIBLE != 0 && edges));
    }

    #[test]
    fn only_visible_edged_line_edits_are_edged_fields(style in any_style(), ex_style in prop_oneof![Just(0x200u32), any::<u32>()], painter in any_painter()) {
        let windows = family_of(true, style, ex_style);
        let edged = windows.get(&CHILD).map(|window| edged_field(window, painter));
        prop_assert_eq!(edged, Some(painter == Painter::LineEdit && ex_style == 0x200 && style & WS_VISIBLE != 0));
    }

    #[test]
    fn an_open_frame_is_framed_and_inside_shown_parents(shown in any::<bool>(), style in any_style(), painter in any_painter()) {
        let windows = family_of(shown, style, 0);
        let open = open_frame(&windows, CHILD, painter);
        let framed = windows.get(&CHILD).is_some_and(|window| framed_itself(window, painter));
        prop_assert!(!open || framed && shown);
        let bars = style & (WS_VSCROLL | WS_HSCROLL) != 0;
        prop_assert_eq!(barred(&windows, CHILD, painter), open && bars);
    }
}
