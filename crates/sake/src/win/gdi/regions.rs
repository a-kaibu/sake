//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域は走査線の分解で正規に持つ: 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を
//! 重なりも接しも無いように併合し、同じ区間の並びが続く帯は縦に繋げる。矩形は上から下へ、同じ上なら
//! 左から右へ並ぶ。GetRegionData の並びがこの正規の形。

use crate::end::End;
use crate::win::api::{Api, At, api, read_bytes, read_rect_16, unsupported, write_guest};
use crate::win::gdi::surface::{Area, Region};
use crate::win::gdi::{Hgdi, Object};
use crate::win::{Env, Reply, Windows};

pub(crate) mod arcmeasured;
pub(crate) mod ellipseframe;
pub(crate) mod roundrect;
pub(crate) mod wideline;
pub(crate) mod insideframe;
pub(crate) mod rroverlap;
pub(crate) mod elliptic;
mod scanline;
pub(crate) use scanline::{Mode, combine_scanline};
use scanline::polygon_rows;

/// 領域の関数。
pub static APIS: [Api; 12] = [
    api!("gdi32", "CreateEllipticRgn", create_elliptic_rgn, 4),
    api!("gdi32", "CreateRectRgn", create_rect_rgn, 4),
    api!("gdi32", "CreateRectRgnIndirect", create_rect_rgn_indirect, 1),
    api!("gdi32", "CombineRgn", combine_rgn, 4),
    api!("gdi32", "PtInRegion", pt_in_region, 3),
    api!("gdi32", "RectInRegion", rect_in_region, 2),
    api!("gdi32", "OffsetRgn", offset_rgn, 3),
    api!("gdi32", "EqualRgn", equal_rgn, 2),
    api!("gdi32", "GetRegionData", get_region_data, 3),
    api!("gdi32", "GetRgnBox", get_rgn_box, 2),
    api!("gdi32", "CreatePolygonRgn", create_polygon_rgn, 3),
    api!("gdi32", "ExtCreateRegion", ext_create_region, 3),
];

/// 領域の複雑さ: 空なら 1、1 つの矩形なら 2、他は 3。
pub(crate) const NULLREGION: u32 = 1;
pub(crate) const SIMPLEREGION: u32 = 2;
pub(crate) const COMPLEXREGION: u32 = 3;

/// 領域の複雑さ。
///
/// # 契約
/// - 前: なし
/// - 後: 空なら NULLREGION、1 つの矩形なら SIMPLEREGION、他は COMPLEXREGION
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn complexity(region: &Region) -> u32 {
    match region.areas().len() {
        0 => NULLREGION,
        1 => SIMPLEREGION,
        _ => COMPLEXREGION,
    }
}

/// i64 を i32 に潰す (領域の座標は i32 から来るが、ずらしで溢れうるので両端に潰す)。
///
/// # 契約
/// - 前: なし
/// - 後: i32 の範囲に潰した値
/// - 変える: なし
/// - 失敗: 何も変えない
fn clamp32(v: i64) -> i32 {
    i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// 領域のオブジェクトを登録する。
///
/// # 契約
/// - 前: なし
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 領域を登録してハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn insert_region(win: &mut Windows, api: &'static str, region: Region) -> Result<u32, End> {
    Ok(win.gdi.insert(Object::Region(region)).ok_or(unsupported(api, "ハンドルの番号が尽きた"))?.0)
}

/// 楕円の領域を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 楕円の領域を作ってハンドルを返す。幅か高さが 0 なら空の領域 (ハンドルはできる)。幅と高さが 1 から 16 なら実機で測った行ごとの区間 @test(sake::gdiellrgn gdiellrgn::the_gdiellrgn_scenario_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_elliptic_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [l, t, r, b]: [u32; 4]) -> Result<Reply, End> {
    let (mut left, mut right) = (i64::from(l.cast_signed()), i64::from(r.cast_signed()));
    let (mut top, mut bottom) = (i64::from(t.cast_signed()), i64::from(b.cast_signed()));
    if left > right {
        std::mem::swap(&mut left, &mut right);
    }
    if top > bottom {
        std::mem::swap(&mut top, &mut bottom);
    }
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    let mut areas: Vec<Area> = Vec::new();
    for (row, x0, x1) in elliptic::rows(width, height) {
        let area = Area {
            left: left.saturating_add(x0),
            top: top.saturating_add(row),
            right: left.saturating_add(x1),
            bottom: top.saturating_add(row).saturating_add(1),
        };
        if let Some(last) = areas.last_mut()
            && last.left == area.left && last.right == area.right && last.bottom == area.top
        {
            last.bottom = area.bottom;
            continue;
        }
        areas.push(area);
    }
    let handle = insert_region(win, "CreateEllipticRgn", Region::of_sorted(areas))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 前: なし
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。幅か高さが 0 か負なら空の領域 (ハンドルはできる)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_rect_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [l, t, r, b]: [u32; 4]) -> Result<Reply, End> {
    let area = Area { left: i64::from(l.cast_signed()), top: i64::from(t.cast_signed()), right: i64::from(r.cast_signed()), bottom: i64::from(b.cast_signed()) };
    let handle = insert_region(win, "CreateRectRgn", Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない RECT、ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。NULL なら 0
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 読むために借りる
fn create_rect_rgn_indirect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CreateRectRgnIndirect";
    if rect == 0 {
        return Ok(Reply::Return(0));
    }
    let [l, t, r, b] = match read_rect_16(win, env, at, rect)? {
        Ok(words) => words,
        Err(_) => return Err(unsupported(API, "読めない RECT")),
    };
    let area = Area { left: i64::from(l), top: i64::from(t), right: i64::from(r), bottom: i64::from(b) };
    let handle = insert_region(win, API, Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 2 つの領域をモードで組み合わせて dst に入れ、結果の複雑さを返す。NULL か知らないモードなら 0
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn combine_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [dst, a, b, mode]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CombineRgn";
    let mode = match Mode::of(mode) {
        // 測っていない番号は 0 を返す (guest/gdirgn.golden の bad.mode)。
        None => return Ok(Reply::Return(0)),
        Some(mode) => mode,
    };
    if dst == 0 || a == 0 || b == 0 {
        return Ok(Reply::Return(0));
    }
    let ra = win.gdi.region(Hgdi(a)).ok_or(unsupported(API, "領域でないハンドル"))?.clone();
    let rb = win.gdi.region(Hgdi(b)).ok_or(unsupported(API, "領域でないハンドル"))?.clone();
    let combined = combine_scanline(ra.areas(), rb.areas(), mode);
    let complexity = complexity(&combined);
    match win.gdi.get_mut(Hgdi(dst)) {
        Some(Object::Region(region)) => *region = combined,
        _ => return Err(unsupported(API, "領域でないハンドル")),
    }
    Ok(Reply::Return(complexity))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 点が領域に入るか (左と上は含み右と下は含まない)。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn pt_in_region(win: &mut Windows, _: &mut Env<'_>, _: At, [rgn, x, y]: [u32; 3]) -> Result<Reply, End> {
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let region = win.gdi.region(Hgdi(rgn)).ok_or(unsupported("PtInRegion", "領域でないハンドル"))?;
    let inside = region.contains(i64::from(x.cast_signed()), i64::from(y.cast_signed()));
    Ok(Reply::Return(if inside { 1 } else { 0 }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドル、読めない RECT なら `End`
/// - 後: 矩形が領域と少しでも重なれば 1。NULL なら 0
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn rect_in_region(win: &mut Windows, env: &mut Env<'_>, at: At, [rgn, rect]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RectInRegion";
    if rgn == 0 || rect == 0 {
        return Ok(Reply::Return(0));
    }
    let region = win.gdi.region(Hgdi(rgn)).ok_or(unsupported(API, "領域でないハンドル"))?.clone();
    let [l, t, r, b] = match read_rect_16(win, env, at, rect)? {
        Ok(words) => words,
        Err(_) => return Err(unsupported(API, "読めない RECT")),
    };
    let area = Area { left: i64::from(l), top: i64::from(t), right: i64::from(r), bottom: i64::from(b) };
    let overlaps = region.areas().iter().any(|part| !part.intersect(area).is_empty());
    Ok(Reply::Return(if overlaps { 1 } else { 0 }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 領域をずらして複雑さを返す。NULL なら 0
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn offset_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [rgn, dx, dy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "OffsetRgn";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let (dx, dy) = (i64::from(dx.cast_signed()), i64::from(dy.cast_signed()));
    match win.gdi.get_mut(Hgdi(rgn)) {
        Some(Object::Region(region)) => {
            *region = region.offset(dx, dy);
            Ok(Reply::Return(complexity(region)))
        }
        _ => Err(unsupported(API, "領域でないハンドル")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 2 つの領域が同じ点を持てば 1。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn equal_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [a, b]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "EqualRgn";
    if a == 0 || b == 0 {
        return Ok(Reply::Return(0));
    }
    let ra = win.gdi.region(Hgdi(a)).ok_or(unsupported(API, "領域でないハンドル"))?;
    let rb = win.gdi.region(Hgdi(b)).ok_or(unsupported(API, "領域でないハンドル"))?;
    // 領域は常に正規の形で持つので、並びの比較で点の一致になる。
    Ok(Reply::Return(if ra == rb { 1 } else { 0 }))
}

/// RGNDATAHEADER の大きさ。
const RGNDATA_HEADER: u32 = 32;

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドル、足りない大きさ、書けない出力先なら `End`
/// - 後: 0 か NULL なら必要な大きさ。他は RGNDATAHEADER と矩形の並びを書いて書いた大きさ。NULL の領域なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_region_data(win: &mut Windows, env: &mut Env<'_>, at: At, [rgn, count, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetRegionData";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let region = win.gdi.region(Hgdi(rgn)).ok_or(unsupported(API, "領域でないハンドル"))?.clone();
    let rects = u32::try_from(region.areas().len()).unwrap_or(u32::MAX);
    let size = RGNDATA_HEADER.saturating_add(rects.saturating_mul(16));
    if count == 0 || data == 0 {
        return Ok(Reply::Return(size));
    }
    if count < size {
        return Err(unsupported(API, "足りない大きさ"));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    let bound = region.bounds().unwrap_or(Area { left: 0, top: 0, right: 0, bottom: 0 });
    // nRgnSize は矩形の並びだけの大きさ (見出しを入れない — guest/gdirgn.golden の hdr)。
    for word in [RGNDATA_HEADER, 1, rects, rects.saturating_mul(16)] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    for area in region.areas() {
        for word in [area.left, area.top, area.right, area.bottom] {
            bytes.extend_from_slice(&clamp32(word).to_le_bytes());
        }
    }
    if write_guest(win, env, at, data, &bytes)?.is_err() {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(size))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドル、書けない RECT なら `End`
/// - 後: 囲む矩形を書いて複雑さを返す。空なら 0 を書いて NULLREGION。NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_rgn_box(win: &mut Windows, env: &mut Env<'_>, at: At, [rgn, rect]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetRgnBox";
    if rgn == 0 || rect == 0 {
        return Ok(Reply::Return(0));
    }
    let region = win.gdi.region(Hgdi(rgn)).ok_or(unsupported(API, "領域でないハンドル"))?.clone();
    let bound = region.bounds().unwrap_or(Area { left: 0, top: 0, right: 0, bottom: 0 });
    let mut bytes = Vec::with_capacity(16);
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    if write_guest(win, env, at, rect, &bytes)?.is_err() {
        return Err(unsupported(API, "書けない RECT"));
    }
    Ok(Reply::Return(complexity(&region)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない点、ハンドルの番号が尽きたら `End`
/// - 後: 多角形の領域を作ってハンドルを返す。整数の x で両端を含まない走査。NULL や頂数が 2 より小さいか知らない形なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる
fn create_polygon_rgn(win: &mut Windows, env: &mut Env<'_>, at: At, [points, count, mode]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreatePolygonRgn";
    if points == 0 || count < 2 {
        return Ok(Reply::Return(0));
    }
    let winding = match mode {
        1 => false,
        2 => true,
        _ => return Ok(Reply::Return(0)),
    };
    let mut verts = Vec::new();
    for i in 0..count {
        let addr = points.wrapping_add(i.wrapping_mul(8));
        let bytes = match read_bytes::<8>(win, env, at, addr)? {
            Ok(bytes) => bytes,
            Err(_) => return Err(unsupported(API, "読めない点")),
        };
        verts.push((i64::from(crate::win::api::le_i32_at(&bytes, 0)), i64::from(crate::win::api::le_i32_at(&bytes, 1))));
    }
    let rows = polygon_rows(&verts, winding);
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(win, API, region)?;
    Ok(Reply::Return(handle))
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りなければ失敗、
/// 0 や NULL なら NULL。xform は単位行列なら通る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めないデータ、単位行列でない xform、ハンドルの番号が尽きたら `End`
/// - 後: データの矩形の領域を作ってハンドルを返す。0 や NULL、数の足りないデータなら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる
fn ext_create_region(win: &mut Windows, env: &mut Env<'_>, at: At, [xform, count, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "ExtCreateRegion";
    if data == 0 || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count < 32 {
        return Ok(Reply::Return(0));
    }
    if xform != 0 {
        // 単位行列 (eM11=eM22=1.0f、他は 0) だけ通す。
        use crate::win::api::read_bytes;
        let bytes = match read_bytes::<24>(win, env, at, xform)? {
            Ok(bytes) => bytes,
            Err(_) => return Err(unsupported(API, "読めない xform")),
        };
        let f32at = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(f32::from_le_bytes);
        let identity = f32at(0) == Some(1.0) && f32at(3) == Some(1.0) && f32at(1) == Some(0.0) && f32at(2) == Some(0.0) && f32at(4) == Some(0.0) && f32at(5) == Some(0.0);
        if !identity {
            return Err(unsupported(API, "単位行列でない xform"));
        }
    }
    use crate::win::api::read_bytes;
    let header = match read_bytes::<32>(win, env, at, data)? {
        Ok(bytes) => bytes,
        Err(_) => return Err(unsupported(API, "読めないデータ")),
    };
    let dword = |bytes: &[u8], i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes);
    let nrects = dword(&header, 2);
    let need = 32u32.saturating_add(nrects.saturating_mul(16));
    if count < need {
        return Ok(Reply::Return(0));
    }
    let mut rows = Vec::new();
    let mut i = 0u32;
    while i < nrects {
        let addr = data.wrapping_add(32).wrapping_add(i.wrapping_mul(16));
        let [left, top, right, bottom] = match read_rect_16(win, env, at, addr)? {
            Ok(words) => words,
            Err(_) => return Err(unsupported(API, "読めない矩形")),
        };
        if right > left && bottom > top {
            rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(win, API, region)?;
    Ok(Reply::Return(handle))
}
