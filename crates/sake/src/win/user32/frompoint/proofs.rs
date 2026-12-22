//! WindowFromPoint が手続きに尋ねる点と、枠の既定の当たりの、任意の点についての性質。

use super::{Frame, asks, frame_hit, measured_frame};

/// 尋ねない点は題名の欄の内側だけで (大きさを変える枠では右へ 1 画素広い)、題名の欄より下では必ず尋ねる。一番上の行を尋ねるのは大きさを
/// 変えられない枠だけ、題名の欄の左右を尋ねるのは大きさを変える枠だけ。枠の当たりは外側だけに決まる。任意の様式・大きさ・点。
#[kani::proof]
#[kani::unwind(1)]
fn user_from_point_frame() {
    let style: u32 = kani::any();
    let captioned = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0;
    let kind = measured_frame(style);
    assert_eq!(kind.is_some(), captioned);
    let sizing = style & 0x0004_0000 != 0;
    assert!(kind.is_none_or(|kind| matches!(kind, Frame::Sizing) == sizing));
    let (width, height, x, y): (i32, i32, i32, i32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume((0..=0x7fff).contains(&width));
    if let Some(kind) = kind {
        let inside = (8..31).contains(&y) && x >= 8 && x < width - 8 + i32::from(sizing);
        let asked = y >= 31 || if sizing { y >= 8 } else { y == 0 };
        assert_eq!(asks(kind, width, x, y), if inside { Some(false) } else if asked { Some(true) } else { None });
    }
    match frame_hit((width, height), x, y) {
        Some(2) => assert_eq!(y, 0),
        Some(hit) => assert!(hit == 18 && y >= 31),
        None => assert!(y != 0),
    }
}
