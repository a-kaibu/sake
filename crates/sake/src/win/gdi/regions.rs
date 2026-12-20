//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域は走査線の分解で正規に持つ: 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を
//! 重なりも接しも無いように併合し、同じ区間の並びが続く帯は縦に繋げる。矩形は上から下へ、同じ上なら
//! 左から右へ並ぶ。GetRegionData の並びがこの正規の形。

use sake_cpu::integer::{saturating_i32_from_i64, saturating_usize_from_i128};

use crate::end::End;
use crate::win::api::{Api, At, api, read_bytes, read_rect_16, write_guest};
use crate::win::gdi::surface::{Area, Region};
use crate::win::gdi::{Hgdi, Object};
use crate::win::{Env, Reply, Windows, WinError};

pub(crate) mod arcmeasured;
pub(crate) mod roundinsets;
pub(crate) mod ellipseframe;
pub(crate) mod roundrect;
pub(crate) mod wideline;
pub(crate) mod insideframe;
pub(crate) mod rroverlap;
pub(crate) mod elliptic;
mod scanline;
pub(crate) use scanline::{Mode, combine_scanline};
use scanline::polygon_rows;

pub(crate) use scanline::polygon_rows_integer as polygon_rows_integer_pub;
pub(crate) use scanline::polygon_rows_scaled as polygon_rows_scaled_pub;

/// 領域の関数。
pub static APIS: [Api; 14] = [
    api!("gdi32", "CreateEllipticRgn", create_elliptic_rgn, 4),
    api!("gdi32", "CreateRectRgn", create_rect_rgn, 4),
    api!("gdi32", "CreateRectRgnIndirect", create_rect_rgn_indirect, 1),
    api!("gdi32", "SetRectRgn", set_rect_rgn, 5),
    api!("gdi32", "CreateRoundRectRgn", create_round_rect_rgn, 6),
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
    saturating_i32_from_i64(v)
}

/// 領域のオブジェクトを登録する。
///
/// # 契約
/// - 前: なし
/// - 後: 領域を登録してハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(crate) fn insert_region(win: &mut Windows, api: &'static str, region: Region) -> u32 {
    // 実機はハンドルが尽きても音もなく NULL を返す (尽きるのは 10 億個の先で実際には起きない)。
    let _ = api;
    win.gdi.insert(Object::Region(region)).map_or(0, |handle| handle.0)
}

/// 楕円の領域を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 楕円の領域を作ってハンドルを返す。幅か高さが 0 なら空の領域 (ハンドルはできる)。幅と高さが 1 から 16 なら実機で測った行ごとの区間 @test(sake::gdiellrgn gdiellrgn::the_gdiellrgn_scenario_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_elliptic_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [l, t, r, b]: [u32; 4]) -> Result<Reply, End> {
    let Area { left, top, right, bottom } = ordered_box([l, t, r, b].map(u32::cast_signed));
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    // 縮退の規則 (rgprobe2): 幅か高さが 0 でもう片方が 2 以上なら細い矩形が残る。
    // 幅 0 なら左へ 1 ずれた幅 1 の列 (高さ−1 行)、高さ 0 なら上へ 1 ずれた高さ 1 の行 (幅−1 列)。
    // 両方 0 なら左上へ 1 ずれた 1 画素。幅 1・高さ 1 は空。
    if width == 0 || height == 0 {
        let mut areas: Vec<Area> = Vec::new();
        let degenerate = match (width, height) {
            (0, 0) => Some(Area { left: left.wrapping_sub(1), top: top.wrapping_sub(1), right: left, bottom: top }),
            (0, h) if h >= 2 => Some(Area { left: left.wrapping_sub(1), top, right: left, bottom: top.wrapping_add(h).wrapping_sub(1) }),
            (w, 0) if w >= 2 => Some(Area { left, top: top.wrapping_sub(1), right: left.wrapping_add(w).wrapping_sub(1), bottom: top }),
            _ => None,
        };
        if let Some(area) = degenerate {
            areas.push(area);
        }
        let handle = insert_region(win, "CreateEllipticRgn", Region::of_sorted(areas));
        return Ok(Reply::Return(handle));
    }
    let handle = insert_region(win, "CreateEllipticRgn", Region::of_sorted(elliptic_bands(width, height, left, top)));
    Ok(Reply::Return(handle))
}

/// 楕円の走査の行を箱 (left, top) に置いて矩形の帯にする (接した行は縦に繋げる)。
///
/// # 契約
/// - 前: なし
/// - 後: 幅 `width`・高さ `height` の楕円の走査の行の帯 (空の行は無い)
/// - 変える: なし
/// - 失敗: 何も変えない
fn elliptic_bands(width: i64, height: i64, left: i64, top: i64) -> Vec<Area> {
    merge_rows(elliptic::rows(width, height).into_iter().map(|(row, x0, x1)| Area {
        left: left.saturating_add(x0),
        top: top.saturating_add(row),
        right: left.saturating_add(x1),
        bottom: top.saturating_add(row).saturating_add(1),
    }))
}

/// 行ごとの走査を矩形の帯に併合する — 空の行を落とし、左右の同じ接した行は縦に繋げる。
///
/// # 契約
/// - 前: `scans` は上の行から順に並ぶ
/// - 後: 空でない走査の帯 (接した同じ幅の行は一つの矩形)
/// - 変える: なし
/// - 失敗: 何も変えない
fn merge_rows(scans: impl Iterator<Item = Area>) -> Vec<Area> {
    let mut areas: Vec<Area> = Vec::new();
    for scan in scans {
        if scan.right <= scan.left {
            continue;
        }
        if let Some(last) = areas.last_mut()
            && last.left == scan.left && last.right == scan.right && last.bottom == scan.top
        {
            last.bottom = scan.bottom;
            continue;
        }
        areas.push(scan);
    }
    areas
}

/// 一つの次元での重なり。縮退した区間 (`rl` == `rr`) は両端を含む線として測る (rgprobe21-23):
/// 帯の右端や下端に接していても重なる。縮退していない区間は通常の半開き。
///
/// # 契約
/// - 前: `rl` <= `rr`・`bl` <= `br`
/// - 後: 区間が重なれば真。`rl` == `rr` なら両端を含む線として、他は半開きとして測る
/// - 変える: なし
/// - 失敗: 何も変えない
fn overlaps_dim(rl: i64, rr: i64, bl: i64, br: i64) -> bool {
    if rl == rr { rl <= br && rl >= bl } else { rl < br && rr > bl }
}

/// 逆転した矩形を正規化する (実機: CreateRectRgn(10,12,20,10) は [10,10,20,12] になる — rgprobe1)。
///
/// # 契約
/// - 前: なし
/// - 後: left <= right・top <= bottom の矩形 (同じ点の組)
/// - 変える: なし
/// - 失敗: 何も変えない
fn normalize_rect(l: i64, t: i64, r: i64, b: i64) -> Area {
    Area { left: l.min(r), top: t.min(b), right: l.max(r), bottom: t.max(b) }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 角の丸い矩形の領域を作ってハンドルを返す。領域は右と下が 1 画素内側。角の走査は
///   大きい箱で測った表 (roundinsets) で、表に無い大きさは楕円の走査で近似する。
///   小さい箱での幅依存と角の縮小は未測定
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_round_rect_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [l, t, r, b, cw, ch]: [u32; 6]) -> Result<Reply, End> {
    let area = normalize_rect(i64::from(l.cast_signed()), i64::from(t.cast_signed()), i64::from(r.cast_signed()), i64::from(b.cast_signed()));
    let width = area.right.saturating_sub(area.left);
    let height = area.bottom.saturating_sub(area.top);
    // 角が 1 以下ならただの矩形 (右と下は 1 内側 — rgprobe3 の c0,0 と c1,1)。
    let (cw, ch) = (i64::from(cw.cast_signed()).abs(), i64::from(ch.cast_signed()).abs());
    if cw <= 1 || ch <= 1 || width <= 1 || height <= 1 {
        let plain = Area { left: area.left, top: area.top, right: area.right.wrapping_sub(1), bottom: area.bottom.wrapping_sub(1) };
        let handle = insert_region(win, "CreateRoundRectRgn", Region::rect(plain));
        return Ok(Reply::Return(handle));
    }
    // 角が両方の次元で箱以上なら、領域は箱の楕円そのもの (rgprobe27 — c20x18・c30x25 とも
    // ellipse 20x18 と一致した)。
    if cw >= width && ch >= height {
        let bands = elliptic_bands(width, height, area.left, area.top);
        let handle = insert_region(win, "CreateRoundRectRgn", Region::of_sorted(bands));
        return Ok(Reply::Return(handle));
    }
    // 角は箱を超えない大きさに縮む (rgprobe11)。走査は roundinsets の表、無ければ楕円で近似。
    let corner_w = cw.min(width);
    let corner_h = ch.min(height);
    let rows = height.wrapping_sub(1).max(0);
    let mut insets: Vec<i64> = Vec::with_capacity(saturating_usize_from_i128(i128::from(rows)));
    let ell_rows: Vec<(i64, i64, i64)> = if roundinsets::corner_insets(corner_w, corner_h).is_none() {
        elliptic::rows(corner_w.saturating_add(2), corner_h.saturating_add(2))
    } else {
        Vec::new()
    };
    for row in 0..rows {
        let top_inset = roundinsets::corner_insets(corner_w, corner_h)
            .and_then(|seq| seq.get(saturating_usize_from_i128(i128::from(row))).copied())
            .map(i64::from)
            .or_else(|| {
                ell_rows.iter().find(|(r, _, _)| *r == row).map(|(_, x0, _)| *x0)
            })
            .unwrap_or(0);
        insets.push(top_inset);
    }
    // 上の角は行そのまま、下の角は行を逆に読む。重なるときは大きい方。
    let scans = (0..rows).map(|row| {
        let top = insets.get(saturating_usize_from_i128(i128::from(row))).copied().unwrap_or(0);
        let bottom = insets.get(saturating_usize_from_i128(i128::from(rows.saturating_sub(1).saturating_sub(row)))).copied().unwrap_or(0);
        let inset = top.max(bottom).max(0);
        Area {
            left: area.left.saturating_add(inset),
            top: area.top.saturating_add(row),
            right: area.right.saturating_sub(1).saturating_sub(inset),
            bottom: area.top.saturating_add(row).saturating_add(1),
        }
    });
    let handle = insert_region(win, "CreateRoundRectRgn", Region::of_sorted(merge_rows(scans)));
    Ok(Reply::Return(handle))
}

/// 領域の対角の二点はどの順でもよい (kikizake region の combine 系列)。
///
/// # 契約
/// - 前: なし
/// - 後: 各軸の小さい方が左上、大きい方が右下
/// - 変える: なし
pub(super) fn ordered_box(points: [i32; 4]) -> Area {
    let [x, y, u, v] = points.map(i64::from);
    Area { left: x.min(u), top: y.min(v), right: x.max(u), bottom: y.max(v) }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 矩形の領域を作ってハンドルを返す。対角の二点の順は任意。幅か高さが 0 なら空の領域 (ハンドルはできる)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_rect_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [l, t, r, b]: [u32; 4]) -> Result<Reply, End> {
    let area = ordered_box([l, t, r, b].map(u32::cast_signed));
    let handle = insert_region(win, "CreateRectRgn", Region::rect(area));
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 領域を矩形に据え直す (逆転は正規化する)。NULL か領域でないハンドルなら 0、他は 1
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn set_rect_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [rgn, l, t, r, b]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "SetRectRgn";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let area = normalize_rect(i64::from(l.cast_signed()), i64::from(t.cast_signed()), i64::from(r.cast_signed()), i64::from(b.cast_signed()));
    match win.gdi.get_mut(Hgdi(rgn)) {
        Some(Object::Region(region)) => {
            *region = Region::rect(area);
            Ok(Reply::Return(1))
        }
        _ => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない RECT、ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。NULL なら 0
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 読むために借りる
fn create_rect_rgn_indirect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CreateRectRgnIndirect";
    // 実機は矩形を検証しない — NULL・野性・縁のどれでも access violation (membad プローブの crri.*)。
    // 語は +0xc から読む (crri.null/in_one/edge の違反の番地)。
    let [l, t, r, b] = match crate::win::api::read_rect_bottom_first(win, env, at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let area = ordered_box([l, t, r, b]);
    let handle = insert_region(win, API, Region::rect(area));
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 2 つの領域をモードで組み合わせて dst に入れ、結果の複雑さを返す。COPY は第二の入力を見ない。必要なハンドルが NULL か知らないモードなら 0
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn combine_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [dst, a, b, mode]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CombineRgn";
    let mode = match Mode::of(mode) {
        // 測っていない番号は 0 を返す (guest/gdirgn.golden の bad.mode)。
        None => return Ok(Reply::Return(0)),
        Some(mode) => mode,
    };
    if dst == 0 || a == 0 || (mode != Mode::Copy && b == 0) {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに 0 とする (membad プローブの combinergn.brush_dst/dc_dst)。
    let Some(ra) = win.gdi.region(Hgdi(a)) else {
        return Ok(Reply::Return(0));
    };
    let combined = if mode == Mode::Copy {
        ra.clone()
    } else {
        let Some(rb) = win.gdi.region(Hgdi(b)) else {
            return Ok(Reply::Return(0));
        };
        combine_scanline(ra.areas(), rb.areas(), mode)
    };
    let complexity = complexity(&combined);
    match win.gdi.get_mut(Hgdi(dst)) {
        Some(Object::Region(region)) => *region = combined,
        _ => return Ok(Reply::Return(0)),
    }
    Ok(Reply::Return(complexity))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 点が領域に入るか (左と上は含み右と下は含まない)。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn pt_in_region(win: &mut Windows, _: &mut Env<'_>, _: At, [rgn, x, y]: [u32; 3]) -> Result<Reply, End> {
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに失敗値とする (membad プローブの領域族)。
    let Some(region) = win.gdi.region(Hgdi(rgn)) else {
        return Ok(Reply::Return(0));
    };
    let inside = region.contains(i64::from(x.cast_signed()), i64::from(y.cast_signed()));
    Ok(Reply::Return(if inside { 1 } else { 0 }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 矩形が領域と少しでも重なれば 1。領域が NULL なら 0。読めない矩形は access violation (実機と同じ)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn rect_in_region(win: &mut Windows, env: &mut Env<'_>, at: At, [rgn, rect]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RectInRegion";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに失敗値とする (membad プローブの領域族)。
    let Some(region) = win.gdi.region(Hgdi(rgn)) else {
        return Ok(Reply::Return(0));
    };
    // 実機は矩形を検証しない — NULL・野性・縁のどれでも access violation (membad プローブの rectinrgn.*)。
    let area = match read_rect_16(win, env, at, rect)? {
        Ok(words) => ordered_box(words),
        Err(reply) => return Ok(reply),
    };
    // 縮退した矩形 (幅か高さが 0) は両端を含む線として重なりを測る (rgprobe21-23)。
    let overlaps = region.areas().iter().any(|part| {
        overlaps_dim(area.left, area.right, part.left, part.right) && overlaps_dim(area.top, area.bottom, part.top, part.bottom)
    });
    Ok(Reply::Return(if overlaps { 1 } else { 0 }))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 領域をずらして複雑さを返す。NULL なら 0
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn offset_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [rgn, dx, dy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "OffsetRgn";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let (dx, dy) = (i64::from(dx.cast_signed()), i64::from(dy.cast_signed()));
    // 実機は領域でないハンドルをエラーを変えずに 0 とする (membad プローブの offsetrgn.brush)。
    match win.gdi.get_mut(Hgdi(rgn)) {
        Some(Object::Region(region)) => {
            *region = region.offset(dx, dy);
            Ok(Reply::Return(complexity(region)))
        }
        _ => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 2 つの領域が同じ点を持てば 1。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn equal_rgn(win: &mut Windows, _: &mut Env<'_>, _: At, [a, b]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "EqualRgn";
    if a == 0 || b == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに失敗値とする (membad プローブの領域族)。
    let Some(ra) = win.gdi.region(Hgdi(a)) else {
        return Ok(Reply::Return(0));
    };
    // 実機は領域でないハンドルをエラーを変えずに失敗値とする (membad プローブの領域族)。
    let Some(rb) = win.gdi.region(Hgdi(b)) else {
        return Ok(Reply::Return(0));
    };
    // 領域は常に正規の形で持つので、並びの比較で点の一致になる。
    Ok(Reply::Return(if ra == rb { 1 } else { 0 }))
}

/// RGNDATAHEADER の大きさ。
const RGNDATA_HEADER: u32 = 32;

/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: NULL の入れ物なら必要な大きさ。大きさが足りなければ 0。他は RGNDATAHEADER と矩形の並びを書いて書いた大きさ。NULL の領域なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_region_data(win: &mut Windows, env: &mut Env<'_>, at: At, [rgn, count, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetRegionData";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに失敗値とする (membad プローブの領域族)。
    let Some(region) = win.gdi.region(Hgdi(rgn)) else {
        return Ok(Reply::Return(0));
    };
    let region = region.clone();
    let rects = crate::guest::len32_saturating(region.areas().len());
    let size = RGNDATA_HEADER.saturating_add(rects.saturating_mul(16));
    // 実機は NULL の入れ物なら大きさだけを返し、他で大きさが足りなければエラーを変えずに 0 とする (membad プローブの grd.* と guest/gdirgn.golden の data.rect)。
    if data == 0 {
        return Ok(Reply::Return(size));
    }
    if count < size {
        return Ok(Reply::Return(0));
    }
    let mut bytes = Vec::with_capacity(crate::guest::host_len(size));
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
    // 実機は書けない出力先をエラーを変えずに 0 で返す (membad プローブの rgndata.ro)。
    if write_guest(win, env, at, data, &bytes)?.is_err() {
        return Ok(Reply::Return(0));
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
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は領域でないハンドルをエラーを変えずに 0 とする (membad プローブの getrgnbox.brush/dc)。
    let Some(region) = win.gdi.region(Hgdi(rgn)) else {
        return Ok(Reply::Return(0));
    };
    let region = region.clone();
    let bound = region.bounds().unwrap_or(Area { left: 0, top: 0, right: 0, bottom: 0 });
    let mut bytes = Vec::with_capacity(16);
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    // 実機は出力の矩形を検証しない — NULL・読み取り専用・縁のどれでも access violation (membad プローブの rgnbox.*)。
    if let Err(reply) = write_guest(win, env, at, rect, &bytes)? {
        return Ok(reply);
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
            // 実機は読めない点を graceful に 0 とする (membad プローブの poly 系と同じ保護)。
            Err(_) => return Ok(Reply::Return(0)),
        };
        verts.push((i64::from(crate::win::api::le_i32_at(&bytes, 0)), i64::from(crate::win::api::le_i32_at(&bytes, 1))));
    }
    let region = Region::of_sorted(polygon_rows(&verts, winding));
    let handle = insert_region(win, API, region);
    Ok(Reply::Return(handle))
}

/// xform を矩形の四つの角に掛けて写した領域の行。
///
/// 実機 (専用プローブで測定): 軸に平行な変換では角の座標を浮動小数点で変換し、半は上への
/// 最近接に丸める (16.5→17・12.25→12)。丸めた四つの角が軸に平行な矩形を成せば (x と y が
/// それぞれ 2 値だけ) その矩形 — 平行移動・拡大縮小・反転・90 度ちょうどの回転。
/// 斜めの回転やせん断では変換した四角形を画素の走査で階段状の領域にする (rot45・shear の
/// プローブ) — PathToRegion と同じ 1/16 の精度で走査する。
///
/// # 契約
/// - 前: なし
/// - 後: 行ごとの矩形の列
fn transform_rect(m: [f32; 6], left: i32, top: i32, right: i32, bottom: i32) -> Vec<Area> {
    let widen = f64::from;
    let point = |x: i32, y: i32| -> (f64, f64) {
        let (xf, yf) = (f64::from(x), f64::from(y));
        (xf * widen(m[0]) + yf * widen(m[2]) + widen(m[4]), xf * widen(m[1]) + yf * widen(m[3]) + widen(m[5]))
    };
    let floats = [point(left, top), point(right, top), point(right, bottom), point(left, bottom)];
    let corners: Vec<(i64, i64)> = floats.iter().map(|c| (super::xform::round_half_up(c.0), super::xform::round_half_up(c.1))).collect();
    let xmin = corners.iter().map(|c| c.0).min().unwrap_or(0);
    let xmax = corners.iter().map(|c| c.0).max().unwrap_or(0);
    let ymin = corners.iter().map(|c| c.1).min().unwrap_or(0);
    let ymax = corners.iter().map(|c| c.1).max().unwrap_or(0);
    let aligned = corners.iter().all(|c| (c.0 == xmin || c.0 == xmax) && (c.1 == ymin || c.1 == ymax));
    if aligned {
        return vec![Area { left: xmin, top: ymin, right: xmax, bottom: ymax }];
    }
    // 斜め: 浮動小数点の角を 1/16 の精度にして四角形を走査する。半画素ずらすのは
    // 走査が整数の格子で交差を求めるので、画素の真ん中 (y+0.5) での交差に読み替えるため。
    let scaled: Vec<(i64, i64)> = floats.iter().map(|c| (super::xform::round_half_up(c.0 * 16.0).wrapping_sub(8), super::xform::round_half_up(c.1 * 16.0).wrapping_sub(8))).collect();
    scanline::polygon_rows_scaled(&scaled, false, 4)
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りなければ失敗、
/// 0 や NULL なら NULL。xform は矩形の角に掛ける — 軸に平行なら丸めた矩形、斜めなら画素の
/// 真ん中の標本化で走査変換した階段状の領域 (専用プローブで rot45・shear とも一致)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めないデータ、ハンドルの番号が尽きたら `End`
/// - 後: データの矩形の領域を作ってハンドルを返す。0 や NULL、数の足りないデータなら 0
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる
fn ext_create_region(win: &mut Windows, env: &mut Env<'_>, at: At, [xform, count, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "ExtCreateRegion";
    // 実機は count の足りない呼び出しを ERROR_INVALID_PARAMETER で返す (membad プローブの extcr.*)。
    if data == 0 || count == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if count < 32 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // xform は読んで各矩形の角に掛ける — 実機 (専用プローブで測定) は角の座標を浮動小数点で
    // 変換して半は上へ丸め、結果が軸に平行な矩形ならその矩形の領域を返す (平行移動・拡大縮小・
    // 反転・90 度ちょうどの回転)。斜めの回転やせん断では矩形の階段状の領域へ走査変換するが、
    // その規則は深い — 軸に平行にならない変換は Unsupported に残す。
    let matrix = if xform != 0 {
        use crate::win::api::read_bytes;
        let bytes = match read_bytes::<24>(win, env, at, xform)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        let f32at = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(f32::from_le_bytes).unwrap_or(0.0);
        Some([f32at(0), f32at(1), f32at(2), f32at(3), f32at(4), f32at(5)])
    } else {
        None
    };
    use crate::win::api::read_bytes;
    // 実機は読めないデータを access violation とする (membad プローブの extrgn.wild/edge)。
    // 語は +8 (nCount) から読む — wild なら +8・縁またぎなら +8 の語の届く不通のバイトで落ちる。
    if let Err(reply) = read_bytes::<4>(win, env, at, data.wrapping_add(8))? {
        return Ok(reply);
    }
    let header = match read_bytes::<32>(win, env, at, data)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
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
            Err(reply) => return Ok(reply),
        };
        if right > left && bottom > top {
            match matrix {
                None => rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) }),
                Some(m) => {
                    for area in transform_rect(m, left, top, right, bottom) {
                        // 零の行列などで潰れた矩形は領域に入らない (実機は零の行列で 0 個の矩形)。
                        if area.right > area.left && area.bottom > area.top {
                            rows.push(area);
                        }
                    }
                },
            }
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(win, API, region);
    Ok(Reply::Return(handle))
}
