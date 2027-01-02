//! 使い続ける DC の種類と消去の残りの、全ての組についての性質。

use super::{DcKind, Left, erase_left};

/// 使い続ける DC の種類: CS_OWNDC (0x20) だけなら自分の DC、CS_CLASSDC (0x40) だけならクラスの DC。任意の様式とアトム。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_dc_kind() {
    let (style, atom): (u32, u16) = kani::any();
    let expected = match style & 0x60 {
        0x20 => Some(DcKind::Own),
        0x40 => Some(DcKind::Class(atom)),
        _ => None,
    };
    assert!(DcKind::kept(style, atom) == expected);
}

/// WM_PAINT の手続きの後の消去は、見えていて、消去を求められ、更新の領域の残るウィンドウだけへ送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_paint_erase_left() {
    let visible: bool = kani::any();
    let erase: bool = kani::any();
    let empty: bool = kani::any();
    let left = erase_left(Left { visible, erase, empty });
    assert_eq!(left, visible && erase && !empty);
    assert!(!left || !empty);
}
