//! GDI+ の描く先の切り抜きの関数。
//!
//! 切り抜きは装置の画素の集まりで持つ (`sake_gdiplus_rules::clip`)。設定したときの変換と長さの単位で画素にし、
//! 後で変換を替えても動かない (guest/gdipclip.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::GpGraphics;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::clip::calls;
use sake_gdiplus_rules::clip::{Block, bounds_of};

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::graphics::{Graphics, Settings};
use crate::objects;
use crate::paint;
use crate::status::{Answer, Status};

/// 切り抜きの関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    calls::State { graphics: gdiplus.objects.graphics_table(), guest: Guest::new(env, process) }
}

/// 切り抜きの関数。
pub static APIS: [Api; 8] = [
    api!(Gdiplus, "GdipGetClipBounds", narrow pure(view) calls::get_clip_bounds),
    api!(Gdiplus, "GdipGetVisibleClipBounds", get_visible_clip_bounds),
    api!(Gdiplus, "GdipIsClipEmpty", narrow pure(view) calls::is_clip_empty),
    api!(Gdiplus, "GdipIsVisibleClipEmpty", is_visible_clip_empty),
    api!(Gdiplus, "GdipResetClip", narrow pure(view) calls::reset_clip),
    api!(Gdiplus, "GdipSetClipRect", narrow pure(view) calls::set_clip_rect),
    api!(Gdiplus, "GdipSetClipRectI", narrow pure(view) calls::set_clip_rect_i),
    api!(Gdiplus, "GdipTranslateClip", narrow pure(view) calls::translate_clip),
];

/// 見える範囲 (切り抜きのうち絵の中の描いてよい画素) を含む長方形と、描く先の設定。
fn seen(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, graphics: u32) -> Result<Result<(Option<Block>, Settings), Status>, End> {
    let held = match objects::held_object::<Graphics>(ctx, api, graphics)? {
        Ok(held) => held,
        Err(status) => return Ok(Err(status)),
    };
    let settings = held.settings();
    Ok(paint::surface_of(ctx, api, &held)?.map(|surface| (settings.seen().met(&surface).bounds(), settings)))
}

/// `GdipGetVisibleClipBounds(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`seen`] の拒むものと、回転か傾きのある変換の下は `End`
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲を四つの REAL で書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn get_visible_clip_bounds(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetVisibleClipBounds";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (block, settings) = match seen(ctx, API, graphics.0)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let bounds = bounds_of(block, &settings.placing(), settings.page.dots()).ok_or_else(|| unsupported(API, GdiplusCase::UnmeasuredClip))?;
    let bytes = bounds.map(|value| value.bits().to_le_bytes());
    Ok(Reply::after(ctx.write_or_raise(out, bytes.as_flattened())?, Status::Ok.reply()))
}

/// `GdipIsVisibleClipEmpty(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`seen`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は見える範囲が空なら 1、他は 0 を書いて Ok @test(sake::guests gdipclip::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
fn is_visible_clip_empty(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let empty = match seen(ctx, "GdipIsVisibleClipEmpty", graphics.0)? {
        Ok((block, _)) => u32::from(block.is_none()),
        Err(status) => return Ok(status.reply()),
    };
    Ok(Reply::after(ctx.write_or_raise(out, &empty.to_le_bytes())?, Status::Ok.reply()))
}
