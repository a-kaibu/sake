//! 描き方の設定を読む関数。

use crate::status::Answer;
use crate::Gdiplus;
use crate::objects;
use crate::status::Status;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::GpGraphics;
use sake::win::ctx::Ctx;
use super::Graphics;

/// `GdipGetCompositingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は合成の仕方を書いて Ok @test(sake::guests gdipmode::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_compositing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCompositingMode", graphics.0, out, |held: &Graphics| Ok(held.mode))
}

/// `GdipGetCompositingQuality(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は色の混ぜ方の質を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_compositing_quality(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCompositingQuality", graphics.0, out, |held: &Graphics| Ok(held.quality))
}

/// `GdipGetInterpolationMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 描く先が NULL なら InvalidParameter、他は補間の仕方の番号を書いて Ok。出力先は NULL でも確かめずに書いて access violation @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_interpolation_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    match objects::held_object::<Graphics>(ctx, "GdipGetInterpolationMode", graphics.0)? {
        Ok(held) => Ok(Reply::after(ctx.write_or_raise(out, &held.interpolation.to_le_bytes())?, Status::Ok.reply())),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipGetPageScale(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は倍率を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_page_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetPageScale", graphics.0, out, |held: &Graphics| Ok(held.page.scale.bits()))
}

/// `GdipGetPageUnit(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は長さの単位を書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_page_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetPageUnit", graphics.0, out, |held: &Graphics| Ok(held.page.unit.number()))
}

/// `GdipGetRenderingOrigin(描く先, x の出力先, y の出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、kome の失敗なら `End`
/// - 後: どれかが NULL なら InvalidParameter、他は原点を書いて Ok。書けなければ access violation @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_rendering_origin(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, across, down): (GpGraphics, Va, Va)) -> Result<Reply, End> {
    let [x, y] = match objects::held_for_output::<Graphics>(ctx, "GdipGetRenderingOrigin", graphics.0, across)? {
        Ok(held) => held.origin,
        Err(status) => return Ok(status.reply()),
    };
    if down.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    objects::tell_pair(ctx, [(across, x), (down, y)])
}

/// `GdipGetSmoothingMode(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は縁の滑らかさを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_smoothing_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetSmoothingMode", graphics.0, out, |held: &Graphics| Ok(held.smoothing))
}

/// `GdipGetTextContrast(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の濃さの強め方を書いて Ok @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_contrast(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetTextContrast", graphics.0, out, |held: &Graphics| Ok(held.contrast))
}

/// `GdipGetTextRenderingHint(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は文字の滑らかさを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_rendering_hint(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, out): (GpGraphics, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetTextRenderingHint", graphics.0, out, |held: &Graphics| Ok(held.hint))
}
