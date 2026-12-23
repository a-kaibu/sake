//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域は走査線の分解で正規に持つ: 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を
//! 重なりも接しも無いように併合し、同じ区間の並びが続く帯は縦に繋げる。矩形は上から下へ、同じ上なら
//! 左から右へ並ぶ。GetRegionData の並びがこの正規の形。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::end::End;
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::gdi32::{Hgdi, Object};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

mod elliptic;
mod scanline;
pub(crate) use self::elliptic::{rounded_rows, rows as elliptic_rows};
pub(crate) use self::scanline::{Mode, combine_scanline};
use self::scanline::polygon_rows;

/// 領域の関数。
pub static APIS: [Api; 13] = [
    api!(Gdi32, "CreateEllipticRgn", create_elliptic_rgn),
    api!(Gdi32, "CreateRectRgn", create_rect_rgn),
    api!(Gdi32, "CreateRoundRectRgn", create_round_rect_rgn),
    api!(Gdi32, "CreateRectRgnIndirect", create_rect_rgn_indirect),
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
fn insert_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, region: Region) -> Result<u32, End> {
    Ok(ctx.dll_mut().insert(Object::Region(region)).ok_or(unsupported(api, Gdi32Case::HandlesExhausted))?.0)
}

/// 行ごとの区間 `rows` を (`dx`, `dy`) ずらした領域。
///
/// # 契約
/// - 後: 全ての区間の点をずらした、正規の並びの領域 @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ずれはどの値でも
#[flux_rs::spec(fn(&[(i64, Vec<(i64, i64)>)], i64, i64) -> Region)]
fn region_of_rows(rows: &[(i64, Vec<(i64, i64)>)], dx: i64, dy: i64) -> Region {
    let mut areas = Vec::new();
    for (row, spans) in rows {
        let top = dy.saturating_add(*row);
        for (left, right) in spans {
            areas.push(Area { left: dx.saturating_add(*left), top, right: dx.saturating_add(*right), bottom: top.saturating_add(1) });
        }
    }
    combine_scanline(&areas, &[], Mode::Or)
}

/// 楕円の領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きるか、平坦化器の届かない大きさなら `End`
/// - 後: 楕円の領域 ([`elliptic::rows`]) を作ってハンドルを返す。幅か高さが 0 なら空の領域 (ハンドルはできる) @test(sake::guests gdiellrgn::the_default_host_matches_windows) @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_elliptic_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateEllipticRgn";
    let Area { left, top, right, bottom } = ordered_box([l, t, r, b].map(u32::cast_signed));
    let rows = elliptic::rows(API, right.saturating_sub(left), bottom.saturating_sub(top))?;
    let handle = insert_region(ctx, API, region_of_rows(&rows, left, top))?;
    Ok(Reply::Return(handle))
}

/// 丸い角の矩形の領域を作る。
///
/// # 契約
/// - 拒む: ハンドルの番号が尽きるか、平坦化器の届かない大きさなら `End`
/// - 後: 角の楕円の幅が `width`、高さが `height` の丸い角の矩形の領域 ([`rounded_rows`]) を作ってハンドルを返す。矩形の対角と直径の符号はどちらでもよい。最後のエラーは変えない @test(sake::guests roundrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_round_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b, width, height): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateRoundRectRgn";
    let Area { left, top, right, bottom } = ordered_box([l, t, r, b].map(u32::cast_signed));
    let rows = rounded_rows(API, [left, top, right, bottom], (width.cast_signed(), height.cast_signed()))?;
    let handle = insert_region(ctx, API, region_of_rows(&rows, 0, 0))?;
    Ok(Reply::Return(handle))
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
/// - 拒む: 読めない RECT、ハンドルの番号が尽きたら `End`
/// - 後: 矩形の領域を作ってハンドルを返す。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_rect_rgn_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (rect,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "CreateRectRgnIndirect";
    if rect == 0 {
        return Ok(Reply::Return(0));
    }
    let Ok([l, t, r, b]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, Gdi32Case::UnreadableRect)) };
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
/// - 拒む: 読めない点、ハンドルの番号が尽きたら `End`
/// - 後: 多角形の領域を作ってハンドルを返す。整数の x で両端を含まない走査。NULL や頂数が 2 より小さいか知らない形なら 0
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
        let Ok(bytes) = ctx.read_or_raise::<[u8; 8]>(Va::new(addr))? else { return Err(unsupported(API, Gdi32Case::UnreadablePoint)) };
        verts.push((i64::from(crate::win::api::le_i32_at(&bytes, 0)), i64::from(crate::win::api::le_i32_at(&bytes, 1))));
    }
    let region = Region::of_sorted(polygon_rows(&verts, winding));
    let handle = insert_region(ctx, API, region)?;
    Ok(Reply::Return(handle))
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りなければ失敗、
/// 0 や NULL なら NULL。xform は単位行列なら通る。
///
/// # 契約
/// - 拒む: 読めないデータ、単位行列でない xform、ハンドルの番号が尽きたら `End`
/// - 後: データの矩形の領域を作ってハンドルを返す。0 や NULL、数の足りないデータなら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn ext_create_region(ctx: &mut Ctx<'_, '_, Gdi>, (xform, count, data): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ExtCreateRegion";
    if data == 0 || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count < 32 {
        return Ok(Reply::Return(0));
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
    
    let Ok(header) = ctx.read_or_raise::<[u8; 32]>(Va::new(data))? else { return Err(unsupported(API, Gdi32Case::UnreadableData)) };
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
        let Ok([left, top, right, bottom]) = read_rect_16(ctx.core().process, ctx.env(), at, addr)? else { return Err(unsupported(API, Gdi32Case::UnreadableRectangle)) };
        if right > left && bottom > top {
            rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(ctx, API, region)?;
    Ok(Reply::Return(handle))
}
