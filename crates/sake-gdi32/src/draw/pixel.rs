//! 画素: ビットマップの描画、SetPixel・GetPixel。

use sake_raster::geom::{Point, Size};
use crate::windowed::Pane;
use sake::win::args::{Color, Coord, Hdc};
use crate::colorref::ColorRef;
use crate::cases::Gdi32Case;
use super::*;
use sake_gdi32_core::transfer::{Move, sized_area};
use crate::mapping::{Lay, Mapped as _, bits};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;
use sake_gdi32_core::blt::{self, Source};
pub(super) use sake_gdi32_core::blt::{Mix, Placing};

/// DC の論理の (x, y) へ、DIB のビットマップ `bitmap` の全体をそのまま写す (IPicture::Render の、絵と同じ大きさで
/// 上下を返さない描画)。
///
/// # 契約
/// - 拒む: `target` の拒む DC、DIB でないビットマップ、写す矩形の一部が DC の clip (面の外か DC の clip) で欠ける (Windows で
///   測っていない)、`blit` の拒むものは `End`
/// - 後: 矩形の画素を転送先の形式にして書く @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `blit` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, Point<i32>, Hgdi) -> Result<(), End>)]
pub fn draw_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, Point { x, y }: Point<i32>, bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let Some(Bitmap::Dib(dib)) = ctx.dll().bitmap(bitmap) else {
        return Err(unsupported(api, Gdi32Case::PictureNotDib));
    };
    let source = Pixels::Guest(dib.clone());
    let layout = source.layout();
    let area = area(api, &target.dc, x.cast_unsigned(), y.cast_unsigned(), layout.width(), layout.height())?;
    if target.clip.intersect(area).areas() != [area] {
        return Err(unsupported(api, Gdi32Case::DrawingClippedByDc));
    }
    if matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(api, Gdi32Case::MixedMonoAndColorBlt));
    }
    blit(ctx, api, &target, area, Source { pixels: &source, mix: Mix::Same, shift: Move { to: Point { x: area.left, y: area.top }, from: Point { x: 0, y: 0 } }.shift() }, (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元 `source` から転送先 `target` への転送の、白黒と色の組 ([`blt::mix_of`])。
pub(super) fn mix_of(gdi: &Gdi, api: &'static str, source: &Target, target: &Target) -> Result<Mix, End> {
    blt::mix_of(gdi, source, target).map_err(|halt| stopped(api, halt))
}

/// DC の画素の (x, y) へ、ビットマップ `bitmap` の全体をそのまま写す (像の Static。DC の clip の外は描かない)。
///
/// # 契約
/// - 拒む: `draw_target` の拒む DC、ビットマップでないハンドルと既定の 1 ビットのビットマップ、システムのカーソルの絵、白黒と色の間の転送、`blit` の拒むものは `End`
/// - 後: clip の中の矩形の画素を転送先の形式にして書く @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `blit` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), Hgdi) -> Result<(), End>)]
pub(crate) fn copy_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i64, i64), bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => Pixels::Guest(dib.clone()),
        Some(Bitmap::Device(device)) => sake_gdi32_core::canvas::device_pixels(bitmap, device).map_err(|halt| stopped(api, halt))?,
        Some(Bitmap::Artwork(_)) => return Err(unsupported(api, Gdi32Case::ArtworkPixels)),
        Some(Bitmap::Default) | None => return Err(unsupported(api, Gdi32Case::DefaultMonoBitmapSource)),
    };
    let mono = |pixels: &Pixels| matches!(pixels, Pixels::Device { format: Format::Mono, .. });
    if mono(&source) != mono(&target.pixels) {
        return Err(unsupported(api, Gdi32Case::MixedMonoAndColorBlt));
    }
    let Area { right: width, bottom: height, .. } = source.layout().bounds();
    let area = sized_area(Point { x, y }, Size { width, height }).ok_or(state("矩形"))?;
    blit(ctx, api, &target, area, Source { pixels: &source, mix: Mix::Same, shift: Move { to: Point { x, y }, from: Point { x: 0, y: 0 } }.shift() }, (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元の矩形 `from` の画素を、行の順に転送先の形式の生の値にする ([`blt::source_pixels`])。
pub(super) fn source_pixels(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: &Pixels, from: Area, to: (&Pixels, Mix, Placing)) -> Result<Vec<u32>, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    blt::source_pixels(gdi, &mut sake::win::step::Guest::new(env, process), source, from, to).map_err(|halt| stopped(api, halt))
}

/// 転送元の DC と DIB。
pub(super) fn target_of_source(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    if handle == 0 {
        return Err(unsupported(api, Gdi32Case::RopWithSourceNullDc));
    }
    source_target(ctx, api, handle)
}

/// 論理の点の装置の座標。clip の外なら `None`。
pub(super) fn point(target: &Target, lay: &Lay, x: u32, y: u32) -> Option<Area> {
    let Point { x, y } = lay.point(x.cast_signed(), y.cast_signed());
    target.clip.contains(Point { x, y }).then_some(Area::at(Point { x, y }, Size { width: 1, height: 1 }))
}

/// 画素を色にし、書いた画素の色の COLORREF を返す。面か clip の外なら CLR_INVALID。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Color)) -> Result<Reply, End>)]
pub(crate) fn set_pixel(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Color)) -> Result<Reply, End> {
    Ok(Reply::Return(put_pixel(ctx, "SetPixel", args)?))
}

/// 論理の点の画素を色 `value` にする (SetPixel と SetPixelV)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Color)) -> Result<u32, End>)]
fn put_pixel(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, x, y, value): (Hdc, Coord, Coord, Color)) -> Result<u32, End> {
    if let Some((bitmap, index)) = device_point(ctx, api, dc.0, x.0.cast_unsigned(), y.0.cast_unsigned())? {
        let Some(index) = index else { return Ok(CLR_INVALID) };
        let device = ctx.dll_mut().device_mut(bitmap).ok_or(state("装置のビットマップが無い"))?;
        let written = device::rounded(api, device.format, value.0)?;
        let pixel = device.pixels.get_mut(index).ok_or(state("装置のビットマップの外の画素"))?;
        *pixel = written;
        device.paint_spare(index..index.saturating_add(1), 0);
        return Ok(written.colorref());
    }
    let target = draw_target(ctx, api, dc.0)?;
    let wanted = ctx.dll().ink(&target, api, ColorRef::new(value.0))?;
    let Some(at) = point(&target, &target.dc.pixel_lay(api, bits(ctx))?, x.0.cast_unsigned(), y.0.cast_unsigned()) else { return Ok(CLR_INVALID) };
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette());
    // SetPixel は 1 bpp でも最近色。ペン描画の完全一致とは異なる (gdi.golden の dib1.setpixel.near)。
    let raw = to_raw(wanted, depth, palette);
    let raw = raw.ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    paint(ctx, &target.pixels, at, |_, _, _| Ok(raw))?;
    // 返すのは書いた画素の色 (形式で表せる色へ丸めた後)。
    let written = from_raw(raw, depth, palette).ok_or(state("書いた画素の色"))?;
    Ok(written.colorref())
}

/// # 契約
/// - 拒む: NULL でない DC でないハンドル、`set_pixel` の拒むものは `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。面か clip の外なら最後のエラーを変えずに FALSE。他は画素を [`ColorRef::color`] の色にして TRUE @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `set_pixel` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Color)) -> Result<Reply, End>)]
pub(crate) fn set_pixel_v(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, value): (Hdc, Coord, Coord, Color)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    Ok(Reply::Return(match put_pixel(ctx, "SetPixelV", (dc, x, y, value))? {
        CLR_INVALID => FALSE,
        _ => TRUE,
    }))
}

/// 画素の色の COLORREF。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn get_pixel(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (Hdc, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "GetPixel";
    if let Some((bitmap, index)) = device_point(ctx, API, dc.0, x.0.cast_unsigned(), y.0.cast_unsigned())? {
        let Some(index) = index else { return Ok(Reply::Return(CLR_INVALID)) };
        let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return Err(state("装置のビットマップが無い")) };
        let found = device.pixels.get(index).ok_or(state("装置のビットマップの外の画素"))?;
        return Ok(Reply::Return(found.colorref()));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let Some(at) = point(&target, &target.dc.pixel_lay(API, bits(ctx))?, x.0.cast_unsigned(), y.0.cast_unsigned()) else { return Ok(Reply::Return(CLR_INVALID)) };
    if matches!(target.pixels, Pixels::Window { pane: Pane::Whole(_), .. }) {
        return Err(unsupported(API, Gdi32Case::WholeWindowRead));
    }
    let band = band_of(&target.pixels, at)?;
    let bytes = read_target_band(ctx, &target.pixels, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let raw = band.get(&bytes, Point { x: coord(at.left)?, y: coord(at.top)? }).ok_or(state("帯の外の画素"))?;
    let found = from_raw(raw, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(API, Gdi32Case::PixelOutsideColorTable))?;
    Ok(Reply::Return(found.colorref()))
}
