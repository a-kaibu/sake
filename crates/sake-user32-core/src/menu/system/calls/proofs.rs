//! システムメニューの様式と、項目の指し方の性質。

use super::{SystemMenu, is_captioned_popup, placed, system_menu};

/// システムメニューは、題名の欄のある隠れた重なるウィンドウかポップアップの測った様式と、WS_VISIBLE を足した題名の欄・システムメニュー・
/// 最小化のボタンのポップアップと、見える WS_OVERLAPPEDWINDOW だけで答え、WS_SYSMENU の有無だけで決まる。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_measured_system_menu_style() {
    let style: u32 = kani::any();
    let hidden = style & 0x00C0_0000 == 0x00C0_0000 && style & !0x86CF_0000 == 0;
    let popup = style & !0x1200_0000 == 0x8000_0000 | 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0400_0000;
    let form = style & !0x0200_0000 == 0x14CA_0000;
    let overlapped = style & !0x0700_0000 == 0x10CF_0000;
    let child = style & !0x1620_0000 == 0x40CC_0000;
    let expected = if style & 0x0008_0000 == 0 { SystemMenu::Absent } else { SystemMenu::Standard };
    assert!(system_menu(style) == (hidden || popup || form || overlapped || child).then_some(expected));
}

/// 上位の 16 ビットの旗はどれも拒み、他は MF_BYPOSITION (0x400) だけで決まる。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_removed_menu_index() {
    let flags: u32 = kani::any();
    assert_eq!(placed(flags), if flags > 0xFFFF { None } else { Some(flags & 0x400 == 0x400) });
}

/// 題名の欄のあるポップアップは、WS_POPUP と WS_CLIPCHILDREN の他が題名の欄・システムメニュー・最小化のボタン・WS_CLIPSIBLINGS の様式だけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_captioned_popup() {
    let style: u32 = kani::any();
    let body = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0400_0000;
    assert_eq!(is_captioned_popup(style), style & !0x0200_0000 == 0x8000_0000 | body);
}
