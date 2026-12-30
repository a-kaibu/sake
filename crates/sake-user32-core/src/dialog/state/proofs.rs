//! ダイアログの状態の証明。

use sake_winapi::args::Hwnd;

use super::Modal;

/// EndDialog の値: 最後に覚えた値が答えになり、他の欄は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_end_value() {
    let modal = Modal { font: kani::any(), units: (kani::any(), kani::any()), def_id: kani::any(), def_chosen: kani::any(), focus: None, ended: None, param: kani::any(), owner: kani::any::<bool>().then(|| Hwnd(kani::any())), mode: kani::any(), wide: kani::any(), idle_told: kani::any() };
    let first: u32 = kani::any();
    let last: u32 = kani::any();
    let got = modal.ended_with(first).ended_with(last);
    assert_eq!(got.ended, Some(last));
    assert_eq!(Modal { ended: None, ..got }, modal);
}
