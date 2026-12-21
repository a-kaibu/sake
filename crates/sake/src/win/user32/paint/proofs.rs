//! 使い続ける DC の種類の証明。

/// 使い続ける DC の種類: CS_OWNDC (0x20) だけなら自分の DC、CS_CLASSDC (0x40) だけならクラスの DC。任意の様式とアトム。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_dc_kind() {
    use super::DcKind;
    let (style, atom): (u32, u16) = kani::any();
    let expected = match style & 0x60 {
        0x20 => Some(DcKind::Own),
        0x40 => Some(DcKind::Class(atom)),
        _ => None,
    };
    assert!(DcKind::kept(style, atom) == expected);
}

/// WindowFromDC の答え: ウィンドウの DC はその値、画面の DC はデスクトップ (0x1000C)、メモリの DC と NULL は 0、他は止める。
#[kani::proof]
#[kani::unwind(1)]
fn user_drawn_window() {
    use super::{DcAim, Hwnd};
    let (hwnd, kind): (u32, u8) = kani::any();
    let (aim, expected) = match kind {
        0 => (DcAim::Window(Hwnd(hwnd)), Some(hwnd)),
        1 => (DcAim::Nothing, Some(0)),
        2 => (DcAim::Screen, Some(0x0001_000C)),
        _ => (DcAim::Other, None),
    };
    assert!(aim.shown() == expected);
}
