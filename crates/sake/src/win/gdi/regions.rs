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

/// 領域の関数。
pub static APIS: [Api; 11] = [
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

/// CombineRgn のモード。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// 重なり (RGN_AND)。
    And,
    /// 和 (RGN_OR)。
    Or,
    /// 対称差 (RGN_XOR)。
    Xor,
    /// 差 (RGN_DIFF)。
    Diff,
    /// 複写 (RGN_COPY)。
    Copy,
}

impl Mode {
    /// 番号から。測っていない番号なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 1 は And、2 は Or、3 は Xor、4 は Diff、5 は Copy
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn of(mode: u32) -> Option<Mode> {
        match mode {
            1 => Some(Mode::And),
            2 => Some(Mode::Or),
            3 => Some(Mode::Xor),
            4 => Some(Mode::Diff),
            5 => Some(Mode::Copy),
            _ => None,
        }
    }
}

/// 並んで重ならない x の区間 `[l, r)` の組に区間を足す (重なりか接するものは併合)。
///
/// # 契約
/// - 前: `runs` は左の昇順で重ならない
/// - 後: `l..r` を足して併合した、左の昇順で重ならない区間の組
/// - 変える: runs
/// - 失敗: 何も変えない
fn add_run(runs: &mut Vec<(i64, i64)>, l: i64, r: i64) {
    if r <= l {
        return;
    }
    runs.push((l, r));
    runs.sort_unstable();
    let mut merged: Vec<(i64, i64)> = Vec::with_capacity(runs.len());
    for &(l, r) in runs.iter() {
        match merged.last_mut() {
            Some(&mut (ml, ref mut mr)) if l <= *mr => {
                let _ = ml;
                *mr = (*mr).max(r);
            }
            _ => merged.push((l, r)),
        }
    }
    *runs = merged;
}

/// 帯 `[y0, y1)` を覆う矩形の x の区間の組。
///
/// # 契約
/// - 前: なし
/// - 後: 帯に重なる矩形の x の区間を併合した、左の昇順で重ならない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn band_runs(rects: &[Area], y0: i64, y1: i64) -> Vec<(i64, i64)> {
    let mut runs = Vec::new();
    for rect in rects {
        if rect.top < y1 && y0 < rect.bottom {
            add_run(&mut runs, rect.left, rect.right);
        }
    }
    runs
}

/// 区間の組同士の演算。両方とも左の昇順で重ならないものとする。
///
/// # 契約
/// - 前: `a`・`b` は左の昇順で重ならない
/// - 後: モードの演算の結果の、左の昇順で重ならない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn combine_runs(a: &[(i64, i64)], b: &[(i64, i64)], mode: Mode) -> Vec<(i64, i64)> {
    match mode {
        Mode::Copy => a.to_vec(),
        Mode::Or => {
            let mut runs = a.to_vec();
            for &(l, r) in b {
                add_run(&mut runs, l, r);
            }
            runs
        }
        Mode::And => {
            let mut out = Vec::new();
            for &(al, ar) in a {
                for &(bl, br) in b {
                    let (l, r) = (al.max(bl), ar.min(br));
                    if r > l {
                        out.push((l, r));
                    }
                }
            }
            out
        }
        Mode::Diff => {
            let mut out = Vec::new();
            for &(al, ar) in a {
                let mut rest = vec![(al, ar)];
                for &(bl, br) in b {
                    let mut next = Vec::new();
                    for (l, r) in rest {
                        if br <= l || r <= bl {
                            next.push((l, r));
                            continue;
                        }
                        if l < bl {
                            next.push((l, bl));
                        }
                        if br < r {
                            next.push((br, r));
                        }
                    }
                    rest = next;
                }
                out.extend(rest);
            }
            out
        }
        Mode::Xor => {
            // (a - b) ∪ (b - a)。両方は重ならないので単に繋げて併合。
            let mut out = combine_runs(a, b, Mode::Diff);
            for (l, r) in combine_runs(b, a, Mode::Diff) {
                add_run(&mut out, l, r);
            }
            out
        }
    }
}

/// 走査線の分解で正規の形に組み合わせる。
///
/// 全ての矩形の上下の辺の位置で帯に分け、帯ごとにモードの演算をし、同じ区間の並びが続く帯は縦に
/// 繋げる。矩形は上から下へ、同じ上なら左から右へ (guest/gdirgn.golden の GetRegionData の並び)。
///
/// # 契約
/// - 前: なし
/// - 後: 演算の結果の領域を、互いに重ならない正規の並びの矩形で持つ
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn combine_scanline(a: &[Area], b: &[Area], mode: Mode) -> Region {
    let mut ys: Vec<i64> = a.iter().chain(b.iter()).flat_map(|rect| [rect.top, rect.bottom]).collect();
    ys.sort_unstable();
    ys.dedup();
    let mut open: Vec<(i64, i64, i64)> = Vec::new();
    let mut out: Vec<Area> = Vec::new();
    for pair in ys.windows(2) {
        let (y0, y1) = match pair {
            [y0, y1] => (*y0, *y1),
            _ => continue,
        };
        if y1 <= y0 {
            continue;
        }
        let runs = combine_runs(&band_runs(a, y0, y1), &band_runs(b, y0, y1), mode);
        let same = open.len() == runs.len() && open.iter().zip(runs.iter()).all(|((ol, or_, _), &(rl, rr))| (*ol, *or_) == (rl, rr));
        if same {
            continue;
        }
        for (l, r, top) in open.drain(..) {
            out.push(Area { left: l, top, right: r, bottom: y0 });
        }
        for (l, r) in runs {
            open.push((l, r, y0));
        }
    }
    if let Some(&last) = ys.last() {
        for (l, r, top) in open.drain(..) {
            out.push(Area { left: l, top, right: r, bottom: last });
        }
    }
    out.sort_by_key(|area| (area.top, area.left));
    Region::of_sorted(out)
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

/// 床への除算 (b は正)。
///
/// # 契約
/// - 前: b は正
/// - 後: a ÷ b の床
/// - 変える: なし
/// - 失敗: 何も変えない
fn floor_div(a: i64, b: i64) -> i64 {
    let q = a.checked_div(b).unwrap_or(0);
    if a.checked_rem(b).unwrap_or(0) != 0 && ((a < 0) != (b < 0)) {
        q.saturating_sub(1)
    } else {
        q
    }
}

/// 走査線の整数の交差 (分子と分母。x = num/den)。
struct Crossing {
    num: i64,
    den: i64,
    updown: i64,
}

/// 整数の走査線 `y` と多角形の辺の交差を、x の昇順で集める。
///
/// # 契約
/// - 前: なし
/// - 後: 辺をまたぐごとの交差 (x の昇順)
/// - 変える: なし
/// - 失敗: 何も変えない
fn crossings_at(verts: &[(i64, i64)], y: i64) -> Vec<Crossing> {
    let mut crossings = Vec::new();
    let n = verts.len();
    for i in 0..n {
        let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
        let (Some(&(x1, y1)), Some(&(x2, y2))) = (verts.get(i), verts.get(next)) else { continue };
        if y1 == y2 {
            continue;
        }
        if y < y1.min(y2) || y >= y1.max(y2) {
            continue;
        }
        let dy = y2.saturating_sub(y1);
        let num = x1.saturating_mul(dy).saturating_add(y.saturating_sub(y1).saturating_mul(x2.saturating_sub(x1)));
        let (num, den) = if dy < 0 { (num.saturating_neg(), dy.saturating_neg()) } else { (num, dy) };
        crossings.push(Crossing { num, den, updown: if y2 > y1 { 1 } else { -1 } });
    }
    crossings.sort_by(|a, b| a.num.saturating_mul(b.den).cmp(&b.num.saturating_mul(a.den)));
    crossings
}

/// 交差を対にする (塗りの形で)。
///
/// # 契約
/// - 前: `crossings` は x の昇順
/// - 後: 塗る区間の対。交互なら単に並んで対、巻数なら深さが 0 から入って 0 に戻るまで
/// - 変える: なし
/// - 失敗: 何も変えない
fn pair_crossings(crossings: &[Crossing], winding: bool) -> Vec<(&Crossing, &Crossing)> {
    let mut spans = Vec::new();
    if winding {
        let mut depth: i64 = 0;
        let mut start: Option<&Crossing> = None;
        for c in crossings {
            let was = depth;
            depth = depth.saturating_add(c.updown);
            if was == 0 && depth != 0 {
                start = Some(c);
            } else if was != 0 && depth == 0 && let Some(lo) = start.take() {
                spans.push((lo, c));
            }
        }
    } else {
        let mut iter = crossings.iter();
        while let (Some(lo), Some(hi)) = (iter.next(), iter.next()) {
            spans.push((lo, hi));
        }
    }
    spans
}

/// 多角形の領域の走査線の矩形。整数の x で両端を含まない (guest/gdirgn2.golden。
/// 画素の中心で塗る描画の Polygon とは規則が違う)。
///
/// # 契約
/// - 前: なし
/// - 後: 行ごとの矩形の列 (正規化はしていない)
/// - 変える: なし
/// - 失敗: 何も変えない
fn polygon_rows(verts: &[(i64, i64)], winding: bool) -> Vec<Area> {
    let mut out = Vec::new();
    let ymin = verts.iter().map(|v| v.1).min().unwrap_or(0);
    let ymax = verts.iter().map(|v| v.1).max().unwrap_or(0);
    let mut y = ymin;
    while y <= ymax {
        let crossings = crossings_at(verts, y);
        for (lo, hi) in pair_crossings(&crossings, winding) {
            // 整数の x で lo より大きく hi より小さい (両端を含まない — guest/gdirgn2.golden の頂点の行)。
            // 左は floor(lo)+1、右は ceil(hi) (排他)。den は正に直してある。
            let left = floor_div(lo.num, lo.den).saturating_add(1);
            let right = floor_div(hi.num.saturating_add(hi.den).saturating_sub(1), hi.den);
            if right > left {
                out.push(Area { left, top: y, right, bottom: y.saturating_add(1) });
            }
        }
        y = y.saturating_add(1);
    }
    out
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
        let word = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes);
        verts.push((i64::from(word(0)), i64::from(word(1))));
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
