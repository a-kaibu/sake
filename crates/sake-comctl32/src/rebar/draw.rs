//! 帯の地を DC に描く。何を描くかは [`sake_comctl32_core::rebar::paint`] が決める。

use super::*;
use sake::win::api::TRUE;
use sake_comctl32_core::rebar::paint::{Fill, Shade};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Rgb;
use sake_user32::syscolor::system_color;

/// 版 6 の地と線の色。
const PAPER: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
const FAINT: Rgb = Rgb { red: 0xDC, green: 0xDC, blue: 0xDC };
const DARK: Rgb = Rgb { red: 0xB4, green: 0xB4, blue: 0xB4 };
const LIGHT: Rgb = Rgb { red: 0xF4, green: 0xF7, blue: 0xFC };

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Shadow => system_color(16),
        Shade::Highlight => system_color(20),
        Shade::Paper => PAPER,
        Shade::Faint => FAINT,
        Shade::Dark => DARK,
        Shade::Light => LIGHT,
    }
}

/// WM_ERASEBKGND (wParam の DC): 帯の地を描いて TRUE。
///
/// # 契約
/// - 拒む: 帯の無い ReBar、DC でないハンドルなら `End`
/// - 後: 地と線を DC に描いて TRUE @test(sake::guests rebarpaint::the_default_host_matches_windows) @test(sake::guests rebarpaint6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(super) fn erase(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, dc: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, Comctl32Case::RebarMessage);
    let size = crate::status::extent(ctx.under().user.window(hwnd).ok_or_else(refuse)?.client());
    let version6 = held(ctx.dll_mut(), hwnd)?.version6;
    let placed = bands::placed(ctx, hwnd)?;
    let fills = sake_comctl32_core::rebar::paint::erase(&placed, size, version6).ok_or_else(refuse)?;
    let mut ops = Vec::with_capacity(fills.len());
    for Fill { rect, shade } in fills {
        let area = sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, [rect.left, rect.top, rect.right, rect.bottom])?;
        ops.push(Op::Fill(area, color(shade)));
    }
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &ops)?;
    Ok(Reply::Return(TRUE))
}
