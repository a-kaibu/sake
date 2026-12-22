//! 子のウィンドウの純粋な規則の証明。

use super::{insets, notify, placed};
use crate::win::cases::User32Case;
use crate::win::user32::frame::Insets;

/// 枠の幅は WS_EX_CLIENTEDGE だけで決まり、測った様式の外は拒む。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_insets() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let measured = style & 0xE9FF_0000 == 0x4000_0000 && ex_style & 0xFFFE_FDFF == 0;
    match insets(style, ex_style) {
        Ok(Insets { border, top }) => {
            assert!(measured);
            assert_eq!(border, top);
            assert_eq!(border, if ex_style & 0x200 == 0 { 0 } else { 2 });
        }
        Err(case) => {
            assert!(!measured);
            assert!(matches!(case, User32Case::ChildStyle));
        }
    }
}

/// 長方形は親のクライアントの左上に位置を足し、渡した大きさを持つ。任意の左上・位置・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_rect() {
    let origin: (i32, i32) = (kani::any(), kani::any());
    let given: [u32; 4] = kani::any();
    let [x, y, cx, cy] = given;
    let measured = x != 0x8000_0000 && y != 0x8000_0000 && cx < 0x8000_0000 && cy < 0x8000_0000;
    match placed(origin, given) {
        Ok(rect) => {
            assert!(measured);
            assert_eq!(rect.left.wrapping_sub(origin.0).cast_unsigned(), x);
            assert_eq!(rect.top.wrapping_sub(origin.1).cast_unsigned(), y);
            assert_eq!(rect.right.wrapping_sub(rect.left).cast_unsigned(), cx);
            assert_eq!(rect.bottom.wrapping_sub(rect.top).cast_unsigned(), cy);
        }
        Err(case) => {
            assert!(!measured);
            assert!(matches!(case, User32Case::ChildPlacement));
        }
    }
}

/// WM_PARENTNOTIFY の wParam は、下の語が知らせ、上の語が番号の下の 16 ビット。任意の知らせと番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_notify() {
    let (event, id): (u32, u32) = (kani::any(), kani::any());
    let word = notify(event, id);
    assert_eq!(word & 0xFFFF, event & 0xFFFF);
    assert_eq!(word >> 16, id & 0xFFFF);
}
