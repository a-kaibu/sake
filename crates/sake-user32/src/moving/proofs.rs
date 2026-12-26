//! 長方形を替える純粋な規則の証明。

use super::{move_flags, move_window_case, relocation, resize_shown_case, stay_case};
use crate::{Family, Hwnd, Point, Rect};

/// 任意の長方形。
fn any_rect() -> Rect {
    let [left, top, right, bottom] = kani::any();
    Rect { left, top, right, bottom }
}

/// 任意の家族の位置。
fn any_family() -> Family {
    match kani::any::<u8>() % 3 {
        0 => Family::Top,
        1 => Family::Owned { owner: Hwnd(kani::any()) },
        _ => Family::Child { parent: Hwnd(kani::any()), id: kani::any() },
    }
}

/// MoveWindow の測った形: ゲストのクラスの子か、題名の欄があり WS_POPUP の無い親の無いウィンドウだけを通す。任意の様式・位置。
#[kani::proof]
#[kani::unwind(1)]
fn user_move_window_case() {
    let (control, style): (bool, u32) = (kani::any(), kani::any());
    let family = any_family();
    let result = move_window_case(family, control, style);
    let measured = match family {
        Family::Child { .. } => !control,
        Family::Top | Family::Owned { .. } => style & 0x80C0_0000 == 0x00C0_0000 || style & 0x8004_0000 == 0x8000_0000,
    };
    assert_eq!(result.is_ok(), measured);
}

/// MoveWindow の WM_WINDOWPOSCHANGING の旗: 描き直しを求めないときだけ SWP_NOREDRAW が付く。
#[kani::proof]
#[kani::unwind(1)]
fn user_move_flags() {
    let repaint: bool = kani::any();
    assert_eq!(move_flags(repaint), if repaint { 0x14 } else { 0x1C });
}

/// 見える重なるウィンドウの同じ長方形への MoveWindow: 活性でメニューの行の無いものだけを通す。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_stay_case() {
    let (menu, active): (bool, bool) = (kani::any(), kani::any());
    assert_eq!(stay_case(menu, active).is_ok(), active && !menu);
}

/// 見えるウィンドウの測った形: 大きさだけを変え、描き直しを求め、CS_HREDRAW も CS_VREDRAW も無い、素の子だけを通し、旗は [`relocation`] の
/// 決めたもの。任意の変わり方と様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_resize_shown_case() {
    let class_style: u32 = kani::any();
    let (moved, sized): (bool, bool) = (kani::any(), kani::any());
    let (repaint, plain): (bool, bool) = (kani::any(), kani::any());
    let passed = resize_shown_case(relocation(0x14, moved, sized), class_style, repaint, plain).ok();
    let measured = !moved && sized && class_style & 1 == 0 && class_style & 2 == 0 && repaint && plain;
    assert_eq!(passed, measured.then_some((0x1816, 0x16)));
}

/// 平行に動かして戻せば元の長方形。任意の長方形と動き。
#[kani::proof]
#[kani::unwind(1)]
fn user_wrapped_rect() {
    let rect = any_rect();
    let (dx, dy): (i32, i32) = (kani::any(), kani::any());
    let moved = rect.wrapped(Point { x: dx, y: dy });
    assert_eq!(moved.left.wrapping_sub(rect.left), dx);
    assert_eq!(moved.bottom.wrapping_sub(rect.bottom), dy);
    assert_eq!(moved.wrapped(Point { x: dx.wrapping_neg(), y: dy.wrapping_neg() }), rect);
}
