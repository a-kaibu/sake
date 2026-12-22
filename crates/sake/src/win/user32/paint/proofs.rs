//! 描き直しの純粋な規則の証明。

use super::{DcKind, Ended, ended, erase_left};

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

/// EndPaint: 返すのは自分のウィンドウの BeginPaint か GetDC の DC だけ、残すのは自分のウィンドウの持つ DC だけ。渡していない DC は
/// NULL なら ERROR_DC_NOT_FOUND、もう返したものなら何もせず、他は断る。任意の DC・出どころ・返した印。
#[kani::proof]
#[kani::unwind(1)]
fn user_end_paint() {
    let dc: u32 = kani::any();
    let own: bool = kani::any();
    let released: bool = kani::any();
    let kind = match kani::any::<u8>() % 3 {
        0 => DcKind::Get,
        1 => DcKind::Paint,
        _ => DcKind::Own,
    };
    let given = if kani::any() { Some((own, kind)) } else { None };
    let got = ended(crate::win::gdi32::Hgdi(dc), given, released);
    let mine = given.is_some() && own;
    assert_eq!(got == Ended::Release, mine && kind != DcKind::Own);
    assert_eq!(got == Ended::Keep, mine && kind == DcKind::Own);
    assert_eq!(got == Ended::Missing, given.is_none() && dc == 0);
    assert_eq!(got == Ended::Again, given.is_none() && dc != 0 && released);
}

/// WM_PAINT の手続きの後の消去は、見えていて、消去を求められ、更新の領域の残るウィンドウだけへ送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_paint_erase_left() {
    let visible: bool = kani::any();
    let erase: bool = kani::any();
    let empty: bool = kani::any();
    let left = erase_left(visible, erase, empty);
    assert_eq!(left, visible && erase && !empty);
    assert!(!left || !empty);
}

/// GetUpdateRect の長方形: 任意の四つの辺で、収まれば同じ値、一つでも 32 ビットを超えれば断り、空の領域は 0 が四つ。
#[kani::proof]
#[kani::unwind(33)]
fn user_update_sides() {
    use super::Area;
    let [left, top, right, bottom]: [i64; 4] = kani::any();
    let narrow = |value: i64| value >= i64::from(i32::MIN) && value <= i64::from(i32::MAX);
    match super::update_sides(Some(Area { left, top, right, bottom })) {
        Some(sides) => assert_eq!(sides.map(i64::from), [left, top, right, bottom]),
        None => assert!(!(narrow(left) && narrow(top) && narrow(right) && narrow(bottom))),
    }
    assert_eq!(super::update_sides(None), Some([0; 4]));
}
