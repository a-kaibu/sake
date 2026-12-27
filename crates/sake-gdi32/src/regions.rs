//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域の持ち方と演算は [`sake_raster::gdi`] にある。GetRegionData の並びがその正規の形。

use sake_num::{Absent, OrAbsent};
use sake_raster::geom::{Point, Size};
use sake_num::Clamped;
use sake::win::args::{Coord, DataLength, Extent, Hrgn, Number};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::end::End;
use sake::win::api::{Api, api, read_rect_16, unsupported};
use crate::surface::{Area, Held, Region};
use crate::{Hgdi, Object};
use sake::win::Reply;
use sake::win::error::WinError;
use sake::win::ctx::Ctx;
use crate::Gdi;

pub use sake_raster::gdi::region::{Mode, combine_scanline};
use sake_raster::gdi::{polygon, round};

/// 領域の関数。
pub static APIS: [Api; 16] = [
    api!(Gdi32, "CreateEllipticRgn", create_elliptic_rgn),
    api!(Gdi32, "CreateEllipticRgnIndirect", create_elliptic_rgn_indirect),
    api!(Gdi32, "CreateRectRgn", portable create_rect_rgn),
    api!(Gdi32, "CreateRoundRectRgn", create_round_rect_rgn),
    api!(Gdi32, "SetRectRgn", set_rect_rgn),
    api!(Gdi32, "CreateRectRgnIndirect", portable create_rect_rgn_indirect),
    api!(Gdi32, "CombineRgn", portable combine_rgn),
    api!(Gdi32, "PtInRegion", pt_in_region),
    api!(Gdi32, "RectInRegion", rect_in_region),
    api!(Gdi32, "OffsetRgn", offset_rgn),
    api!(Gdi32, "EqualRgn", equal_rgn),
    api!(Gdi32, "GetRegionData", get_region_data),
    api!(Gdi32, "GetRgnBox", get_rgn_box),
    api!(Gdi32, "CreatePolygonRgn", create_polygon_rgn),
    api!(Gdi32, "CreatePolyPolygonRgn", create_poly_polygon_rgn),
    api!(Gdi32, "ExtCreateRegion", ext_create_region),
];

/// 領域の複雑さ: 空なら 1、1 つの矩形なら 2、他は 3。
pub(crate) const NULLREGION: u32 = 1;
pub(crate) const SIMPLEREGION: u32 = 2;
pub(crate) const COMPLEXREGION: u32 = 3;

/// 領域の複雑さ。
#[must_use]
pub fn complexity(region: &Region) -> u32 {
    match region.areas().len() {
        0 => NULLREGION,
        1 => SIMPLEREGION,
        _ => COMPLEXREGION,
    }
}

/// i64 を i32 に潰す (領域の座標は i32 から来るが、ずらしで溢れうるので両端に潰す)。
fn clamp32(v: i64) -> i32 {
    i32::clamped(v)
}

/// 領域のオブジェクトを登録する。
pub(super) fn insert_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, region: impl Into<Held>) -> Result<u32, End> {
    Ok(ctx.dll_mut().insert(Object::Region(region.into())).ok_or(unsupported(api, Gdi32Case::HandlesExhausted))?.0)
}

/// 楕円の領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `End`
/// - 後: 楕円の領域 ([`round::elliptic`]) を作ってハンドルを返す @test(sake::guests gdiellrgn::the_default_host_matches_windows) @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn create_elliptic_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "CreateEllipticRgn";
    let handle = insert_region(ctx, API, round::elliptic(ordered_box([l.0, t.0, r.0, b.0])))?;
    Ok(Reply::Return(handle))
}

/// 矩形の番地で渡す楕円の領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `End`
/// - 後: 矩形を [`read_rect_bottom_first`](super::draw::read_rect_bottom_first) の順で読み (読めなければ access violation)、[`create_elliptic_rgn`] と同じ領域を作ってハンドルを返す @test(sake::guests rgnpoly::the_default_host_matches_windows) @test(sake::guests gdibadptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 例外を起こす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_elliptic_rgn_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (rect,): (Va,)) -> Result<Reply, End> {
    let corners = match super::draw::read_rect_bottom_first(ctx, rect)? {
        Ok(corners) => corners,
        Err(reply) => return Ok(reply),
    };
    let handle = insert_region(ctx, "CreateEllipticRgnIndirect", round::elliptic(ordered_box(corners)))?;
    Ok(Reply::Return(handle))
}

/// 丸い角の矩形の領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `End`
/// - 後: 角の楕円の幅が `width`、高さが `height` の丸い角の矩形の領域 ([`round::round_rect`]) を作ってハンドルを返す。矩形の対角と直径の符号はどちらでもよい。最後のエラーは変えない @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn create_round_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b, width, height): (Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    const API: &str = "CreateRoundRectRgn";
    let handle = insert_region(ctx, API, round::round_rect(ordered_box([l.0, t.0, r.0, b.0]), Size { width: width.0, height: height.0 }))?;
    Ok(Reply::Return(handle))
}

/// 領域の対角の二点はどの順でもよい (kikizake region の combine 系列)。
pub(super) fn ordered_box(points: [i32; 4]) -> Area {
    let [x, y, u, v] = points.map(i64::from);
    Area { left: x.min(u), top: y.min(v), right: x.max(u), bottom: y.max(v) }
}

/// 矩形の領域を作ってハンドルを返す。対角の二点の順は任意。幅か高さが 0 なら空の領域 (ハンドルはできる)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn create_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    let area = ordered_box([l.0, t.0, r.0, b.0]);
    let handle = insert_region(ctx, "CreateRectRgn", Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// 矩形の領域を作ってハンドルを返す。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_rect_rgn_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (rect,): (Va,)) -> Result<Reply, End> {
    const API: &str = "CreateRectRgnIndirect";
    let [l, t, r, b] = match super::draw::read_rect_bottom_first(ctx, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let area = ordered_box([l, t, r, b]);
    let handle = insert_region(ctx, API, Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// 領域の中身を矩形に替えて 1 を返す。対角の二点の順は任意で、幅か高さが 0 なら空の領域。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
fn set_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, l, t, r, b): (Hrgn, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    if rgn.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(Object::Region(region)) = ctx.dll_mut().get_mut(Hgdi(rgn.0)) else { return Err(unsupported("SetRectRgn", Gdi32Case::NotRegion)) };
    *region = Region::rect(ordered_box([l.0, t.0, r.0, b.0])).into();
    Ok(Reply::Return(1))
}

/// 2 つの領域をモードで組み合わせて dst に入れ、結果の複雑さを返す。COPY は第二の入力を見ない。必要なハンドルが NULL か知らないモードなら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Hrgn, Hrgn, Number)) -> Result<Reply, End>)]
fn combine_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dst, a, b, mode): (Hrgn, Hrgn, Hrgn, Number)) -> Result<Reply, End> {
    const API: &str = "CombineRgn";
    let Some(mode) = Mode::of(mode.0) else { return Ok(Reply::Return(0)) };
    if dst.0 == 0 || a.0 == 0 || (mode != Mode::Copy && b.0 == 0) {
        return Ok(Reply::Return(0));
    }
    let ra = ctx.dll().region(Hgdi(a.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let combined = if mode == Mode::Copy {
        ra.clone()
    } else {
        let rb = ctx.dll().region(Hgdi(b.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
        combine_scanline(ra.points().areas(), rb.points().areas(), mode).into()
    };
    let complexity = complexity(combined.points());
    match ctx.dll_mut().get_mut(Hgdi(dst.0)) {
        Some(Object::Region(region)) => *region = combined,
        _ => return Err(unsupported(API, Gdi32Case::NotRegion)),
    }
    Ok(Reply::Return(complexity))
}

/// 点が領域に入るか (左と上は含み右と下は含まない)。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Coord, Coord)) -> Result<Reply, End>)]
fn pt_in_region(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, x, y): (Hrgn, Coord, Coord)) -> Result<Reply, End> {
    if rgn.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn.0)).ok_or(unsupported("PtInRegion", Gdi32Case::NotRegion))?;
    let inside = region.points().contains(Point { x: i64::from(x.0), y: i64::from(y.0) });
    Ok(Reply::Return(u32::from(inside)))
}

/// 矩形が領域と少しでも重なれば 1。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Va)) -> Result<Reply, End>)]
fn rect_in_region(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, rect): (Hrgn, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "RectInRegion";
    if rgn.0 == 0 || rect.get() == 0 {
        return Ok(Reply::Return(0));
    }
    let (gdi, core, env) = ctx.parts();
    let region = gdi.region(Hgdi(rgn.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let area = match read_rect_16(core.process, env, at, rect.get())? {
        Ok(words) => ordered_box(words),
        Err(_) => return Err(unsupported(API, Gdi32Case::UnreadableRect)),
    };
    Ok(Reply::Return(u32::from(region.points().overlaps_rect(area))))
}

/// 領域をずらして複雑さを返す。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Coord, Coord)) -> Result<Reply, End>)]
fn offset_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, dx, dy): (Hrgn, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "OffsetRgn";
    if rgn.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let (dx, dy) = (i64::from(dx.0), i64::from(dy.0));
    match ctx.dll_mut().get_mut(Hgdi(rgn.0)) {
        Some(Object::Region(region)) => {
            *region = region.offset(Point { x: dx, y: dy });
            Ok(Reply::Return(complexity(region.points())))
        }
        _ => Err(unsupported(API, Gdi32Case::NotRegion)),
    }
}

/// 2 つの領域が同じ点を持てば 1。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Hrgn)) -> Result<Reply, End>)]
fn equal_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (a, b): (Hrgn, Hrgn)) -> Result<Reply, End> {
    const API: &str = "EqualRgn";
    if a.0 == 0 || b.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let ra = ctx.dll().region(Hgdi(a.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let rb = ctx.dll().region(Hgdi(b.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    // 領域は常に正規の形で持つので、並びの比較で点の一致になる。囲む矩形の下端は比べない。
    Ok(Reply::Return(u32::from(ra.points() == rb.points())))
}

/// RGNDATAHEADER の大きさ。
const RGNDATA_HEADER: u32 = 32;

/// 0 か NULL なら必要な大きさ。他は RGNDATAHEADER と矩形の並びを書いて書いた大きさ。NULL の領域なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, DataLength, Va)) -> Result<Reply, End>)]
fn get_region_data(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, count, data): (Hrgn, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetRegionData";
    if rgn.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?.clone();
    let rects = u32::clamped(region.points().areas().len());
    let size = RGNDATA_HEADER.saturating_add(rects.saturating_mul(16));
    if count.0 == 0 || data.get() == 0 {
        return Ok(Reply::Return(size));
    }
    if count.0 < size {
        return Err(unsupported(API, Gdi32Case::SizeTooSmall));
    }
    let mut bytes = Vec::with_capacity(sake::guest::host_len(size));
    let bound = region.bounds().absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 });
    // nRgnSize は矩形の並びだけの大きさ (見出しを入れない — guest/gdirgn.golden の hdr)。
    for word in [RGNDATA_HEADER, 1, rects, rects.saturating_mul(16)] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    for area in region.points().areas() {
        for word in [area.left, area.top, area.right, area.bottom] {
            bytes.extend_from_slice(&clamp32(word).to_le_bytes());
        }
    }
    if ctx.write_or_raise(data, &bytes)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(size))
}

/// 囲む矩形を書いて複雑さを返す。空なら 0 を書いて NULLREGION。NULL なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hrgn, Va)) -> Result<Reply, End>)]
fn get_rgn_box(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, rect): (Hrgn, Va)) -> Result<Reply, End> {
    const API: &str = "GetRgnBox";
    if rgn.0 == 0 || rect.get() == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn.0)).ok_or(unsupported(API, Gdi32Case::NotRegion))?.clone();
    let bound = region.bounds().absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 });
    let mut bytes = Vec::with_capacity(16);
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    if ctx.write_or_raise(rect, &bytes)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableRect));
    }
    Ok(Reply::Return(complexity(region.points())))
}

/// 多角形の領域を作ってハンドルを返す。NULL や頂数が 2 より小さいか知らない形なら 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, DataLength, Number)) -> Result<Reply, End>)]
fn create_polygon_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (points, count, mode): (Va, DataLength, Number)) -> Result<Reply, End> {
    const API: &str = "CreatePolygonRgn";
    if points.get() == 0 || count.0 < 2 {
        return Ok(Reply::Return(0));
    }
    let Some(winding) = is_winding(mode.0) else { return Ok(Reply::Return(0)) };
    // 読めない点はエラーを変えずに 0 (guest/gdibadptr.golden の cprgn)。
    let Some(verts) = corners(ctx, points, count.0)? else { return Ok(Reply::Return(0)) };
    let handle = insert_region(ctx, API, polygon::region(&verts, winding))?;
    Ok(Reply::Return(handle))
}

/// 多角形ごとの点の数の並びを読む。負の数は 2 より小さい数。
///
/// # 契約
/// - 拒む: 読めない数があれば `None`
/// - 後: 並びの順の数 @test(sake::guests gdibadptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: 番地と数はどの値でも (読めなければ断る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Va, i32) -> Result<Option<Vec<i32>>, End>)]
fn polygon_lengths(ctx: &mut Ctx<'_, '_, Gdi>, counts: Va, polygons: i32) -> Result<Option<Vec<i32>>, End> {
    let mut lengths = Vec::new();
    for i in 0..polygons.cast_unsigned() {
        let Ok(bytes) = ctx.read_or_raise::<[u8; 4]>(counts.wrapping_add(i.wrapping_mul(4)))? else { return Ok(None) };
        lengths.push(i32::from_le_bytes(bytes));
    }
    Ok(Some(lengths))
}

/// 複数の多角形を合わせた領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きれば `End`
/// - 後: 負の数の多角形は ERROR_INVALID_PARAMETER で NULL。多角形が無いか、知らない塗り方か、読めない点か数があれば、最後のエラーを変えずに NULL。2 より少ない点の多角形があれば ERROR_INVALID_PARAMETER で NULL。他は、全ての多角形を一つの図形として塗る領域 @test(sake::guests rgnpoly::the_default_host_matches_windows) @test(sake::guests gdibadptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
/// - 順序: 多角形の数の符号、塗り方、点の数と点が読めるか、点の数の小ささの順に確かめる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Va, Number, Number)) -> Result<Reply, End>)]
fn create_poly_polygon_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (points, counts, polygons, mode): (Va, Va, Number, Number)) -> Result<Reply, End> {
    let polygons = polygons.0.cast_signed();
    if polygons < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let Some(winding) = is_winding(mode.0) else { return Ok(Reply::Return(0)) };
    if polygons == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(lengths) = polygon_lengths(ctx, counts, polygons)? else { return Ok(Reply::Return(0)) };
    let mut loops = Vec::new();
    let mut from = points;
    for &length in &lengths {
        let count = length.max(0).cast_unsigned();
        let Some(corners) = corners(ctx, from, count)? else { return Ok(Reply::Return(0)) };
        from = from.wrapping_add(count.wrapping_mul(8));
        loops.push(corners);
    }
    if lengths.iter().any(|&length| length < 2) {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let handle = insert_region(ctx, "CreatePolyPolygonRgn", polygon::regions(&loops, winding))?;
    Ok(Reply::Return(handle))
}

/// 多角形の頂点を読む。
///
/// # 契約
/// - 拒む: 読めない点があれば `None`
/// - 後: 並びの順の頂点 @test(sake::guests gdibadptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: 番地と数はどの値でも (読めなければ断る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Va, u32) -> Result<Option<Vec<(i32, i32)>>, End>)]
fn corners(ctx: &mut Ctx<'_, '_, Gdi>, points: Va, count: u32) -> Result<Option<Vec<(i32, i32)>>, End> {
    let mut found = Vec::new();
    for i in 0..count {
        let Ok(bytes) = ctx.read_or_raise::<[u8; 8]>(points.wrapping_add(i.wrapping_mul(8)))? else { return Ok(None) };
        found.push((sake::win::api::le_i32_at(&bytes, 0), sake::win::api::le_i32_at(&bytes, 1)));
    }
    Ok(Some(found))
}

/// 塗り方の番号を、向きの和 (WINDING) か偶奇 (ALTERNATE) に読む。
///
/// # 契約
/// - 拒む: 知らない番号なら `None` @kani(gdi_polygon_fill_modes)
/// - 後: WINDING なら真 @kani(gdi_polygon_fill_modes)
///
/// 篩型で絞らない: 番号はどの値でも (知らないものは断る)
pub(super) const fn is_winding(mode: u32) -> Option<bool> {
    match mode {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りないか NULL なら、
/// ERROR_INVALID_PARAMETER で 0。xform は単位行列なら通る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, DataLength, Va)) -> Result<Reply, End>)]
fn ext_create_region(ctx: &mut Ctx<'_, '_, Gdi>, (xform, count, data): (Va, DataLength, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ExtCreateRegion";
    if data.get() == 0 || count.0 < 32 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if xform.get() != 0 {
        // 単位行列 (eM11=eM22=1.0f、他は 0) だけ通す。
        
        let Ok(bytes) = ctx.read_or_raise::<[u8; 24]>(xform)? else { return Err(unsupported(API, Gdi32Case::UnreadableXform)) };
        let f32at = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(f32::from_le_bytes);
        let identity = f32at(0) == Some(1.0) && f32at(3) == Some(1.0) && f32at(1) == Some(0.0) && f32at(2) == Some(0.0) && f32at(4) == Some(0.0) && f32at(5) == Some(0.0);
        if !identity {
            return Err(unsupported(API, Gdi32Case::NonIdentityXform));
        }
    }
    
    // 読めないデータは access violation で、ヘッダは +8 の語から読む (guest/gdibadptr.golden の extrgn)。
    if let Err(reply) = ctx.read_or_raise::<[u8; 4]>(data.wrapping_add(8))? {
        return Ok(reply);
    }
    let header = match ctx.read_or_raise::<[u8; 32]>(data)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let dword = |bytes: &[u8], i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(u32::from_le_bytes).absent(Absent::PastEnd, 0);
    let nrects = dword(&header, 2);
    let need = 32u32.saturating_add(nrects.saturating_mul(16));
    if count.0 < need {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let mut rows = Vec::new();
    let mut i = 0u32;
    while i < nrects {
        let addr = data.wrapping_add(32).wrapping_add(i.wrapping_mul(16));
        let Ok([left, top, right, bottom]) = read_rect_16(ctx.core().process, ctx.env(), at, addr.get())? else { return Err(unsupported(API, Gdi32Case::UnreadableRectangle)) };
        if right > left && bottom > top {
            rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(ctx, API, region)?;
    Ok(Reply::Return(handle))
}
