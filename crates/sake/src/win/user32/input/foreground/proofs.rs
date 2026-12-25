//! SetForegroundWindow の場合分けの全ての組。

use super::{Bring, bring_case};
use crate::win::user32::Hwnd;

/// 全ての状態で: 見えるか自分が前面で、フォーカスがあり活性のウィンドウがあるときだけ受け、何も送らないのは自分が活性で前面のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_foreground_bring() {
    let (visible, focused, behind, some): (bool, bool, bool, bool) = kani::any();
    let (active, hwnd): (u32, u32) = kani::any();
    let answer = bring_case(visible, focused, behind, some.then_some(Hwnd(active)), Hwnd(hwnd));
    assert_eq!(answer.is_ok(), focused && (visible || (some && active == hwnd && !behind)));
    if let Ok(bring) = answer {
        assert_eq!(bring == Bring::Claim, !some);
        assert_eq!(bring == Bring::Activate, some && active != hwnd);
        assert_eq!(bring == Bring::Already, some && active == hwnd && !behind);
    }
}
