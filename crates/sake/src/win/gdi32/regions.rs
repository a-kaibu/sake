//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域は走査線の分解で正規に持つ: 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を
//! 重なりも接しも無いように併合し、同じ区間の並びが続く帯は縦に繋げる。矩形は上から下へ、同じ上なら
//! 左から右へ並ぶ。GetRegionData の並びがこの正規の形。

use crate::win::cases::Gdi32Case;
use crate::win::error::WinError;
use sake_cpu::integer::saturating_usize_from_i128;
use crate::guest::Va;
use crate::end::End;
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::gdi32::{Hgdi, Object};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

mod elliptic;
mod roundinsets;
mod scanline;
pub(crate) use elliptic::rows as elliptic_rows;
pub(crate) use scanline::{Mode, combine_scanline, pair_sorted_crossings as pair_sorted_crossings_pub, polygon_rows_integer as polygon_rows_integer_pub, polygon_rows_scaled as polygon_rows_scaled_pub};
use scanline::polygon_rows;

/// 領域の関数。
pub static APIS: [Api; 14] = [
    api!(Gdi32, "CreateEllipticRgn", create_elliptic_rgn),
    api!(Gdi32, "CreateRectRgn", create_rect_rgn),
    api!(Gdi32, "CreateRoundRectRgn", create_round_rect_rgn),
    api!(Gdi32, "CreateRectRgnIndirect", create_rect_rgn_indirect),
    api!(Gdi32, "SetRectRgn", set_rect_rgn),
    api!(Gdi32, "CombineRgn", combine_rgn),
    api!(Gdi32, "PtInRegion", pt_in_region),
    api!(Gdi32, "RectInRegion", rect_in_region),
    api!(Gdi32, "OffsetRgn", offset_rgn),
    api!(Gdi32, "EqualRgn", equal_rgn),
    api!(Gdi32, "GetRegionData", get_region_data),
    api!(Gdi32, "GetRgnBox", get_rgn_box),
    api!(Gdi32, "CreatePolygonRgn", create_polygon_rgn),
    api!(Gdi32, "ExtCreateRegion", ext_create_region),
];

/// 領域の複雑さ: 空なら 1、1 つの矩形なら 2、他は 3。
pub(crate) const NULLREGION: u32 = 1;
pub(crate) const SIMPLEREGION: u32 = 2;
pub(crate) const COMPLEXREGION: u32 = 3;

/// 領域の複雑さ。
///
/// # 契約
/// - 後: 空なら NULLREGION、1 つの矩形なら SIMPLEREGION、他は COMPLEXREGION
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Region) -> u32)]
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
/// - 後: i32 の範囲に潰した値
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> i32)]
fn clamp32(v: i64) -> i32 {
    i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// 領域のオブジェクトを登録する。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 領域を登録してハンドルを返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Region) -> Result<u32, End>)]
pub(crate) fn insert_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, region: Region) -> Result<u32, End> {
    Ok(ctx.dll_mut().insert(Object::Region(region)).ok_or(unsupported(api, Gdi32Case::HandlesExhausted))?.0)
}

/// 楕円の領域を作る。
///
/// 矩形で領域を張り替える — 実機は領域のハンドルなら中身を矩形に置き換える (rgprobe)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 領域のハンドルなら中身を矩形にして 1。NULL や領域でないハンドルなら 0。対角の二点の順は任意
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, l, t, r, b): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let area = ordered_box([l, t, r, b].map(u32::cast_signed));
    match ctx.dll_mut().get_mut(Hgdi(rgn)) {
        Some(Object::Region(region)) => {
            *region = Region::rect(area);
            Ok(Reply::Return(1))
        }
        _ => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 楕円の領域を作ってハンドルを返す。幅か高さが 0 なら空の領域 (ハンドルはできる)。幅と高さが 1 から 16 なら実機で測った行ごとの区間 @test(sake::guests gdiellrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_elliptic_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (u32, u32, u32, u32)) -> Result<Reply, End> {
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
        let handle = insert_region(ctx, "CreateEllipticRgn", Region::of_sorted(areas))?;
        return Ok(Reply::Return(handle));
    }
    let handle = insert_region(ctx, "CreateEllipticRgn", Region::of_sorted(elliptic_bands(width, height, left, top)))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 角の丸い矩形の領域を作ってハンドルを返す。領域は右と下が 1 画素内側。角の走査は
///   大きい箱で測った表 (roundinsets) で、表に無い大きさは楕円の走査で近似する。
///   小さい箱での幅依存と角の縮小は未測定
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_round_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b, cw, ch): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let area = ordered_box([l, t, r, b].map(u32::cast_signed));
    let width = area.right.saturating_sub(area.left);
    let height = area.bottom.saturating_sub(area.top);
    // 角が 1 以下ならただの矩形 (右と下は 1 内側 — rgprobe3 の c0,0 と c1,1)。
    let (cw, ch) = (i64::from(cw.cast_signed()).abs(), i64::from(ch.cast_signed()).abs());
    if cw <= 1 || ch <= 1 || width <= 1 || height <= 1 {
        let plain = Area { left: area.left, top: area.top, right: area.right.wrapping_sub(1), bottom: area.bottom.wrapping_sub(1) };
        let handle = insert_region(ctx, "CreateRoundRectRgn", Region::rect(plain))?;
        return Ok(Reply::Return(handle));
    }
    // 角が両方の次元で箱以上なら、領域は箱の楕円そのもの (rgprobe27 — c20x18・c30x25 とも
    // ellipse 20x18 と一致した)。
    if cw >= width && ch >= height {
        let handle = insert_region(ctx, "CreateRoundRectRgn", Region::of_sorted(elliptic_bands(width, height, area.left, area.top)))?;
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
    let handle = insert_region(ctx, "CreateRoundRectRgn", Region::of_sorted(merge_rows(scans)))?;
    Ok(Reply::Return(handle))
}

/// 楕円の走査の行を箱 (left, top) に置いて矩形の帯にする (接した行は縦に繋げる)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 幅 `width`・高さ `height` の楕円の走査の行の帯 (空の行は無い)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn(i64, i64, i64, i64) -> Vec<Area>)]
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
/// - 拒む: 失敗しない
/// - 後: 空でない走査の帯 (接した同じ幅の行は一つの矩形)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn<S>(S) -> Vec<Area>)]
fn merge_rows<S: Iterator<Item = Area>>(scans: S) -> Vec<Area> {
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

/// 領域の対角の二点はどの順でもよい (kikizake region の combine 系列)。
///
/// # 契約
/// - 後: 各軸の小さい方が左上、大きい方が右下
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 4]) -> Area)]
pub(super) fn ordered_box(points: [i32; 4]) -> Area {
    let [x, y, u, v] = points.map(i64::from);
    Area { left: x.min(u), top: y.min(v), right: x.max(u), bottom: y.max(v) }
}

/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。対角の二点の順は任意。幅か高さが 0 なら空の領域 (ハンドルはできる)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let area = ordered_box([l, t, r, b].map(u32::cast_signed));
    let handle = insert_region(ctx, "CreateRectRgn", Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。読めない矩形 (NULL・野性・縁のどれでも) は
///   access violation — 語は +0xc から読む (membad プローブの crri の null・in_one・edge)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_rect_rgn_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (rect,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "CreateRectRgnIndirect";
    let [l, t, r, b] = match crate::win::api::read_rect_bottom_first(ctx.core().process, ctx.env(), at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let area = ordered_box([l, t, r, b]);
    let handle = insert_region(ctx, API, Region::rect(area))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 2 つの領域をモードで組み合わせて dst に入れ、結果の複雑さを返す。COPY は第二の入力を見ない。必要なハンドルが NULL か知らないモードなら 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn combine_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dst, a, b, mode): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CombineRgn";
    let Some(mode) = Mode::of(mode) else { return Ok(Reply::Return(0)) };
    if dst == 0 || a == 0 || (mode != Mode::Copy && b == 0) {
        return Ok(Reply::Return(0));
    }
    let ra = ctx.dll().region(Hgdi(a)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let combined = if mode == Mode::Copy {
        ra.clone()
    } else {
        let rb = ctx.dll().region(Hgdi(b)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
        combine_scanline(ra.areas(), rb.areas(), mode)
    };
    let complexity = complexity(&combined);
    match ctx.dll_mut().get_mut(Hgdi(dst)) {
        Some(Object::Region(region)) => *region = combined,
        _ => return Err(unsupported(API, Gdi32Case::NotRegion)),
    }
    Ok(Reply::Return(complexity))
}

/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 点が領域に入るか (左と上は含み右と下は含まない)。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn pt_in_region(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn)).ok_or(unsupported("PtInRegion", Gdi32Case::NotRegion))?;
    let inside = region.contains(i64::from(x.cast_signed()), i64::from(y.cast_signed()));
    Ok(Reply::Return(u32::from(inside)))
}

/// # 契約
/// - 拒む: 領域でないハンドル、読めない RECT なら `End`
/// - 後: 矩形が領域と少しでも重なれば 1。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn rect_in_region(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, rect): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "RectInRegion";
    if rgn == 0 || rect == 0 {
        return Ok(Reply::Return(0));
    }
    let (gdi, core, env) = ctx.parts();
    let region = gdi.region(Hgdi(rgn)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let area = match read_rect_16(core.process, env, at, rect)? {
        Ok(words) => ordered_box(words),
        Err(_) => return Err(unsupported(API, Gdi32Case::UnreadableRect)),
    };
    Ok(Reply::Return(u32::from(region.overlaps_rect(area))))
}

/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 領域をずらして複雑さを返す。NULL なら 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn offset_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, dx, dy): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OffsetRgn";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let (dx, dy) = (i64::from(dx.cast_signed()), i64::from(dy.cast_signed()));
    match ctx.dll_mut().get_mut(Hgdi(rgn)) {
        Some(Object::Region(region)) => {
            *region = region.offset(dx, dy);
            Ok(Reply::Return(complexity(region)))
        }
        _ => Err(unsupported(API, Gdi32Case::NotRegion)),
    }
}

/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 2 つの領域が同じ点を持てば 1。NULL なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn equal_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (a, b): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "EqualRgn";
    if a == 0 || b == 0 {
        return Ok(Reply::Return(0));
    }
    let ra = ctx.dll().region(Hgdi(a)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    let rb = ctx.dll().region(Hgdi(b)).ok_or(unsupported(API, Gdi32Case::NotRegion))?;
    // 領域は常に正規の形で持つので、並びの比較で点の一致になる。
    Ok(Reply::Return(u32::from(ra == rb)))
}

/// RGNDATAHEADER の大きさ。
const RGNDATA_HEADER: u32 = 32;

/// # 契約
/// - 拒む: 領域でないハンドル、足りない大きさ、書けない出力先なら `End`
/// - 後: 0 か NULL なら必要な大きさ。他は RGNDATAHEADER と矩形の並びを書いて書いた大きさ。NULL の領域なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_region_data(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, count, data): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetRegionData";
    if rgn == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn)).ok_or(unsupported(API, Gdi32Case::NotRegion))?.clone();
    let rects = u32::try_from(region.areas().len()).unwrap_or(u32::MAX);
    let size = RGNDATA_HEADER.saturating_add(rects.saturating_mul(16));
    if count == 0 || data == 0 {
        return Ok(Reply::Return(size));
    }
    if count < size {
        return Err(unsupported(API, Gdi32Case::SizeTooSmall));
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
    if ctx.write_or_raise(Va::new(data), &bytes)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: 領域でないハンドル、書けない RECT なら `End`
/// - 後: 囲む矩形を書いて複雑さを返す。空なら 0 を書いて NULLREGION。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_rgn_box(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetRgnBox";
    if rgn == 0 || rect == 0 {
        return Ok(Reply::Return(0));
    }
    let region = ctx.dll().region(Hgdi(rgn)).ok_or(unsupported(API, Gdi32Case::NotRegion))?.clone();
    let bound = region.bounds().unwrap_or(Area { left: 0, top: 0, right: 0, bottom: 0 });
    let mut bytes = Vec::with_capacity(16);
    for word in [bound.left, bound.top, bound.right, bound.bottom] {
        bytes.extend_from_slice(&clamp32(word).to_le_bytes());
    }
    if ctx.write_or_raise(Va::new(rect), &bytes)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableRect));
    }
    Ok(Reply::Return(complexity(&region)))
}

/// # 契約
/// - 拒む: ハンドルの番号が尽きたら `End`
/// - 後: 多角形の領域を作ってハンドルを返す。整数の x で両端を含まない走査。NULL や頂数が 2 より小さいか知らない形なら 0。
///   読めない点はエラーを変えずに 0 (membad プローブの poly.in_* と同じ族 — guest/gdibadptr.golden の cprgn)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_polygon_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (points, count, mode): (u32, u32, u32)) -> Result<Reply, End> {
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
        // 実機は読めない点をエラーを変えずに 0 とする (Polygon と同じ族 — membad プローブの poly.in_*)。
        let Ok(bytes) = ctx.read_or_raise::<[u8; 8]>(Va::new(addr))? else { return Ok(Reply::Return(0)) };
        verts.push((i64::from(crate::win::api::le_i32_at(&bytes, 0)), i64::from(crate::win::api::le_i32_at(&bytes, 1))));
    }
    let region = Region::of_sorted(polygon_rows(&verts, winding));
    let handle = insert_region(ctx, API, region)?;
    Ok(Reply::Return(handle))
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りなければ失敗、
/// 0 や NULL なら NULL。xform は単位行列なら通る。0・NULL・数の足りない呼び出しは
/// ERROR_INVALID_PARAMETER (87) で 0 (guest/gdiclip.golden の err 系列、membad プローブの extcr 系列)。
///
/// # 契約
/// - 拒む: 読めないデータ、単位行列でない xform、ハンドルの番号が尽きたら `End`
/// - 後: データの矩形の領域を作ってハンドルを返す。0 や NULL、数の足りないデータなら ERROR_INVALID_PARAMETER で 0 @test(sake::guests gdiclip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn ext_create_region(ctx: &mut Ctx<'_, '_, Gdi>, (xform, count, data): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ExtCreateRegion";
    if data == 0 || count == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if count < 32 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if xform != 0 {
        // 単位行列 (eM11=eM22=1.0f、他は 0) だけ通す。
        
        let Ok(bytes) = ctx.read_or_raise::<[u8; 24]>(Va::new(xform))? else { return Err(unsupported(API, Gdi32Case::UnreadableXform)) };
        let f32at = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(f32::from_le_bytes);
        let identity = f32at(0) == Some(1.0) && f32at(3) == Some(1.0) && f32at(1) == Some(0.0) && f32at(2) == Some(0.0) && f32at(4) == Some(0.0) && f32at(5) == Some(0.0);
        if !identity {
            return Err(unsupported(API, Gdi32Case::NonIdentityXform));
        }
    }
    
    // 実機は読めないデータを access violation とし (membad プローブの extrgn.wild/edge)、
    // 語は +8 (nCount) から読む — wild なら +8・縁またぎなら +8 の語の届く不通のバイトで落ちる。
    if let Err(reply) = ctx.read_or_raise::<[u8; 4]>(Va::new(data.wrapping_add(8)))? {
        return Ok(reply);
    }
    let header = match ctx.read_or_raise::<[u8; 32]>(Va::new(data))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let dword = |bytes: &[u8], i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes);
    let nrects = dword(&header, 2);
    let need = 32u32.saturating_add(nrects.saturating_mul(16));
    if count < need {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let mut rows = Vec::new();
    let mut i = 0u32;
    while i < nrects {
        let addr = data.wrapping_add(32).wrapping_add(i.wrapping_mul(16));
        let [left, top, right, bottom] = match read_rect_16(ctx.core().process, ctx.env(), at, addr)? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        if right > left && bottom > top {
            rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(ctx, API, region)?;
    Ok(Reply::Return(handle))
}
