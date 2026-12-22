//! ウィンドウを置く関数の純粋な規則 (初めて置く形・覚える様式・SWP_HIDEWINDOW の形) の証明。


/// クライアントの大きさが 0 の形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_place_case() {
    use crate::win::cases::User32Case;
    let style: u32 = kani::any();
    let (visible, menu, empty): (bool, bool, bool) = kani::any();
    let got = super::hidden_place_case(visible, style, menu, empty);
    let overlapped = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0;
    let expected = if visible {
        Err(User32Case::PosFrameVisible)
    } else if !overlapped || menu {
        Err(User32Case::PosFrameOtherStyle)
    } else if !empty {
        Err(User32Case::PosFrameSizedClient)
    } else {
        Ok(())
    };
    assert_eq!(got, expected);
}

/// 書いた様式の覚え方: 親の無いウィンドウは WS_CLIPSIBLINGS (0x04000000) を足すだけで、子は変えない。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_style() {
    let (value, top): (u32, bool) = kani::any();
    let got = super::kept_style(value, top);
    assert!(got & !0x0400_0000 == value & !0x0400_0000);
    assert!(got & 0x0400_0000 == if top { 0x0400_0000 } else { value & 0x0400_0000 });
}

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
