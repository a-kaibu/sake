//! SetForegroundWindow の場合分けの全ての組。

use super::{Activity, Bring, HostFocus, Rank, Visibility, bring_case};
use sake_winapi::args::Hwnd;

/// 全ての状態で: 見えるか自分が前面で、フォーカスがあるときだけ受け、何も送らないのは自分が活性で前面のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_foreground_bring() {
    let (visible, focused, behind, some): (bool, bool, bool, bool) = kani::any();
    let (active, hwnd): (u32, u32) = kani::any();
    let activity = Activity {
        focus: if focused { HostFocus::Held } else { HostFocus::Lost },
        rank: if behind { Rank::Behind } else { Rank::Front },
        active: some.then_some(Hwnd(active)),
    };
    let visibility = if visible { Visibility::Visible } else { Visibility::Hidden };
    let answer = bring_case(visibility, activity, Hwnd(hwnd));
    assert_eq!(answer.is_ok(), focused && (visible || (some && active == hwnd && !behind)));
    if let Ok(bring) = answer {
        assert_eq!(bring == Bring::Claim, !some);
        assert_eq!(bring == Bring::Activate, some && active != hwnd);
        assert_eq!(bring == Bring::Already, some && active == hwnd && !behind);
    }
}
