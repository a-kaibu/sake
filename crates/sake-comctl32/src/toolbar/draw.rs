//! 帯の絵を DC に描く。何を描くかは [`sake_comctl32_core::toolbar::paint`] が決める。

use super::*;
use crate::imagelist::shaping;
use sake_comctl32_core::toolbar::paint::{Draw, Shade};
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::Rgb;
use sake_gdi32::{Gdi, Hgdi};
use sake_user32::syscolor::system_color;

/// 版 6 の区切りの二本の線の色。
const GROOVE_DARK: Rgb = Rgb { red: 0x84, green: 0x84, blue: 0x84 };
const GROOVE_LIGHT: Rgb = Rgb { red: 0xF5, green: 0xF5, blue: 0xF5 };

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Highlight => system_color(20),
        Shade::Light => system_color(22),
        Shade::Shadow => system_color(16),
        Shade::DarkShadow => system_color(21),
        Shade::Text => system_color(18),
        Shade::GrooveDark => GROOVE_DARK,
        Shade::GrooveLight => GROOVE_LIGHT,
    }
}

/// DC `dc` に `ops` を描く。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::draw`] の拒むもの
/// - 後: [`sake_gdi32::look::draw`] と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake_gdi32::look::draw`] に従う
fn put(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, ops: &[Op]) -> Result<(), End> {
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, ops)
}

/// DC の論理の矩形の、描く面の矩形。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
fn area(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, rect: [i32; 4]) -> Result<sake_gdi32::surface::Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, rect)
}

/// 画像の形の画素を `shade` で塗る。
///
/// # 契約
/// - 拒む: [`shaping::silhouette`] と [`put`] の拒むもの
/// - 後: 形の画素だけが `shade` の色 @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
fn shape(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, image: (u32, u32), (at, shade): (sake_geom::Point<i32>, Shade)) -> Result<(), End> {
    let (width, covered) = shaping::silhouette(ctx, API, image)?;
    let mut ops = Vec::new();
    for run in sake_comctl32_core::toolbar::paint::runs(width, &covered) {
        ops.push(Op::Fill(area(ctx, dc, sake_comctl32_core::toolbar::paint::placed(run, at))?, color(shade)));
    }
    put(ctx, dc, &ops)
}

/// WM_PAINT (wParam の DC): 帯を描いて 0。
///
/// # 契約
/// - 拒む: wParam が 0、記録していないボタンの状態と様式、CreateToolbarEx の Windows の画像の帯、DC でないハンドルなら `End`
/// - 後: 帯を DC に描く。DC に選んでいるフォントは変えない @test(sake::guests toolbarpaint::the_default_host_matches_windows) @test(sake::guests toolbarpaint6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, dc: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, Comctl32Case::ToolbarMessage);
    if dc == 0 {
        return Err(refuse());
    }
    let style = window_style(ctx, hwnd)?;
    let (width, height) = sake_user32::screen::client_size(&ctx.under().user, Hwnd(hwnd)).ok_or_else(refuse)?;
    let client = sake_geom::Size { width: i32::try_from(width).map_err(|_| refuse())?, height: i32::try_from(height).map_err(|_| refuse())? };
    let held = bar(ctx.dll_mut(), hwnd)?;
    let (images, font) = (held.state.images, held.font);
    let draws = held.state.paint(style, client).ok_or_else(refuse)?;
    let texts: Vec<Option<Vec<u8>>> = held.state.buttons.iter().map(|button| button.label.as_ref().map(|label| label.text.clone())).collect();
    let before = ctx.on::<Gdi>().dll_mut().lend_font(Hgdi(dc), font).ok_or_else(refuse)?;
    for draw in draws {
        match draw {
            Draw::Fill(rect, shade) => {
                let fill = Op::Fill(area(ctx, dc, [rect.left, rect.top, rect.right, rect.bottom])?, color(shade));
                put(ctx, dc, &[fill])?;
            }
            Draw::Image { index, at } => shaping::draw_clear(ctx, API, (images, index), (dc, (at.x, at.y)))?,
            Draw::Shape { index, at, shade } => shape(ctx, dc, (images, index), (at, shade))?,
            Draw::Label { button, at, shade } => {
                let start = area(ctx, dc, [at.x, at.y, at.x, at.y])?;
                let text = texts.get(button).cloned().flatten().ok_or_else(refuse)?;
                // 無効の文字は白黒の画素で写る。
                let smoothing = if shade == Shade::Text { Smoothing::Font } else { Smoothing::Never };
                put(ctx, dc, &[Op::Text((start.left, start.top), text, color(shade), smoothing)])?;
            }
        }
    }
    ctx.on::<Gdi>().dll_mut().restore_font(Hgdi(dc), before);
    Ok(Reply::Return(0))
}
