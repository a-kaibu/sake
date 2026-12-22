//! ウィンドウを置く規則 (隠れたウィンドウの動かし方の旗、活性にせずに見せる形、SWP_HIDEWINDOW の形) の、全ての様式と組についての性質。

use super::{HiddenMove, Hiding, hidden_move, hide_case, quiet_show_case};
use crate::win::cases::User32Case;

/// 隠れたウィンドウの動かし方の旗: 変わらない位置と大きさに SWP_NOMOVE・SWP_NOSIZE とクライアントの印を足し、大きさが変わる
/// ときだけ WM_NCCALCSIZE を送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_move() {
    let (moved, sized): (bool, bool) = (kani::any(), kani::any());
    let keep = |kept: bool, bits: u32| if kept { bits } else { 0 };
    let expected = 0x1C | keep(!sized, 0x0801) | keep(!moved, 0x1002);
    match hidden_move(moved, sized) {
        HiddenMove::Same => assert!(!moved && !sized),
        HiddenMove::Moved { placed } => assert!(moved && !sized && placed == expected),
        HiddenMove::Sized { calc, placed } => assert!(sized && placed == expected && calc == placed | 0x1800),
    }
}

/// 活性にせずに見せる測った形: 題名の欄・システムメニュー・最小化のボタンのある、メニューも大きさも無いポップアップで、他に
/// 見えるウィンドウが無い。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_quiet_show_case() {
    let style: u32 = kani::any();
    let (menu, empty, alone): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let result = quiet_show_case(style, menu, empty, alone);
    let popup = style & !0x1200_0000 == 0x84CA_0000;
    assert_eq!(result.is_ok(), popup && !menu && empty && alone);
    if !popup || menu {
        assert_eq!(result, Err(User32Case::QuietShowOtherStyle));
    }
}

/// SetWindowPos の SWP_NOZORDER の測った形: 見えて活性の、題名の欄がありメニューの無いポップアップで、長方形を変えるなら
/// クライアントの大きさが 0、同じ長方形ならクライアントの大きさが 0 でない形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shown_move_case() {
    let style: u32 = kani::any();
    let visible: bool = kani::any();
    let menu: bool = kani::any();
    let empty: bool = kani::any();
    let active: bool = kani::any();
    let unchanged: bool = kani::any();
    let presence = match (visible, active) {
        (false, _) => crate::win::user32::place::Presence::Hidden,
        (true, false) => crate::win::user32::place::Presence::Inactive,
        (true, true) => crate::win::user32::place::Presence::Active,
    };
    let got = crate::win::user32::place::shown_move_case(presence, style, menu, empty, unchanged);
    let popup = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000 && !menu;
    let expected = if !visible {
        Err(User32Case::PosMoveHidden)
    } else if !popup {
        Err(User32Case::PosMoveOtherStyle)
    } else if !unchanged && !empty {
        Err(User32Case::PosMoveDrawnClient)
    } else if unchanged && empty {
        Err(User32Case::PosSameEmptyClient)
    } else if !active {
        Err(User32Case::PosMoveInactive)
    } else if unchanged {
        Ok(crate::win::user32::place::ShownMove::Same)
    } else {
        Ok(crate::win::user32::place::ShownMove::Placed)
    };
    assert_eq!(got, expected);
}

/// 子の無いトップレベルだけを隠し、見えるものは前面でない活性のときだけ、隠れたものはいつでも受ける。
#[kani::proof]
#[kani::unwind(2)]
fn user_hide_case() {
    let lone_top: bool = kani::any();
    let visible: bool = kani::any();
    let active_behind: bool = kani::any();
    let got = hide_case(lone_top, visible, active_behind);
    if !lone_top || (visible && !active_behind) {
        assert!(got == Err(User32Case::HideUnmeasured));
    } else if visible {
        assert!(got == Ok(Hiding::Shown));
    } else {
        assert!(got == Ok(Hiding::Hidden));
    }
}
