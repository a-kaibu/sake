//! 描く先を作る・消す・流し切る関数。

use crate::status::Answer;
use crate::Gdiplus;
use crate::image;
use crate::needs;
use crate::objects;
use crate::status::Status;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::EnumNumber;
use sake::win::args::GpGraphics;
use sake::win::args::GpImage;
use sake::win::args::Hdc;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::Graphics;
use super::Target;

/// `GdipCreateFromHDC(DC, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。DC でなければ NULL を書いて OutOfMemory で、GDI のハンドルでもなければ (NULL も) 最後のエラーは ERROR_INVALID_HANDLE。他は始めの設定の描く先のポインタを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hdc, Va)) -> Result<Reply, End>)]
pub(super) fn create_from_dc(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFromHDC";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match needs::is_dc(ctx, dc.0) {
        Some(true) => {
            let device = needs::program_clip(ctx, dc.0);
            return objects::give_object(ctx, API, Graphics { device, ..Graphics::on(Target::Dc(dc.0)) }, out);
        }
        Some(false) => {}
        None => ctx.set_last_error(WinError::INVALID_HANDLE)?,
    }
    objects::give_nothing(ctx, Status::OutOfMemory, out)
}

/// `GdipCreateFromHWND(ウィンドウ, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] と [`needs::absent_window`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。無いウィンドウなら NULL を書いて OutOfMemory で、最後のエラーは ERROR_INVALID_WINDOW_HANDLE。他 (NULL なら画面) は始めの設定の描く先のポインタを書いて Ok @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn create_from_window(ctx: &mut Ctx<'_, '_, Gdiplus>, (window, out): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFromHWND";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if window.0 == 0 || needs::has_window(ctx, window.0) {
        return objects::give_object(ctx, API, Graphics::on(Target::Window(window.0)), out);
    }
    let error = needs::absent_window(ctx, window.0)?;
    ctx.set_last_error(error)?;
    objects::give_nothing(ctx, Status::OutOfMemory, out)
}

/// `GdipDeleteGraphics(描く先)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は消して Ok。元の絵や DC は残る @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics,)) -> Result<Reply, End>)]
pub(super) fn delete_graphics(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics,): (GpGraphics,)) -> Result<Reply, End> {
    objects::discard_object::<Graphics>(ctx, "GdipDeleteGraphics", graphics.0)
}

/// `GdipFlush(描く先, 待ち方)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 描く先が NULL なら InvalidParameter、他は待ち方の番号によらず Ok。描いたものは呼ぶ前から絵にある @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, _intention): (GpGraphics, EnumNumber)) -> Result<Reply, End> {
    let held = objects::held_object::<Graphics>(ctx, "GdipFlush", graphics.0)?;
    Ok(match held {
        Ok(_) => Status::Ok,
        Err(status) => status,
    }
    .reply())
}

/// `GdipGetImageGraphicsContext(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`image::paintable`] と [`objects::give_object`] の拒むもの
/// - 後: 絵か出力先が NULL なら InvalidParameter で出力先に触れない。描けない色の並びなら NULL を書いて OutOfMemory、他は始めの設定の描く先のポインタを書いて Ok。絵を貸し出していても、描く先が既にあってもよい @test(sake::guests gdipgfx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_image_graphics_context(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetImageGraphicsContext";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match image::paintable(ctx, API, image.0)? {
        Ok(true) => objects::give_object(ctx, API, Graphics::on(Target::Image(image.0)), out),
        Ok(false) => objects::give_nothing(ctx, Status::OutOfMemory, out),
        Err(status) => Ok(status.reply()),
    }
}
