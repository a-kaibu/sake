//! アルファとキーの転送 (gdi32 の GdiAlphaBlend・GdiTransparentBlt と、同じ答えの msimg32 の AlphaBlend・TransparentBlt)。
//!
//! 全て Windows 実機 (guest/msimg.golden・guest/gdiblend.golden・guest/gditrans.golden) で測った。
//! - 転送先は DC の原点と clip に従う。転送元は DC の原点に従い、clip は見ない。
//! - 転送元の矩形が転送元のビットマップからはみ出れば、何も描かずに ERROR_INVALID_PARAMETER。転送先は clip で切るだけ。
//! - 画素の合わせ方と伸縮の番号は [`sake_gdi32_core::blend`]。

use crate::mapping::Mapped as _;
use sake_num::{Absent, OrAbsent};
use sake_gdi32_core::blend::{Bgra, Cells, Extents, Formula, Sample, Sizes, channels, packed};
use sake_raster::geom::{Point, Size};
use crate::cases::Gdi32Case;
use sake::win::args::{Blend, Color, Coord, Extent, Hdc};
use super::*;
use sake::win::error::WinError;
use crate::colorref::ColorRef;

/// 転送元の画素のアルファだけで、転送先に重ねた画素 (青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 後: 定数が 255 の [`Formula::Covered`] @test(sake::guests iconback::the_default_host_matches_windows)
#[must_use]
pub fn over(source: [u8; 4], target: [u8; 4]) -> [u8; 4] {
    Formula::Covered(0xFF).mixed(Cells { source, target }).absent(Absent::Omitted, target)
}

/// 面の画素が、測った形式 (32・24 ビット、16 ビットの 5-5-5、画面と互換のビットマップ、ウィンドウ) か。
fn has_top(api: &'static str, pixels: &Pixels) -> Result<bool, End> {
    if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(api, Gdi32Case::BlendSurface));
    }
    match pixels.layout().depth() {
        Depth::Rgb32 => Ok(true),
        Depth::Rgb24 | Depth::Rgb555 => Ok(false),
        Depth::Rgb565 | Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => Err(unsupported(api, Gdi32Case::BlendSurface)),
    }
}

/// 転送先の DC `dc` と転送元の DC `source_dc` の、測った形式の面。
fn surfaces(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, source_dc: u32) -> Result<(Target, Target, bool), End> {
    let target = draw_target(ctx, api, dc)?;
    let source = source_target(ctx, api, source_dc)?;
    has_top(api, &target.pixels)?;
    let has_alpha = has_top(api, &source.pixels)?;
    Ok((target, source, has_alpha))
}

/// 転送の注文: 描く先と、装置の座標の矩形と、転送元の矩形の画素。
struct Job {
    target: Target,
    /// 転送先の矩形。
    area: Area,
    /// 転送元の矩形の、行の順の画素。
    pixels: Vec<[u8; 4]>,
    /// 転送元の矩形の幅と高さ。
    size: [u32; 2],
}

/// 転送元の矩形を全て読んで、注文を作る。
///
/// # 契約
/// - 前: 大きさは全て正。`args` は [x, y, 幅, 高さ, 転送元の x, y, 幅, 高さ]
/// - 拒む: 帯を読めなければ `End`
/// - 後: 転送元の矩形 (転送元の DC の原点に従う) がビットマップからはみ出れば `None` @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送元を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Target, &Target), [u32; 8]) -> Result<Option<Job>, End>)]
fn job(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (target, source): (Target, &Target), [x, y, width, height, sx, sy, swidth, sheight]: [u32; 8]) -> Result<Option<Job>, End> {
    let area = area(api, &target.dc, x, y, width, height)?;
    let Point { x: left, y: top } = source.dc.shift(api)?.point(sx.cast_signed(), sy.cast_signed());
    let from = Area::at(Point { x: left, y: top }, Size { width: i64::from(swidth), height: i64::from(sheight) });
    if from.intersect(source.pixels.layout().bounds()) != from {
        return Ok(None);
    }
    let depth = source.pixels.layout().depth();
    let raws = source_pixels(ctx, api, &source.pixels, from, (&source.pixels, Mix::Same, Placing::Copied))?;
    let mut pixels = Vec::with_capacity(raws.len());
    for raw in raws {
        pixels.push(channels(raw, depth).ok_or(state("直接の色の画素"))?);
    }
    Ok(Some(Job { target, area, pixels, size: [swidth, sheight] }))
}

/// 注文の転送先の clip の中の画素ごとに、転送元と転送先の画素を `formula` で合わせて書く。
///
/// # 契約
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 転送先の画素 (青・緑・赤・上の 8 ビット) を [`Formula::mixed`] の値にする。`None` なら元の値のまま @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Job, Formula) -> Result<(), End>)]
fn combine(ctx: &mut Ctx<'_, '_, Gdi>, job: &Job, formula: Formula) -> Result<(), End> {
    let depth = job.target.pixels.layout().depth();
    let [width, height] = job.size;
    let sample = Sample { area: job.area, source: sake_geom::Size { width, height } };
    let clipped = job.target.clip.intersect(job.area);
    for part in clipped.areas() {
        paint(ctx, &job.target.pixels, *part, |px, py, old| {
            let index = sample.index(sake_geom::Point { x: i64::from(px), y: i64::from(py) }).ok_or(state("転送元の画素の位置"))?;
            let source = *job.pixels.get(index).ok_or(state("転送元の画素の位置"))?;
            let target = channels(old, depth).ok_or(state("直接の色の画素"))?;
            match formula.mixed(Cells { source, target }) {
                Some(mixed) => Ok(packed(Bgra(mixed), depth).ok_or(state("直接の色の画素"))?),
                None => Ok(old),
            }
        })?;
    }
    Ok(())
}

/// 転送元の矩形を読み、[`combine`] で転送先へ書く。
///
/// # 契約
/// - 拒む: [`job`] と [`combine`] の拒むもの
/// - 後: 転送元の矩形が面をはみ出れば何も描かずに ERROR_INVALID_PARAMETER で FALSE。他は `formula` の値を書いて TRUE @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Target, &Target), [u32; 8], Formula) -> Result<Reply, End>)]
fn transfer(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, surfaces: (Target, &Target), place: [u32; 8], formula: Formula) -> Result<Reply, End> {
    let Some(job) = job(ctx, api, surfaces, place)? else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    combine(ctx, &job, formula)?;
    Ok(Reply::Return(TRUE))
}

/// AlphaBlend と GdiAlphaBlend: 転送元の画素をアルファで転送先に混ぜる。`blend` は BLENDFUNCTION の 4 バイト。
///
/// # 契約
/// - 拒む: NULL でない DC でないハンドル、[`has_top`] の拒む面、ウィンドウの画素ごとのアルファ (Windows で測っていない)、帯を読み書きできなければ `End`
/// - 後: NULL の転送先は ERROR_INVALID_HANDLE、NULL の転送元は最後のエラーを変えずに FALSE。AC_SRC_OVER でない演算、AC_SRC_ALPHA と 0 でない形式、負の大きさ、はみ出た転送元の矩形、32 ビットでない転送元の画素ごとのアルファは、何も描かずに ERROR_INVALID_PARAMETER で FALSE。0 の大きさは何も描かずに TRUE。他は混ぜて TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gdiblend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の矩形を全て読んでから転送先を書く
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End>)]
pub fn alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if source_dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [operation, _, constant, format] = blend.0.to_le_bytes();
    let sizes = Extents { target: sake_geom::Size { width: width.0, height: height.0 }, source: sake_geom::Size { width: swidth.0, height: sheight.0 } }.sizes();
    if operation != 0 || format > 1 || sizes == Sizes::Negative {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if sizes == Sizes::Empty {
        return Ok(Reply::Return(TRUE));
    }
    let (target, source, has_alpha) = surfaces(ctx, api, dc.0, source_dc.0)?;
    let per_pixel = format == 1;
    if per_pixel && !has_alpha {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if per_pixel && matches!(source.pixels, Pixels::Window { .. }) {
        return Err(unsupported(api, Gdi32Case::WindowAlpha));
    }
    let place = [x.0, y.0, width.0, height.0, sx.0, sy.0, swidth.0, sheight.0];
    let formula = if per_pixel { Formula::Covered(constant) } else { Formula::Faded(constant) };
    transfer(ctx, api, (target, &source), place.map(i32::cast_unsigned), formula)
}

/// TransparentBlt と GdiTransparentBlt: キーの色 `key` でない画素だけを写す。
///
/// # 契約
/// - 拒む: NULL でない DC でないハンドル、[`has_top`] の拒む面、帯を読み書きできなければ `End`
/// - 後: NULL の転送先は ERROR_INVALID_HANDLE。NULL の転送元と、0 か負の大きさは最後のエラーを変えずに FALSE。はみ出た転送元の矩形は ERROR_INVALID_PARAMETER で FALSE。他は、赤・緑・青が、キーを転送元の DC のパレットの [`colorref::drawn`] で読んだ色と違う画素だけを、上の 8 ビットを 0 にして写して TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gditrans::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の矩形を全て読んでから転送先を書く
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End>)]
pub fn transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, key): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if source_dc.0 == 0 || (Extents { target: sake_geom::Size { width: width.0, height: height.0 }, source: sake_geom::Size { width: swidth.0, height: sheight.0 } }).sizes() != Sizes::Full {
        return Ok(Reply::Return(FALSE));
    }
    let (target, source, _) = surfaces(ctx, api, dc.0, source_dc.0)?;
    let entries = ctx.dll().selected_palette(source.dc.palette)?;
    let Rgb { red, green, blue } = ColorRef::new(key.0).color(entries, &[]).map_err(|outside| unsupported(api, Gdi32Case::from(outside)))?;
    transfer(ctx, api, (target, &source), [x.0, y.0, width.0, height.0, sx.0, sy.0, swidth.0, sheight.0].map(i32::cast_unsigned), Formula::Except([blue, green, red]))
}

/// # 契約
/// - 拒む: [`alpha_blend`] の拒むもの
/// - 後: [`alpha_blend`] の答え @test(sake::guests gdiblend::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `alpha_blend` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End>)]
pub(crate) fn gdi_alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End> {
    alpha_blend(ctx, "GdiAlphaBlend", args)
}

/// # 契約
/// - 拒む: [`transparent_blt`] の拒むもの
/// - 後: [`transparent_blt`] の答え @test(sake::guests gditrans::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `transparent_blt` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End>)]
pub(crate) fn gdi_transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End> {
    transparent_blt(ctx, "GdiTransparentBlt", args)
}
