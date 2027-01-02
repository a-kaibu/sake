//! SetWindowPos の旗と形の、全ての様式と組についての性質。

use super::{HiddenPlace, Popup, Presence, Quiet, Relocation, Rewrite, ShownMove, hidden_shape, quiet_show_case, relocation, shown_move_case};
use crate::cases::User32Case;

/// 隠れたウィンドウを置く形は旗 0 と SWP_NOSIZE | SWP_SHOWWINDOW だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_shape() {
    let flags: u32 = kani::any();
    let expected = if flags == 0 { Some(HiddenPlace::Activated) } else if flags == 0x41 { Some(HiddenPlace::Shown) } else { None };
    assert_eq!(hidden_shape(flags), expected);
}

/// ウィンドウの動かし方の旗 (隠れていれば 0x1C、見えていれば 0x14 に足す): 変わらない位置と大きさに SWP_NOMOVE・SWP_NOSIZE とクライアントの印を足し、大きさが変わる
/// ときだけ WM_NCCALCSIZE を送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_relocation() {
    let (moved, sized, visible): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let keep = |kept: bool, bits: u32| if kept { bits } else { 0 };
    let base = if visible { 0x14 } else { 0x1C };
    let expected = base | keep(!sized, 0x0801) | keep(!moved, 2);
    match relocation(Rewrite { base, moved, sized }) {
        Relocation::Same => assert!(!moved && !sized),
        Relocation::Moved { placed } => assert!(moved && !sized && placed == expected),
        Relocation::Sized { calc, placed } => assert!(sized && placed == expected && calc == placed | 0x1800),
    }
}

/// 活性にせずに見せる測った形: 題名の欄・システムメニュー・最小化のボタンのある、メニューも大きさも無いポップアップで、他に
/// 見えるウィンドウが無い。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_quiet_show_case() {
    let style: u32 = kani::any();
    let (menu, empty, alone): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let result = quiet_show_case(Quiet { style, menu, empty, alone });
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
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active,
    };
    let got = shown_move_case(Popup { presence, style, menu, client_empty: empty, unchanged });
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
        Ok(ShownMove::Same)
    } else {
        Ok(ShownMove::Placed)
    };
    assert_eq!(got, expected);
}
