//! ウィンドウを置く規則 (隠れたウィンドウの動かし方の旗、活性にせずに見せる形) の、全ての様式と組についての性質。

use super::{HiddenMove, hidden_move, quiet_show_case};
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
