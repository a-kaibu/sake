//! 見える持ち主のあるウィンドウを見せる形の、任意の様式についての性質。

use super::{owned_case, popup_case, raise_case};

/// 題名の欄がありポップアップでも子でもなく、WM_SIZE と WM_MOVE を送る前で、他に見えるウィンドウの無いものだけを受ける。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_show_owned_case() {
    let (style, pending, others): (u32, bool, bool) = (kani::any(), kani::any(), kani::any());
    let measured = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0;
    assert_eq!(owned_case(style, pending, others).is_ok(), measured && pending && !others);
}

/// 前へ出せるのは、活性のフォームの持ち主だけが見えるとき。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_raise_case() {
    let (active, beside, others): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    assert_eq!(raise_case(active, beside, others), !(others || !active || !beside));
}

/// ポップアップを作って見せるのは、前面の活性の持ち主の、ただ一つの持たれるウィンドウで、常に手前のウィンドウが無いときだけ。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_case() {
    let (front, active, siblings, topmost): (bool, bool, bool, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    assert_eq!(popup_case(front, active, siblings, topmost), front && active && !siblings && !topmost);
}
