//! 前面にする形 (`bring_case`) の性質。Windows 実機との照合は guest/sdlwindow.c・guest/input.c の縦断試験。

use super::{Bring, bring_case};
use crate::win::user32::Hwnd;

/// 全ての状態で: 見えてフォーカスがあり活性のウィンドウがあるときだけ受け、何も送らないのは自分が活性で前面のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_foreground_bring() {
    let (visible, focused, behind, some): (bool, bool, bool, bool) = kani::any();
    let (active, hwnd): (u32, u32) = kani::any();
    let answer = bring_case(visible, focused, behind, some.then_some(Hwnd(active)), Hwnd(hwnd));
    assert_eq!(answer.is_ok(), visible && focused && some);
    if let Ok(bring) = answer {
        assert_eq!(bring == Bring::Activate, active != hwnd);
        assert_eq!(bring == Bring::Already, active == hwnd && !behind);
    }
}
