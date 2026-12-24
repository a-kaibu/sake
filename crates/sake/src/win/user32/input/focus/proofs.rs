//! SetFocus の道の証明 (cargo kani)。

use super::{Way, way};
use crate::win::user32::Hwnd;

/// もうフォーカスのあるウィンドウは、活性に依らず何もしない。他は、親を辿った先が活性のときだけその中で移す。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_focus_way() {
    let hwnd = || if kani::any() { Some(Hwnd(kani::any())) } else { None };
    let (current, active) = (hwnd(), hwnd());
    let (target, top) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let got = way(current, active, target, top);
    assert_eq!(got == Way::Kept, current == Some(target));
    assert_eq!(got == Way::Within, current != Some(target) && active == Some(top));
}
