//! 平らなスクロールバーの答えの、任意の番号についての性質。

/// FlatSB_SetScrollProp: 版 6 はどの番号でも 0。版 5.82 は測った四つの番号だけに答え、手続きを差し替えたウィンドウだけが TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn comctl_flat_idle() {
    let (version6, index, initialized): (bool, u32, bool) = kani::any();
    let measured = index == 0x40 || index == 0x80 || index == 0x100 || index == 0x200;
    assert_eq!(super::prop_answer(super::Window { version6, initialized }, index), if version6 { Some(0) } else { measured.then_some(u32::from(initialized)) });
}

/// 元の手続きへの渡し方: 任意のメッセージで、断るのは wParam が 1 でない WM_NCCALCSIZE だけ、二度渡すのは性質か範囲を置いた後の
/// WM_NCCALCSIZE だけ、記録を捨てるのは WM_NCDESTROY だけ。
#[kani::proof]
#[kani::unwind(1)]
fn comctl_flat_forwards() {
    use super::{Forward, Sent, forward};
    let (message, wparam, adjusted): (u32, u32, bool) = kani::any();
    let answer = forward(Sent { message, wparam }, adjusted);
    assert_eq!(answer.is_none(), message == 0x83 && wparam != 1);
    assert_eq!(answer == Some(Forward::Twice), message == 0x83 && wparam == 1 && adjusted);
    assert_eq!(answer == Some(Forward::Last), message == 0x82);
}
