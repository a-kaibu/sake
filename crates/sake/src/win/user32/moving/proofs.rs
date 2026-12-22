//! 長方形を替える純粋な規則の証明。

use super::{kept, move_window_case};
use crate::win::cases::User32Case;
use crate::win::user32::{Family, Hwnd, Rect};

/// 任意の長方形。
fn any_rect() -> Rect {
    Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() }
}

/// 任意の家族の位置。
fn any_family() -> Family {
    match kani::any::<u8>() % 3 {
        0 => Family::Top,
        1 => Family::Owned { owner: Hwnd(kani::any()) },
        _ => Family::Child { parent: Hwnd(kani::any()), id: kani::any() },
    }
}

/// MoveWindow の測った形: 見えない、ゲストのクラスの子か、題名の欄があり WS_POPUP の無い親の無いウィンドウだけを通す。任意の様式・位置。
#[kani::proof]
#[kani::unwind(1)]
fn user_move_window_case() {
    let (shown, control, style): (bool, bool, u32) = (kani::any(), kani::any(), kani::any());
    let family = any_family();
    let result = move_window_case(shown, family, control, style);
    let measured = match family {
        Family::Child { .. } => !control,
        Family::Top | Family::Owned { .. } => style & 0x80C0_0000 == 0x00C0_0000 || style & 0x8004_0000 == 0x8000_0000,
    };
    assert_eq!(result.is_ok(), !shown && measured);
    if shown {
        assert!(matches!(result, Err(User32Case::MoveVisibleWindow)));
    }
}

/// 変わらないものの旗: 平行に動かしただけなら大きさ、右下だけを替えたなら左上が変わらず、二つの旗の他は立たない。任意の長方形。
#[kani::proof]
#[kani::unwind(1)]
fn user_move_kept() {
    let (old, new) = (any_rect(), any_rect());
    let flags = kept(old, new);
    assert_eq!(flags & !3, 0);
    assert_eq!(flags == 3, old == new);
    assert_eq!(flags & 2 != 0, (old.left, old.top) == (new.left, new.top));
    let (dx, dy): (i32, i32) = (kani::any(), kani::any());
    assert_eq!(kept(old, old.wrapped(dx, dy)) & 1, 1);
}

/// 平行に動かして戻せば元の長方形。任意の長方形と動き。
#[kani::proof]
#[kani::unwind(1)]
fn user_wrapped_rect() {
    let rect = any_rect();
    let (dx, dy): (i32, i32) = (kani::any(), kani::any());
    let moved = rect.wrapped(dx, dy);
    assert_eq!(moved.left.wrapping_sub(rect.left), dx);
    assert_eq!(moved.bottom.wrapping_sub(rect.bottom), dy);
    assert_eq!(moved.wrapped(dx.wrapping_neg(), dy.wrapping_neg()), rect);
}
