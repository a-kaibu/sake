//! 子の長方形と親への知らせの証明。

use sake_geom::Point;

use sake_geom::Rect;

use sake_winapi::args::Hwnd;

use super::parent::told;
use super::showing::Drawing;
use super::{Asked, Notice, born, defaulted, notification, placed, without_bars};
use crate::window::Family;

/// 長方形は親のクライアントの左上に位置を足し、渡した大きさを持つ。任意の左上・位置・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_rect() {
    let origin = Point { x: kani::any(), y: kani::any() };
    let (x, y, cx, cy): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let measured = x != 0x8000_0000 && y != 0x8000_0000 && cx < 0x8000_0000 && cy < 0x8000_0000;
    match placed(origin, Asked { x, y, cx, cy }) {
        Some(rect) => {
            assert!(measured);
            assert_eq!(rect.left.wrapping_sub(origin.x).cast_unsigned(), x);
            assert_eq!(rect.top.wrapping_sub(origin.y).cast_unsigned(), y);
            assert_eq!(rect.right.wrapping_sub(rect.left).cast_unsigned(), cx);
            assert_eq!(rect.bottom.wrapping_sub(rect.top).cast_unsigned(), cy);
        }
        None => assert!(!measured),
    }
}

/// 作る子は負でない大きさを持ち、CW_USEDEFAULT の x は位置の、cx は大きさの両方を 0 にする。任意の左上・位置・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_born() {
    let given = Asked { x: kani::any(), y: kani::any(), cx: kani::any(), cy: kani::any() };
    let asked = defaulted(given);
    assert_eq!((asked.x, asked.y), if given.x == 0x8000_0000 { (0, 0) } else { (given.x, given.y) });
    assert_eq!((asked.cx, asked.cy), if given.cx == 0x8000_0000 { (0, 0) } else { (given.cx, given.cy) });
    let rect = born(Point { x: kani::any(), y: kani::any() }, asked);
    assert_eq!(rect.right.wrapping_sub(rect.left), asked.cx.cast_signed().max(0));
    assert_eq!(rect.bottom.wrapping_sub(rect.top), asked.cy.cast_signed().max(0));
}

/// WM_PARENTNOTIFY の wParam は、下の語が知らせ、上の語が番号の下の 16 ビット。任意の知らせと番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_notify() {
    let (message, id): (u32, u32) = (kani::any(), kani::any());
    let word = notification(Notice { message, id });
    assert_eq!(word & 0xFFFF, message & 0xFFFF);
    assert_eq!(word >> 16, id & 0xFFFF);
}

/// スクロールバーを除いたクライアントは、任意の様式と長方形で、左上を変えず、WS_VSCROLL (0x200000) と WS_HSCROLL (0x100000) の
/// ある側だけを 17 縮め、縮めた後も幅と高さが残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_without_bars() {
    let client: Rect<i32> = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let style: u32 = kani::any();
    let (vertical, horizontal) = (style & 0x0020_0000 != 0, style & 0x0010_0000 != 0);
    let wide = i64::from(client.right) - 17 > i64::from(client.left) && client.right.checked_sub(17).is_some();
    let tall = i64::from(client.bottom) - 17 > i64::from(client.top) && client.bottom.checked_sub(17).is_some();
    let fits = (!vertical || wide) && (!horizontal || tall);
    match without_bars(client, style) {
        Some(inner) => {
            assert!(fits && (inner.left, inner.top) == (client.left, client.top));
            assert!(client.right.checked_sub(inner.right) == Some(if vertical { 17 } else { 0 }));
            assert!(client.bottom.checked_sub(inner.bottom) == Some(if horizontal { 17 } else { 0 }));
        }
        None => assert!(!fits),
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
