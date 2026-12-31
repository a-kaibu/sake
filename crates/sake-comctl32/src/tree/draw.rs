//! 木の絵を DC に描く。何を描くかは [`sake_comctl32_core::tree::paint`] が決める。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_comctl32_core::tree::control::{Canvas, Name};
use sake_comctl32_core::tree::metrics::Client;
use sake_comctl32_core::tree::paint::{Channels, Draw, Ink, mixed};
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Rgb};
use sake_gdi32::{Gdi, Hgdi};
use sake_geom::Rect;
use sake_user32::syscolor::system_color;

use super::API;
use crate::Comctl32;
use crate::cases::Comctl32Case;

/// 色の番号の色。
fn color(ink: Ink) -> Rgb {
    system_color(match ink {
        Ink::Window => 5,
        Ink::Text => 8,
        Ink::Line => 17,
        Ink::Highlight => 13,
        Ink::HighlightText => 14,
        Ink::Face => 15,
    })
}

/// DC の論理の矩形の、描く面の矩形。
fn area(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, rect: Rect<i32>) -> Result<Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, [rect.left, rect.top, rect.right, rect.bottom])
}

/// 焦点の点線の色。
fn dotted(ground: Ink, letters: Ink) -> Rgb {
    let channels = |Rgb { red, green, blue }| [red, green, blue];
    let [red, green, blue] = mixed(Channels { one: channels(color(ground)), other: channels(color(letters)) });
    Rgb { red, green, blue }
}

/// 焦点の枠 `at`: x + y が偶数の画素は地と文字の色の排他的論理和、奇数の画素は黒。
fn focus(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, at: Rect<i32>, both: Rgb) -> Result<Vec<Op>, End> {
    let edges = [
        Rect { bottom: at.top.saturating_add(1), ..at },
        Rect { top: at.bottom.saturating_sub(1), ..at },
        Rect { top: at.top.saturating_add(1), bottom: at.bottom.saturating_sub(1), right: at.left.saturating_add(1), ..at },
        Rect { top: at.top.saturating_add(1), bottom: at.bottom.saturating_sub(1), left: at.right.saturating_sub(1), ..at },
    ];
    let mut ops = Vec::new();
    for edge in edges {
        ops.push(Op::Fill(area(ctx, dc, edge)?, both));
    }
    ops.push(Op::Dots(area(ctx, dc, at)?, both));
    Ok(ops)
}

/// `canvas` を描く。DC に選んでいる書体は変えない。
///
/// # 契約
/// - 拒む: DC でないハンドル、ブラシでないハンドル、コードページに無い名前なら `End`
/// - 後: 地をブラシで塗り、続けて並びを描く @test(sake::guests treepaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Comctl32>, canvas: &Canvas) -> Result<(), End> {
    let refuse = || unsupported(API, Comctl32Case::TreeMessage);
    let dc = canvas.dc;
    let Client { width, height } = canvas.client;
    let whole = area(ctx, dc, Rect { left: 0, top: 0, right: width, bottom: height })?;
    let brush = Op::Brush(whole, Hgdi(canvas.brush));
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &[Op::Within(whole), brush])?;
    let before = ctx.on::<Gdi>().dll_mut().lend_font(Hgdi(dc), canvas.font).ok_or_else(refuse)?;
    for draw in &canvas.draws {
        let ops = match *draw {
            Draw::Fill(rect, ink) => vec![Op::Within(whole), Op::Fill(area(ctx, dc, rect)?, color(ink))],
            Draw::Focus { at, ground, letters } => {
                let mut ops = vec![Op::Within(whole)];
                ops.extend(focus(ctx, dc, at, dotted(ground, letters))?);
                ops
            }
            Draw::Picture { list, index, at } => {
                crate::imagelist::shaping::draw_present(ctx, API, (list, index), (dc, (at.x, at.y)))?;
                continue;
            }
            Draw::Label { item, at, ink } => {
                let Name { text, .. } = canvas.names.iter().find(|name| name.item == item).ok_or_else(refuse)?;
                let start = area(ctx, dc, Rect { left: at.x, top: at.y, right: at.x, bottom: at.y })?;
                vec![Op::Within(whole), Op::Text((start.left, start.top), text.clone(), color(ink), Smoothing::Font)]
            }
        };
        sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, &ops)?;
    }
    ctx.on::<Gdi>().dll_mut().restore_font(Hgdi(dc), before);
    Ok(())
}
