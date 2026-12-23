//! 子のウィンドウの純粋な規則の証明。

use super::{Drawing, Edge, insets, notify, placed, reorder_edge, told};
use crate::win::user32::{Family, Hwnd};
use crate::win::cases::User32Case;
use crate::win::user32::frame::Insets;

/// 枠の幅は WS_EX_CLIENTEDGE だけで決まり、測った様式の外は拒む。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_insets() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let measured = style & 0xE1FE_0000 == 0x4000_0000 && ex_style & 0xFFFE_FDDB == 0;
    match insets(style, ex_style) {
        Ok(Insets { border, top, edge }) => {
            assert!(measured);
            assert_eq!((border, top), (0, 0));
            assert_eq!(edge, if ex_style & 0x200 == 0 { 0 } else { 2 });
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

/// 端へ動かすのは、旗が 0x13 で後ろの窓が HWND_TOP か HWND_BOTTOM のときだけ。任意の後ろの窓と旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_reorder_edge() {
    let (after, flags): (u32, u32) = (kani::any(), kani::any());
    match reorder_edge(after, flags) {
        Some(Edge::Top) => assert!(after == 0 && flags == 0x13),
        Some(Edge::Bottom) => assert!(after == 1 && flags == 0x13),
        None => assert!(flags != 0x13 || after > 1),
    }
}

/// 作成と破棄の知らせは子の親だけに届き、親の無いウィンドウと WS_EX_NOPARENTNOTIFY の子は知らせない。任意の番号と拡張の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_tells() {
    let (parent, id, ex_style): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert_eq!(told(Family::Child { parent: Hwnd(parent), id }, ex_style), if ex_style & 4 == 0 { Some(Hwnd(parent)) } else { None });
    assert_eq!(told(Family::Owned { owner: Hwnd(parent) }, ex_style), None);
    assert_eq!(told(Family::Top, ex_style), None);
}

/// 見せる間に枠と背景を描くのは、WS_CLIPCHILDREN の親の中だけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_drawing() {
    let style: u32 = kani::any();
    assert_eq!(Drawing::under(style) == Drawing::Now, style & 0x0200_0000 != 0);
}
