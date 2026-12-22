//! 画素: ビットマップの描画、SetPixel・GetPixel。

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// DC の論理の (x, y) へ、DIB のビットマップ `bitmap` の全体をそのまま写す (IPicture::Render の、絵と同じ大きさで
/// 上下を返さない描画)。
///
/// # 契約
/// - 拒む: `target` の拒む DC、DIB でないビットマップ、写す矩形の一部が DC の clip (面の外か DC の clip) で欠ける (Windows で
///   測っていない)、`blit` の拒むものは `End`
/// - 後: 矩形の画素を転送先の形式にして書く @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `blit` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i32, i32), Hgdi) -> Result<(), End>)]
pub(crate) fn draw_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i32, i32), bitmap: Hgdi) -> Result<(), End> {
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
    blit(ctx, api, &target, area, (&source, (area.left.wrapping_neg(), area.top.wrapping_neg())), (SRCCOPY, &Pattern::Solid(0)))
}

/// DC の画素の (x, y) へ、ビットマップ `bitmap` の全体をそのまま写す (像の Static。DC の clip の外は描かない)。
///
/// # 契約
/// - 拒む: `draw_target` の拒む DC、ビットマップでないハンドルと既定の 1 ビットのビットマップ、`blit` の拒むものは `End`
/// - 後: clip の中の矩形の画素を転送先の形式にして書く @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `blit` に従う
///
/// 篩型で絞らない: 位置はどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), Hgdi) -> Result<(), End>)]
pub(in crate::win::gdi32) fn copy_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i64, i64), bitmap: Hgdi) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => Pixels::Guest(dib.clone()),
        Some(Bitmap::Device(device)) => device_pixels(api, bitmap, device)?,
        Some(Bitmap::Default) | None => return Err(unsupported(api, Gdi32Case::DrawDefaultMonoBitmap)),
    };
    let Area { right: width, bottom: height, .. } = source.layout().bounds();
    let area = Area { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(height) };
    blit(ctx, api, &target, area, (&source, (x.saturating_neg(), y.saturating_neg())), (SRCCOPY, &Pattern::Solid(0)))
}

/// 転送元の矩形 `from` の画素を、行の順に転送先の形式の生の値にする。
///
/// # 契約
/// - 拒む: 帯を読めないか、`convert` が拒めば `End`
/// - 後: 矩形の画素を行の順に、転送先の形式の生の値にした列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Pixels, Area, &Pixels) -> Result<Vec<u32>, End>)]
pub(super) fn source_pixels(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: &Pixels, from: Area, dest: &Pixels) -> Result<Vec<u32>, End> {
    let band = band_of(source, from)?;
    let bytes = read_target_band(ctx, source, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let mut pixels = Vec::new();
    for row in coord(from.top)?..coord(from.bottom)? {
        for column in coord(from.left)?..coord(from.right)? {
            let raw = band.get(&bytes, column, row).ok_or(state("帯の外の画素"))?;
            pixels.push(convert(api, raw, source, dest)?);
        }
    }
    Ok(pixels)
}

/// 転送元の DC と DIB。
///
/// # 契約
/// - 拒む: NULL か、`target` の拒むものは `End`
/// - 後: 転送元の DC と画素と clip
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn target_of_source(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    if handle == 0 {
        return Err(unsupported(api, Gdi32Case::RopWithSourceNullDc));
    }
    draw_target(ctx, api, handle)
}

/// 色を COLORREF から読む。
///
/// # 契約
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`
/// - 後: COLORREF の赤・緑・青
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<Rgb, End>)]
pub(super) fn color(api: &'static str, value: u32) -> Result<Rgb, End> {
    Rgb::from_colorref(value).ok_or(unsupported(api, Gdi32Case::PaletteColor))
}

/// 論理の点の装置の座標。clip の外なら `None`。
///
/// # 契約
/// - 拒む: 装置の座標が clip の外なら `None`
/// - 後: 論理の点の装置の座標の 1×1 の矩形
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Target, u32, u32) -> Option<Area>)]
pub(super) fn point(target: &Target, x: u32, y: u32) -> Option<Area> {
    let (x, y) = target.dc.device(x.cast_signed(), y.cast_signed());
    target.clip.contains(x, y).then_some(Area::at(x, y, 1, 1))
}

/// # 契約
/// - 拒む: DC でない、PALETTEINDEX・PALETTERGB の色、色表が空の DIB、帯を読み書きできなければ `End`。clip の外なら CLR_INVALID
/// - 後: 画素を色の形式の値にし、書いた値の色 (形式で表せる色へ丸めた色) の COLORREF を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `paint` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_pixel(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, value): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetPixel";
    if let Some((bitmap, index)) = device_point(ctx, dc, x, y) {
        let Some(index) = index else { return Ok(Reply::Return(CLR_INVALID)) };
        let device = ctx.dll_mut().device_mut(bitmap).ok_or(state("装置のビットマップが無い"))?;
        if matches!(device.spare, crate::win::gdi32::Spare::Kept(_)) {
            return Err(unsupported(API, Gdi32Case::KeptSpareBytes));
        }
        let written = device::rounded(API, device.format, value)?;
        let pixel = device.pixels.get_mut(index).ok_or(state("装置のビットマップの外の画素"))?;
        *pixel = written;
        device.forget_spare(index..index.saturating_add(1));
        return Ok(Reply::Return(written.colorref()));
    }
    let target = draw_target(ctx, API, dc)?;
    let wanted = color(API, value)?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette());
    // SetPixel は 1 bpp でも最近色。ペン描画の完全一致とは異なる (gdi.golden の dib1.setpixel.near)。
    let raw = if depth == Depth::Indexed1 { wanted.nearest(palette) } else { to_raw(wanted, depth, palette) };
    let raw = raw.ok_or(unsupported(API, Gdi32Case::DibEmptyColorTable))?;
    paint(ctx, &target.pixels, at, |_, _, _| Ok(raw))?;
    // 返すのは書いた画素の色 (形式で表せる色へ丸めた後)。
    let written = from_raw(raw, depth, palette).ok_or(state("書いた画素の色"))?;
    Ok(Reply::Return(written.colorref()))
}

/// # 契約
/// - 拒む: DC でない、色表の外の番号の画素、帯を読めなければ `End`。clip の外なら CLR_INVALID
/// - 後: 画素の色の COLORREF
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_pixel(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetPixel";
    if let Some((bitmap, index)) = device_point(ctx, dc, x, y) {
        let Some(index) = index else { return Ok(Reply::Return(CLR_INVALID)) };
        let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return Err(state("装置のビットマップが無い")) };
        let found = device.pixels.get(index).ok_or(state("装置のビットマップの外の画素"))?;
        return Ok(Reply::Return(found.colorref()));
    }
    let target = draw_target(ctx, API, dc)?;
    let Some(at) = point(&target, x, y) else { return Ok(Reply::Return(CLR_INVALID)) };
    let band = band_of(&target.pixels, at)?;
    let bytes = read_target_band(ctx, &target.pixels, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let raw = band.get(&bytes, coord(at.left)?, coord(at.top)?).ok_or(state("帯の外の画素"))?;
    let found = from_raw(raw, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(API, Gdi32Case::PixelOutsideColorTable))?;
    Ok(Reply::Return(found.colorref()))
}
