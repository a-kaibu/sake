//! SetWindowPos の SWP_HIDEWINDOW の形の Kani の検証。

use super::{Hiding, hide_case};
use crate::win::cases::User32Case;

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

/// IsIconic: 任意の様式で、WS_MINIMIZE (0x20000000) のあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn user_iconic_answer() {
    let style: u32 = kani::any();
    assert_eq!(super::iconic_answer(style), (style >> 29) & 1);
}

/// 隠れたウィンドウを動かす旗: 任意の長方形で、同じなら無し、大きさだけが変われば 0x1002、両方なら 0、位置だけは拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_moved_flags() {
    let small = || i32::from(kani::any::<i16>());
    let rect = |left: i32, top: i32, width: i32, height: i32| super::Rect { left, top, right: left + width, bottom: top + height };
    let (now, then) = ([small(), small()], [small(), small()]);
    let (old, new) = ([small(), small()], [small(), small()]);
    kani::assume(old[0] >= 0 && old[1] >= 0 && new[0] >= 0 && new[1] >= 0);
    let got = super::moved_flags(rect(now[0], now[1], old[0], old[1]), rect(then[0], then[1], new[0], new[1]));
    let expected = match (now == then, old == new) {
        (true, true) => None,
        (true, false) => Some(Ok(0x1002)),
        (false, false) => Some(Ok(0)),
        (false, true) => Some(Err(User32Case::ClientMoveOrSizeOnly)),
    };
    assert!(got == expected);
}
