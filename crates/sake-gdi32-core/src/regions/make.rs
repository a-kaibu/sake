//! 領域のオブジェクトを作る関数 (`CreateRectRgn` の類、guest/gdirgn.golden・guest/rgnpoly.golden・guest/x64rgn.golden)。
//!
//! 読めない番地の扱いは関数ごとに違う (guest/gdibadptr.golden)。

use kome::Resource;
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::region::{Area, Held, Mode, Region, combine_scanline};
use sake_raster::gdi::{polygon, round};
use sake_raster::geom::Size;
use sake_winapi::args::{Coord, DataLength, Extent, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Array, Regions, data_len, element, header_rects, is_identity, is_winding, ordered_box};
use crate::cases::Gdi32Case;

/// 領域の表とゲストのメモリ。
pub struct Shaping<'a> {
    /// 領域の表。
    pub regions: &'a mut dyn Regions,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
}

/// `region` を登録してハンドルを返す (最後のエラーは変えない)。
fn added(regions: &mut dyn Regions, region: impl Into<Held>) -> Result<Answer, Halt> {
    let handle = regions.add_region(region.into()).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// 対角の二点の矩形の番地を、下・左・上・右の順で読む。
fn bottom_first(guest: &mut Guest<'_>, rect: Va) -> Result<[i32; 4], Halt> {
    let bottom = i32::from_le_bytes(guest.read::<4>(rect.wrapping_add(12))?);
    let [l0, l1, l2, l3, t0, t1, t2, t3, r0, r1, r2, r3] = guest.read::<12>(rect)?;
    Ok([i32::from_le_bytes([l0, l1, l2, l3]), i32::from_le_bytes([t0, t1, t2, t3]), i32::from_le_bytes([r0, r1, r2, r3]), bottom])
}

/// `CreateRectRgn`。幅か高さが 0 なら空の領域 (ハンドルはできる)。
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_rect_rgn(regions: &mut dyn Regions, (left, top, right, bottom): (Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    added(regions, Region::rect(ordered_box([left.0, top.0, right.0, bottom.0])))
}

/// `CreateRectRgnIndirect`
///
/// # Errors
///
/// 読めない RECT は access violation。ハンドルが尽きたとき。
pub fn create_rect_rgn_indirect(mut state: Shaping<'_>, (rect,): (Va,)) -> Result<Answer, Halt> {
    let corners = bottom_first(&mut state.guest, rect)?;
    added(state.regions, Region::rect(ordered_box(corners)))
}

/// `CreateEllipticRgn`
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_elliptic_rgn(regions: &mut dyn Regions, (left, top, right, bottom): (Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    added(regions, round::elliptic(ordered_box([left.0, top.0, right.0, bottom.0])))
}

/// `CreateEllipticRgnIndirect`
///
/// # Errors
///
/// 読めない RECT は access violation。ハンドルが尽きたとき。
pub fn create_elliptic_rgn_indirect(mut state: Shaping<'_>, (rect,): (Va,)) -> Result<Answer, Halt> {
    let corners = bottom_first(&mut state.guest, rect)?;
    added(state.regions, round::elliptic(ordered_box(corners)))
}

/// `CreateRoundRectRgn`。矩形の対角と直径の符号はどちらでもよい (guest/roundrgn.golden)。
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_round_rect_rgn(regions: &mut dyn Regions, (left, top, right, bottom, width, height): (Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Answer, Halt> {
    added(regions, round::round_rect(ordered_box([left.0, top.0, right.0, bottom.0]), Size { width: width.0, height: height.0 }))
}

/// 番地 `at` の `count` 個の頂点。読めなければ `None`。
fn corners(guest: &mut Guest<'_>, at: Va, count: u32) -> Option<Vec<(i32, i32)>> {
    (0..count)
        .map(|index| {
            let [x0, x1, x2, x3, y0, y1, y2, y3] = guest.read::<8>(Va::new(element(Array { base: at.get(), stride: 8 }, index))).ok()?;
            Some((i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])))
        })
        .collect()
}

/// `CreatePolygonRgn`。NULL か、知らない塗り方か、読めない点があれば、最後のエラーを変えずに NULL。点が 2 より少なければ
/// ERROR_INVALID_PARAMETER で NULL。
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_polygon_rgn(mut state: Shaping<'_>, (points, count, mode): (Va, DataLength, Number)) -> Result<Answer, Halt> {
    let nothing = Answer::new(0);
    if points.get() == 0 {
        return Ok(nothing);
    }
    if count.0 < 2 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let Some(winding) = is_winding(mode.0) else { return Ok(nothing) };
    let Some(verts) = corners(&mut state.guest, points, count.0) else { return Ok(nothing) };
    added(state.regions, polygon::region(&verts, winding))
}

/// `CreatePolyPolygonRgn`。多角形の数の符号、塗り方、点の数と点が読めるか、点の数の小ささの順に確かめる (guest/rgnpoly.golden)。
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_poly_polygon_rgn(mut state: Shaping<'_>, (points, counts, polygons, mode): (Va, Va, Number, Number)) -> Result<Answer, Halt> {
    let nothing = Answer::new(0);
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, 0);
    let polygons = polygons.0.cast_signed();
    if polygons < 0 {
        return Ok(invalid);
    }
    let Some(winding) = is_winding(mode.0) else { return Ok(nothing) };
    if polygons == 0 {
        return Ok(nothing);
    }
    let mut lengths = Vec::new();
    for index in 0..polygons.cast_unsigned() {
        let Ok(bytes) = state.guest.read::<4>(Va::new(element(Array { base: counts.get(), stride: 4 }, index))) else { return Ok(nothing) };
        lengths.push(i32::from_le_bytes(bytes));
    }
    let mut loops = Vec::new();
    let mut from = points;
    for &length in &lengths {
        let count = length.max(0).cast_unsigned();
        let Some(verts) = corners(&mut state.guest, from, count) else { return Ok(nothing) };
        from = Va::new(element(Array { base: from.get(), stride: 8 }, count));
        loops.push(verts);
    }
    if lengths.iter().any(|&length| length < 2) {
        return Ok(invalid);
    }
    added(state.regions, polygon::regions(&loops, winding))
}

/// `ExtCreateRegion`
///
/// RGNDATA の見出し (32 バイト) と矩形の並びを読む。大きさが 32 より小さいか NULL なら ERROR_INVALID_PARAMETER、矩形の数 (nCount) が大きさに入らなけれ
/// ば NULL (大きさが矩形一つぶんの 48 より小さいときだけ ERROR_INVALID_PARAMETER)。XFORM は単位行列なら通る
/// (guest/gdiclip.golden)。読めないデータは access violation で、見出しは +8 の語から読む (guest/gdibadptr.golden の extrgn)。
///
/// # Errors
///
/// 読めないデータは access violation。読めないか単位行列でない XFORM、読めない矩形と、ハンドルが尽きたとき。
pub fn ext_create_region(mut state: Shaping<'_>, (xform, count, data): (Va, DataLength, Va)) -> Result<Answer, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, 0);
    if data.get() == 0 || count.0 < 32 {
        return Ok(invalid);
    }
    if xform.get() != 0 {
        let bytes = state.guest.read::<24>(xform).map_err(|_| Halt::Refused(Gdi32Case::UnreadableXform.into()))?;
        if !is_identity(&bytes) {
            return Err(Halt::Refused(Gdi32Case::NonIdentityXform.into()));
        }
    }
    state.guest.read::<4>(data.wrapping_add(8))?;
    let header = state.guest.read::<32>(data)?;
    let rects = header_rects(&header);
    // nCount の数の矩形が大きさに入らなければ NULL。矩形一つぶんにも足りない大きさだけが ERROR_INVALID_PARAMETER で、他は最後の
    // エラーを変えない (nRgnSize は見ない)。
    if count.0 < data_len(rects) {
        return Ok(if count.0 < data_len(1) { invalid } else { Answer::new(0) });
    }
    let mut rows = Vec::new();
    for index in 0..rects {
        let at = Va::new(element(Array { base: data.wrapping_add(32).get(), stride: 16 }, index));
        let bytes = state.guest.read::<16>(at).map_err(|_| Halt::Refused(Gdi32Case::UnreadableRectangle.into()))?;
        let [left, top, right, bottom] = words(bytes);
        if right > left && bottom > top {
            rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
        }
    }
    added(state.regions, combine_scanline(&rows, &[], Mode::Or))
}

/// RECT の 16 バイトの、左・上・右・下。
pub(super) fn words(bytes: [u8; 16]) -> [i32; 4] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = bytes;
    [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]].map(i32::from_le_bytes)
}
