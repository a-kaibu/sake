//! 子のウィンドウの純粋な規則の証明。

use super::{Drawing, insets, told};
use crate::{Family, Hwnd};
use crate::cases::User32Case;
use crate::frame::Insets;

/// 枠の幅は WS_BORDER と WS_EX_CLIENTEDGE だけで決まり、測った様式の外は拒む。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_insets() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let measured = style & 0xE14C_0000 == 0x4000_0000 && (style & 0x0080_0000 == 0 || ex_style & 0x200 == 0) && (style & 0x1000_0000 == 0 || style & 0x0030_0000 == 0) && ex_style & 0xFFFC_FD5B == 0;
    let captioned = style & 0x40CC_0000 == 0x40CC_0000 && style & !0x56EC_FFFF == 0 && ex_style & !0x100 == 0;
    match insets(style, ex_style) {
        Ok(Insets { border: 8, top: 31, edge: 0 }) if captioned => {}
        Ok(Insets { border, top, edge }) => {
            assert!(measured && !captioned);
            let framed = if style & 0x0080_0000 == 0 { 0 } else { 1 };
            assert_eq!((border, top), (framed, framed));
            assert_eq!(edge, if ex_style & 0x200 == 0 { 0 } else { 2 } + if ex_style & 0x2_0000 == 0 { 0 } else { 1 });
        }
        Err(case) => {
            assert!(!measured && !captioned);
            assert!(matches!(case, User32Case::ChildStyle));
        }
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
