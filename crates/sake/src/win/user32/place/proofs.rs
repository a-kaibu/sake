//! ウィンドウの置き方の規則の証明。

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

/// 隠れたウィンドウを動かす旗: 任意の長方形で、同じなら無し、大きさだけが変われば 0x1002、両方なら 0、位置だけなら 0x0801。
#[kani::proof]
#[kani::unwind(1)]
fn user_moved_flags() {
    let small = || i32::from(kani::any::<i16>());
    let rect = |left: i32, top: i32, width: i32, height: i32| super::Rect { left, top, right: left + width, bottom: top + height };
    let (now, then) = ((small(), small()), (small(), small()));
    let (old, new) = ((small(), small()), (small(), small()));
    kani::assume(old.0 >= 0 && old.1 >= 0 && new.0 >= 0 && new.1 >= 0);
    let got = super::moved_flags(rect(now.0, now.1, old.0, old.1), rect(then.0, then.1, new.0, new.1));
    let expected = match (now == then, old == new) {
        (true, true) => None,
        (true, false) => Some(0x1002),
        (false, false) => Some(0),
        (false, true) => Some(0x0801),
    };
    assert!(got == expected);
}

/// 重なるウィンドウの様式は WS_CLIPSIBLINGS だけが足され、子の様式はそのまま。二度書いても同じ。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_style() {
    use super::kept_style;
    let value: u32 = kani::any();
    let child: bool = kani::any();
    let kept = kept_style(value, child);
    assert_eq!(kept & !0x0400_0000, value & !0x0400_0000);
    assert_eq!(kept & 0x0400_0000 != 0, !child || value & 0x0400_0000 != 0);
    assert_eq!(kept_style(kept, child), kept);
}

/// 隠れたウィンドウを置く形は旗 0 と SWP_NOSIZE | SWP_SHOWWINDOW だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_shape() {
    use super::{HiddenPlace, hidden_shape};
    let flags: u32 = kani::any();
    let expected = if flags == 0 { Some(HiddenPlace::Activated) } else if flags == 0x41 { Some(HiddenPlace::Shown) } else { None };
    assert_eq!(hidden_shape(flags), expected);
}
