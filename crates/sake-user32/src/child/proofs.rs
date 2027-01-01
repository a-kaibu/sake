//! 子のウィンドウの純粋な規則の証明。

use super::{Drawing, insets, told};
use crate::{Family, Hwnd};
use crate::cases::User32Case;
use crate::frame::Insets;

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
