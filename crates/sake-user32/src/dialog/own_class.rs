//! WM_CTLCOLOR* の既定の処理 (DefWindowProc と DefDlgProc で同じ)。

use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use crate::User;
use super::super::syscolor::{Color, system_color};

/// WM_CTLCOLORDLG。
pub(crate) const WM_CTLCOLORDLG: u32 = 0x0136;

/// WM_CTLCOLOR* の既定の、DC の背景の色とブラシの色の番号 (文字の色はどれも COLOR_WINDOWTEXT)。
///
/// # 契約
/// - 拒む: WM_CTLCOLORSCROLLBAR (点の模様のブラシ) と WM_CTLCOLOR* の他は `None`
/// - 後: WM_CTLCOLOREDIT と WM_CTLCOLORLISTBOX は COLOR_WINDOW、他は COLOR_3DFACE @test(sake::guests ctlpaint::the_default_host_matches_windows) @kani(user_dialog_color_messages)
#[must_use]
pub(crate) const fn color_of(message: u32) -> Option<Color> {
    match message {
        0x0133 | 0x0134 => Some(Color::Window),
        0x0132 | 0x0135 | 0x0136 | 0x0138 => Some(Color::Face3d),
        _ => None,
    }
}

/// WM_CTLCOLOR* `message` の既定の処理: DC `dc` に色を置き、システムの色のブラシを返す (DefWindowProcA と DefDlgProcA で同じ)。
///
/// # 契約
/// - 拒む: [`color_index`] の拒むメッセージなら `None` で何も変えない
/// - 後: DC の文字の色が COLOR_WINDOWTEXT、背景の色が [`color_index`] の色で、そのブラシ @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests defctl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Option<u32>)]
pub(crate) fn color_brush(ctx: &mut Ctx<'_, '_, User>, message: u32, dc: u32) -> Option<u32> {
    if message == 0x0137 {
        super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(Color::Face3d.index()), system_color(20));
        return Some(crate::control::scrollbar::track_brush(ctx));
    }
    let back = color_of(message)?.index();
    super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(Color::WindowText.index()), system_color(back));
    Some(super::super::needs::system_brush(ctx, back))
}
