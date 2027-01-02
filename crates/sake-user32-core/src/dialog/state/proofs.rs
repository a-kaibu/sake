//! ダイアログの状態の証明。

use sake_winapi::args::Hwnd;
use sake_winapi::encoding::Encoding;
use sake_winapi::step::MessageAnswer;

use super::Modal;

/// EndDialog の値: 最後に覚えた値が答えになり、他の欄は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_end_value() {
    let encoding = if kani::any() { Encoding::Wide } else { Encoding::Ansi };
    let modal = Modal { font: kani::any(), units: (kani::any(), kani::any()), def_id: kani::any(), def_chosen: kani::any(), focus: None, ended: None, owner: kani::any::<bool>().then(|| Hwnd(kani::any())), mode: kani::any(), encoding, idle_told: kani::any() };
    let first = MessageAnswer(kani::any());
    let last = MessageAnswer(kani::any());
    let got = modal.ended_with(first).ended_with(last);
    assert_eq!(got.ended, Some(last.halves()));
    assert_eq!(Modal { ended: None, ..got }, modal);
}
