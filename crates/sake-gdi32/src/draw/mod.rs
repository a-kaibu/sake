//! 描画の関数: PatBlt・BitBlt・SetPixel・GetPixel・FillRect、原点、clip、GdiFlush。
//!
//! 描く範囲は装置の座標で、面の全体と clip の矩形の重なりへ切る。画素は DIB のメモリの行の帯を
//! 読み、書き換えて書き戻す (ゲストが直に書いた内容も、そのまま次の描画が見る)。ウィンドウの DC の
//! 画素は、ウィンドウのクライアントの面 (32 ビット、上から下への行) にある。

mod blend;
mod blit;
mod clip;
mod curve;
mod dib_blit;
mod filled;
mod line;
mod pixel;
mod polygon;
mod raw;
mod rect;
mod region;
mod rows;
mod boxes;
mod shape;
mod sink;
mod strip;
pub(crate) mod texts;
mod trace;
#[cfg(kani)]
mod proofs;

pub(super) use self::region::{fill_rgn, frame_rgn, invert_rgn, paint_rgn};
pub(super) use self::blend::{gdi_alpha_blend, gdi_transparent_blt};
pub use self::blend::{alpha_blend, over, transparent_blt};
pub(super) use self::blit::*;
pub use self::blit::fill_gradient;
pub use self::dib_blit::stretch_di_bits;
pub(super) use self::clip::*;
pub(super) use self::curve::*;
pub(super) use self::dib_blit::*;
pub(super) use self::filled::*;
pub(super) use self::line::*;
pub(super) use self::pixel::*;
pub(super) use self::polygon::*;
pub use self::raw::{Lent, Sheet, client_extent, lend, lend_unclipped, program_clip, put_raw_rows, raw_rows};
pub use self::clip::{ClassBrush, erase_background};
use sake_raster::geom::{Point, Size};
use crate::windowed::Pane;
use crate::mapping::{Lay, Mapped as _};
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::figure::Spot;
use sake_raster::gdi::plane::{Patch, Plane};
pub use self::pixel::draw_bitmap;
pub use self::strip::{Copied, Grain, Place, Share, Side, Stamp, copied_bitmap, edit_strip, holds_color, make_strip, mix_strip, stamp_strip, strip_depth, strip_pixels, strip_size, tint_strip};
pub use self::rect::{draw_focus_rect, fill_rect, frame_rect, invert_rect};
pub(super) use self::{boxes::rectangle, shape::*};
use self::trace::*;

use crate::colorref::ColorRef;
use sake_gdi32_core::canvas;
pub(super) use sake_gdi32_core::canvas::{Pixels, Target};
use sake::win::step::Halt;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake::win::abi::{self, Guest};
use super::api::dc_ref_of;
use sake_gdi32_core::paint::{Points, pixel_index, signed_area};
use sake_raster::gdi::{Rows, round, scan};
use super::dcattr::undrawable;
use super::regions::{COMPLEXREGION, Mode, NULLREGION, SIMPLEREGION, combine_scanline, complexity};
use super::surface::{Area, Band, Depth, Held, Layout, Quad, Region, Rgb, SRCCOPY, from_raw, rop3, to_raw, uses_pattern, uses_source};
use super::tile::{self, Reading};
use sake_gdi32_core::brushing::{self, pattern};
pub(super) use sake_gdi32_core::brushing::Pattern;
use self::sink::{Canvas, Sink, sink};
use self::pixel::Mix;
use super::{Bitmap, Brush, DcState, Format, Hgdi, Surface, device};
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::{Reply, state};

/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// PATCOPY の番号。
pub(super) const PATCOPY: u8 = 0xF0;
/// FillRect のブラシのうち、システムの色の番号 (COLOR_* + 1) として扱われる値の上限。
const SYSTEM_COLORS: u32 = 0x1F;

/// DC と、その DC が描く画素。
pub(super) fn draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    target_of(ctx, api, dc_ref_of(ctx.dll(), api, handle)?)
}

/// 状態 `current` の DC と、その DC が描く画素。
///
/// # 契約
/// - 拒む: [`undrawable`] の設定の DC、画面の DC なら `End`
/// - 後: [`canvas::target`] の答え @test(the_gdi_scenario_matches_windows) @test(sake::guests defdraw::the_default_host_matches_windows)
fn target_of(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Target, End> {
    if let Some(case) = undrawable(current) {
        return Err(unsupported(api, case));
    }
    canvas::target(ctx.dll(), current).map_err(|halt| stopped(api, halt))
}

/// 描画の core が止まった訳の終わり方。
pub(crate) fn stopped(api: &'static str, halt: Halt) -> End {
    match halt {
        Halt::Refused(case) => unsupported(api, case),
        Halt::Broken(broken) => End::Broken(broken),
        Halt::Exhausted(resource) => End::Limit(resource),
        Halt::Fault(_) => state("描画のメモリの障害"),
    }
}

/// [`draw_target`] の、親の面を借りる子の DC も自分のクライアントの面を貸すもの ([`canvas::own_target`])。装置の座標をそのまま画素の
/// 座標にする、他の DLL へ面を貸すときのためのもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC なら `End`
/// - 後: [`canvas::own_target`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
pub(super) fn own_draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Target, End> {
    if let Some(case) = undrawable(current) {
        return Err(unsupported(api, case));
    }
    canvas::own_target(ctx.dll(), current).map_err(|halt| stopped(api, halt))
}

/// [`draw_target`] の、DC にプログラムが選んでいる切り抜きでは切らないもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC なら `End`
/// - 後: DC の切り抜きを外した [`draw_target`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
pub(super) fn unclipped_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let mut current = dc_ref_of(ctx.dll(), api, handle)?.clone();
    current.clip = None;
    target_of(ctx, api, &current)
}

/// 転送元の DC と、その DC から読む画素。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、既定の 1x1 のビットマップを選んだ DC、ウィンドウの全体の DC なら `End`
/// - 後: [`draw_target`] の答え
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn source_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let source = draw_target(ctx, api, handle)?;
    match source.pixels {
        Pixels::Nowhere { .. } => Err(unsupported(api, Gdi32Case::DefaultMonoBitmapSource)),
        Pixels::Window { pane: Pane::Whole(_), .. } => Err(unsupported(api, Gdi32Case::WholeWindowRead)),
        Pixels::Guest(_) | Pixels::Window { .. } | Pixels::Device { .. } => Ok(source),
    }
}

/// DC が、作ったばかりの DC の既定の 1x1 のビットマップを選んでいるか。
///
/// 0 の幅か高さで作るビットマップもこの標準のビットマップになる。
///
/// # 契約
/// - 後: メモリ DC で、選んでいるビットマップが装置のビットマップでも DIB セクションでもなければ `true`。DC でなければ `false` @test(sake::guests bmpmake::the_default_host_matches_windows)
pub(super) fn selects_default_bitmap(gdi: &Gdi, handle: u32) -> bool {
    let Some(dc) = gdi.dc_ref(Hgdi(handle)) else { return false };
    let Surface::Bitmap(bitmap) = dc.surface() else { return false };
    !matches!(gdi.bitmap(bitmap), Some(Bitmap::Device(_))) && gdi.dib_of(dc).is_none()
}

/// クリップを保存・照会するときは、切った後でつながる帯を一つにする。
/// 描画だけなら帯をつなぎ直す必要はない。
fn clip_to_rect(region: &Region, rect: Area) -> Region {
    if region.areas().len() <= 1 {
        region.intersect(rect)
    } else {
        combine_scanline(region.areas(), &[rect], Mode::And)
    }
}

/// 面の大きさ。描画はできなくても読める (既定の 1x1 のビットマップでも)。
fn surface_bounds(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Area, End> {
    canvas::surface_bounds(ctx.dll(), current).map_err(|halt| stopped(api, halt))
}

/// DC が選んでいる装置のビットマップの、論理の点の画素の位置 (上の行からの番号)。
///
/// # 契約
/// - 拒む: DC が装置のビットマップを選んでいないか、[`undrawable`] の設定なら `None`
/// - 後: ビットマップのハンドルと、点が面と clip の中ならその画素の番号 @test(sake::guests devbitmap::the_default_host_matches_windows)
fn device_point(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32, x: u32, y: u32) -> Result<Option<(Hgdi, Option<usize>)>, End> {
    let Some(dc) = ctx.dll().dc_ref(Hgdi(handle)).filter(|dc| undrawable(dc).is_none()) else { return Ok(None) };
    let Some(bitmap) = dc.bitmap() else { return Ok(None) };
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return Ok(None) };
    let bounds = Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(device.width), height: i64::from(device.height) });
    let Point { x: left, y: top } = dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    if !canvas::clipped(&ctx.dll().windows, dc, bounds).contains(Point { x: left, y: top }) {
        return Ok(Some((bitmap, None)));
    }
    Ok(Some((bitmap, pixel_index(Point { x: left, y: top }, device.width))))
}

/// ROP の値の三項の番号。
const fn rop_code(rop: u32) -> u8 {
    let [_, _, code, _] = rop.to_le_bytes();
    code
}

/// 論理の点と大きさの装置の矩形 ([`signed_area`])。
fn area(api: &'static str, dc: &DcState, x: u32, y: u32, width: u32, height: u32) -> Result<Area, End> {
    let at = dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    Ok(signed_area(at, Size { width: width.cast_signed(), height: height.cast_signed() }))
}

/// 点を写すだけで写像の下でも描ける描画。
enum Drawn<'a> {
    /// LineTo の一本の線。
    Line(&'a PenDraw),
    /// Rectangle の枠と中。
    Frame(&'a PenDraw),
}

/// 描くものの点の写し方。
///
/// # 契約
/// - 拒む: 世界の変換が回転か傾けを持つ、線が世界の変換の下にある、伸縮のある写像の太いペンや x を 3/2 倍以上に伸ばす幅 1 の
///   ペンの線は `Unsupported`
/// - 後: 平行移動だけならそのずれ、他は点ごとの写像 @test(sake::guests mapdraw::the_default_host_matches_windows)
fn lay(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, drawn: Drawn<'_>) -> Result<Lay, End> {
    let map = target.dc.place().map();
    if map.shift().is_some() {
        return Ok(Lay::Shift(target.dc.shift(api)?));
    }
    let points = map.upright()
        && match drawn {
            Drawn::Line(pen) => !map.worldly() && pen.cosmetic() && !(pen.width == 1 && !pen.null() && map.stretches_across()),
            Drawn::Frame(pen) => pen.cosmetic(),
        };
    if !points {
        return Err(unsupported(api, Gdi32Case::MappedDrawing));
    }
    let mut settled = *map;
    settled.settle();
    Ok(Lay::Mapped(settled, super::mapping::bits(ctx)))
}

/// PatBlt が塗る画素のうち、`target` の clip に入るもの ([`Patch`])。
fn patch(target: &Target, bits: Bits, at: Point<i32>, size: Size<i32>) -> Region {
    match Patch::of(target.dc.place().map(), bits, at, size) {
        Patch::Upright(area) => target.clip.intersect(area),
        Patch::Slanted(corners) => target.clip.intersect_region(&Region::of_rows(&scan::polygon_rows(&[corners], false, 0..i64::from(target.pixels.layout().height())))),
    }
}

/// 矩形 `area` (面の中) を含む行の帯。
fn band_of(pixels: &Pixels, area: Area) -> Result<Band, End> {
    canvas::band_of(pixels, area).map_err(|halt| stopped("GDI の描画", halt))
}

/// 帯を読む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band) -> Result<Vec<u8>, End>)]
fn read_target_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band) -> Result<Vec<u8>, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    canvas::read(gdi, &mut sake::win::step::Guest::new(env, process), pixels, band).map_err(|halt| stopped("GDI の描画", halt))
}

/// 帯を書き戻す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band, &[u8]) -> Result<(), End>)]
fn write_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band, bytes: &[u8]) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    canvas::write(gdi, &mut sake::win::step::Guest::new(env, process), pixels, band, bytes).map_err(|halt| stopped("GDI の描画", halt))
}

/// 転送元を使わない ROP で、論理の矩形を塗る。
///
/// # 契約
/// - 拒む: パターンを使う ROP で `pattern` が拒めば `End`。帯を読み書きできなければ `End`
/// - 後: clip と重なる部分が無いか、パターンを使う ROP で中空のブラシなら何もしない @test(sake::guests hollowfill::the_default_host_matches_windows)。あれば重なる矩形ごとに、各画素を ROP (パターン、転送元 0、転送先) の値にする
/// - 失敗: 変えうる ctx — 前の矩形を塗った後で止まる
/// - 順序: 重なる矩形を順に塗る
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Brush, u8) -> Result<(), End>)]
pub(super) fn fill(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush, code: u8) -> Result<(), End> {
    fill_region(ctx, api, target, &target.clip.intersect(area), brush, code)
}

/// clip の中の領域 `clipped` を、選んだブラシ `brush` と ROP の番号 `code` で塗る。
fn fill_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, clipped: &Region, brush: Brush, code: u8) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    brushing::fill(gdi, &mut sake::win::step::Guest::new(env, process), target, clipped, brush, code).map_err(|halt| stopped(api, halt))
}

/// 図形の中をブラシで塗る。
fn fill_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    brushing::fill_shape(gdi, &mut sake::win::step::Guest::new(env, process), target, area, brush).map_err(|halt| stopped(api, halt))
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
pub(super) fn paint<F: FnMut(u32, u32, u32) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, pixel: F) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    brushing::paint(gdi, &mut sake::win::step::Guest::new(env, process), pixels, area, pixel, |halt| stopped("GDI の描画", halt))
}

/// DC が選んでいるブラシ。
fn selected_brush(ctx: &Ctx<'_, '_, Gdi>, dc: &DcState) -> Result<Brush, End> {
    ctx.dll().brush_on(dc, dc.brush).ok_or(state("DC のブラシが無い"))
}

/// RECT を読んで 4 つの語にする。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(api, Gdi32Case::UnreadableRect)?;
    let mut words = [0; 4];
    for (slot, part) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = i32::from_le_bytes(*part);
    }
    Ok(words)
}

/// RECT を 4 語目 (+0xc) から読む。FrameRect・InvertRect・CreateRectRgnIndirect はこの順で読むので、読めない RECT は
/// +0xc の語が最初に届く不通の番地の access violation になる (guest/gdibadptr.golden の framer・invertr・crri)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出したスレッドの access violation の答え @test(sake::guests gdibadptr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Va) -> Result<Result<[i32; 4], Reply>, End>)]
pub(crate) fn read_rect_bottom_first(ctx: &mut Ctx<'_, '_, Gdi>, rect: Va) -> Result<Result<[i32; 4], Reply>, End> {
    let bottom = match ctx.read_or_raise::<[u8; 4]>(rect.wrapping_add(12))? {
        Ok(bytes) => i32::from_le_bytes(bytes),
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(ctx.read_or_raise::<[u8; 12]>(rect)?.map(|bytes| [0, 1, 2].map(|word| sake::win::api::le_i32_at(&bytes, word))).map(|[left, top, right]| [left, top, right, bottom]))
}

/// RECT を読んで左右・上下を正規化する。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect_normalized(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let [mut left, mut top, mut right, mut bottom] = read_rect(ctx, api, rect)?;
    if right < left {
        std::mem::swap(&mut left, &mut right);
    }
    if bottom < top {
        std::mem::swap(&mut top, &mut bottom);
    }
    Ok([left, top, right, bottom])
}

/// 点の列の `index` 番目を論理の座標のまま読む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<[i32; 2], End>)]
fn read_logical_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, points: u32, index: u32) -> Result<[i32; 2], End> {
    readable_point(ctx, points, index)?.ok_or(unsupported(api, Gdi32Case::UnreadablePoint))
}

/// 点の列の `index` 番目を論理の座標のまま読む。読めなければ `None`。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<Option<[i32; 2]>, End>)]
fn readable_point(ctx: &mut Ctx<'_, '_, Gdi>, points: u32, index: u32) -> Result<Option<[i32; 2]>, End> {
    let addr = Points(points).at(index).ok_or(state("点の場所"))?;
    let Ok(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 8) else { return Ok(None) };
    let xb: [u8; 4] = bytes.get(0..4).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    let yb: [u8; 4] = bytes.get(4..8).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    Ok(Some([i32::from_le_bytes(xb), i32::from_le_bytes(yb)]))
}

/// 点の列 (x・y の対が count 個) を読んで 28.4 の装置の座標にする。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Plane, u32, u32) -> Result<Vec<Spot>, End>)]
fn read_points(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, plane: &Plane, points: u32, count: u32) -> Result<Vec<Spot>, End> {
    read_readable_points(ctx, plane, points, count)?.ok_or(unsupported(api, Gdi32Case::UnreadablePoint))
}

/// [`read_points`] と同じく読む。読めない点があれば `None` (Polygon と PolylineTo はエラーを変えずに FALSE にする。
/// guest/gdibadptr.golden の poly・plto)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Plane, u32, u32) -> Result<Option<Vec<Spot>>, End>)]
fn read_readable_points(ctx: &mut Ctx<'_, '_, Gdi>, plane: &Plane, points: u32, count: u32) -> Result<Option<Vec<Spot>>, End> {
    let logical = logical_points(ctx, points, count)?;
    Ok(logical.map(|points| points.into_iter().map(|(x, y)| plane.spot(Point { x, y })).collect()))
}

/// 点の列を論理の座標のまま読む。読めない点があれば `None`。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<Option<Vec<(i32, i32)>>, End>)]
fn logical_points(ctx: &mut Ctx<'_, '_, Gdi>, points: u32, count: u32) -> Result<Option<Vec<(i32, i32)>>, End> {
    let mut found = Vec::new();
    for i in 0..count {
        let Some([x, y]) = readable_point(ctx, points, i)? else { return Ok(None) };
        found.push((x, y));
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests;
