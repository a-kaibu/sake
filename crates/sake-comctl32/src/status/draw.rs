//! 帯の絵を DC に描く。何を描くかは [`sake_comctl32_core::status::paint`] が決める。

use super::*;
use sake::win::kernel32::codepage;
use sake_comctl32_core::status::paint::{Draw, Room, Shade};
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Rgb};
use sake_gdi32::{Gdi, Hgdi};
use sake_user32::syscolor::system_color;

/// 版 6 の区切りの線と、つまみの点の色。
const SEPARATOR: Rgb = Rgb { red: 0xD7, green: 0xD7, blue: 0xD7 };
const DOT: Rgb = Rgb { red: 0xBF, green: 0xBF, blue: 0xBF };

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Highlight => system_color(20),
        Shade::Shadow => system_color(16),
        Shade::Separator => SEPARATOR,
        Shade::Dot => DOT,
    }
}

/// DC の論理の矩形の、描く面の矩形。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests statuspaint::the_default_host_matches_windows)
fn area(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, rect: sake_geom::Rect<i32>) -> Result<Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, [rect.left, rect.top, rect.right, rect.bottom])
}

/// WM_SETFONT: 帯の書体を `font` にする。版 5.82 は帯の高さも合わせて置き直す。
///
/// # 契約
/// - 拒む: 書体が 0 か、書体でないハンドルなら `End`
/// - 後: WM_GETFONT はその書体で、版 5.82 の帯はその書体の高さになる @test(sake::guests statuspaint::the_default_host_matches_windows)
pub(super) fn set_font(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, font: u32) -> Result<Reply, End> {
    if font == 0 {
        return Err(unsupported(API, Comctl32Case::StatusMessage));
    }
    let (tall, leading) = sake_user32::controls::tall_and_leading(&mut ctx.on::<User>(), API, Hgdi(font))?;
    let bar = held(ctx.dll_mut(), hwnd)?;
    let version6 = bar.version6;
    if !version6 {
        bar.height = status::height(status::Letters { tall, leading }, false);
    }
    let (old, lent) = (core::mem::replace(&mut bar.font, font), core::mem::replace(&mut bar.lent, true));
    if !lent {
        sake_user32::controls::delete(&mut ctx.on::<User>(), Hgdi(old));
    }
    if version6 { Ok(Reply::Return(0)) } else { settle(ctx, hwnd) }
}

/// WM_PAINT (wParam の DC): 帯を描いて 0。
///
/// # 契約
/// - 拒む: wParam が 0、記録していない区画の形、コードページに無い文字、DC でないハンドルなら `End`
/// - 後: 帯を DC に描く。DC に選んでいる書体は変えない @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statuspaint6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, dc: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, Comctl32Case::StatusMessage);
    if dc == 0 {
        return Err(refuse());
    }
    let window = ctx.under().user.window(hwnd).ok_or_else(refuse)?;
    let size = extent(window.client());
    let sake_user32::Family::Child { parent, .. } = window.family else {
        return Err(refuse());
    };
    let parent = ctx.under().user.window(parent.0).ok_or_else(refuse)?.style;
    let bar = held(ctx.dll_mut(), hwnd)?.clone();
    let grip = status::grip(parent, bar.version6).ok_or_else(refuse)?;
    let (_, tall) = sake_user32::controls::size(&mut ctx.on::<User>(), API, Hgdi(bar.font), b"")?;
    let draws = bar.paint(size, Room { grip, tall }).ok_or_else(refuse)?;
    let before = ctx.on::<Gdi>().dll_mut().lend_font(Hgdi(dc), bar.font).ok_or_else(refuse)?;
    for draw in draws {
        let ops = match draw {
            Draw::Fill(rect, shade) => vec![Op::Fill(area(ctx, dc, rect)?, color(shade))],
            Draw::Text { part, at, within } => {
                let units = &bar.parts.get(part).ok_or_else(refuse)?.text;
                let text = codepage::ansi(units, ctx.core().code_page).ok_or_else(refuse)?;
                let start = area(ctx, dc, sake_geom::Rect { left: at.x, top: at.y, right: at.x, bottom: at.y })?;
                vec![Op::Within(area(ctx, dc, within)?), Op::Text((start.left, start.top), text, system_color(18), Smoothing::Font)]
            }
        };
        sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &ops)?;
    }
    ctx.on::<Gdi>().dll_mut().restore_font(Hgdi(dc), before);
    Ok(Reply::Return(0))
}
