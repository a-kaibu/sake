//! GDI の領域のオブジェクトとその演算 (guest/gdirgn.golden で測った規則)。
//!
//! 領域は走査線の分解で正規に持つ: 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を
//! 重なりも接しも無いように併合し、同じ区間の並びが続く帯は縦に繋げる。矩形は上から下へ、同じ上なら
//! 左から右へ並ぶ。GetRegionData の並びがこの正規の形。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::gdi32::{Hgdi, Object};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

mod elliptic;
mod scanline;
pub(crate) use elliptic::rows as elliptic_rows;
pub(crate) use scanline::{Mode, combine_scanline};
use scanline::polygon_rows;

/// 領域の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "CreateEllipticRgn", create_elliptic_rgn),
    api!(Gdi32, "CreateRectRgn", create_rect_rgn),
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
fn clamp32(v: i64) -> i32 {
    i32::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// 領域のオブジェクトを登録する。
///
/// # 契約
/// - 拒む: なし
/// - 後: 領域を登録してハンドルを返す。ハンドルの番号が尽きれば 0 (実機は尽きても音もなく NULL を返す — 10 億個の先)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn insert_region(ctx: &mut Ctx<'_, '_, Gdi>, region: Region) -> u32 {
    ctx.dll_mut().insert(Object::Region(region)).map_or(0, |handle| handle.0)
}

/// 楕円の領域を作る。
///
/// # 契約
/// - 拒む: なし
/// - 後: 楕円の領域を作ってハンドルを返す (尽きれば 0)。幅か高さが 0 なら空の領域 (ハンドルはできる)。幅と高さが 1 から 16 なら実機で測った行ごとの区間 @test(sake::guests gdiellrgn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn create_elliptic_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let Area { left, top, right, bottom } = ordered_box([l, t, r, b].map(u32::cast_signed));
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
    let handle = insert_region(ctx, Region::of_sorted(areas));
    Ok(Reply::Return(handle))
}

/// 領域の対角の二点はどの順でもよい (kikizake region の combine 系列)。
///
/// # 契約
/// - 後: 各軸の小さい方が左上、大きい方が右下
/// - 変える: なし
pub(super) fn ordered_box(points: [i32; 4]) -> Area {
    let [x, y, u, v] = points.map(i64::from);
    Area { left: x.min(u), top: y.min(v), right: x.max(u), bottom: y.max(v) }
}

/// # 契約
/// - 拒む: なし
/// - 後: 矩形の領域を作ってハンドルを返す (尽きれば 0)。対角の二点の順は任意。幅か高さが 0 なら空の領域 (ハンドルはできる)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn create_rect_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (l, t, r, b): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let area = ordered_box([l, t, r, b].map(u32::cast_signed));
    let handle = insert_region(ctx, Region::rect(area));
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 矩形の領域を作ってハンドルを返す (尽きれば 0)。読めない RECT は access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
fn create_rect_rgn_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (rect,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    // 実機は矩形を検証しない — NULL・野性・縁のどれでも access violation (membad プローブの crri.*)。
    // 語は +0xc から読む (crri.null/in_one/edge の違反の番地)。
    let [l, t, r, b] = match crate::win::api::read_rect_bottom_first(ctx.core().process, ctx.env(), at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let area = ordered_box([l, t, r, b]);
    let handle = insert_region(ctx, Region::rect(area));
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: 領域でないハンドルなら `End`
/// - 後: 2 つの領域をモードで組み合わせて dst に入れ、結果の複雑さを返す。COPY は第二の入力を見ない。必要なハンドルが NULL か知らないモードなら 0
/// - 変える: ctx
/// - 失敗: 何も変えない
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
fn get_region_data(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, count, data): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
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
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(data), &bytes).or_raise(at)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: 領域でないハンドル、書けない RECT なら `End`
/// - 後: 囲む矩形を書いて複雑さを返す。空なら 0 を書いて NULLREGION。NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_rgn_box(ctx: &mut Ctx<'_, '_, Gdi>, (rgn, rect): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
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
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_raise(at)?.is_err() {
        return Err(unsupported(API, Gdi32Case::UnwritableRect));
    }
    Ok(Reply::Return(complexity(&region)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 多角形の領域を作ってハンドルを返す (尽きれば 0)。読めない点は 0。整数の x で両端を含まない走査。NULL や頂数が 2 より小さいか知らない形なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
fn create_polygon_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (points, count, mode): (u32, u32, u32)) -> Result<Reply, End> {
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
        // 実機は読めない点を SEH に守られて graceful に 0 とする (このマシンで測定 — 最後のエラーは変わらない)。
        let Some(bytes) = abi::read_value::<[u8; 8]>(ctx.core().process, ctx.env(), Va::new(addr)).or_none()? else { return Ok(Reply::Return(0)) };
        verts.push((i64::from(crate::win::api::le_i32_at(&bytes, 0)), i64::from(crate::win::api::le_i32_at(&bytes, 1))));
    }
    let region = Region::of_sorted(polygon_rows(&verts, winding));
    let handle = insert_region(ctx, region);
    Ok(Reply::Return(handle))
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 浮動小数点を半は上への最近接の整数にする (floor(v + 0.5) — kikizake xform worldorg-0:
/// 12.5 は 13 で -6.5 は -6)。`as` を使わずにビットの分解で求める — 桁落ちする分は床への
/// 切り捨て (負でも床は二の補数のシフトと同じ)。値が i64 に入らなければ飽和する。
///
/// # 契約
/// - 後: floor(v + 0.5)。NaN・無限なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
fn round_half_up(v: f64) -> i64 {
    let shifted = v + 0.5;
    if !shifted.is_finite() {
        return 0;
    }
    let bits = shifted.to_bits();
    let sign = bits >> 63;
    // exp は 11 ビット (0 から 2047) — i128 は全部の u64 をそのまま持つので変換は失敗しない。
    let exp = (bits >> 52) & 0x7ff;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if exp == 0 {
        // 非正規か 0 — 絶対値は 1 より小さい。床は 0 か -1。
        return if sign == 0 || shifted == 0.0 { 0 } else { -1 };
    }
    // 値 = 毛髪x2^(exp-1075)、毛髪 = 2^52 + frac (正規)。
    let mantissa = i128::from((1u64 << 52) | frac);
    let power = i128::from(exp) - 1075;
    // 大きすぎれば飽和 (2^63 なら符号の桁まで毛髪が届く)。
    if power >= 11 {
        return if sign == 0 { i64::MAX } else { i64::MIN };
    }
    let magnitude = if power >= 0 {
        // power は 0 から 10 — 桁あふれしない。
        mantissa << power
    } else {
        // 右へ落とす — 二の補数の負への床は、毛髪の絶対値を落としてから負にすると天井になる。
        // 床が要るので、負なら落ちる分があれば 1 多く引く。
        let drop = -power;
        if drop >= 64 {
            return if sign == 0 { 0 } else { -1 };
        }
        let dropped = mantissa & ((1i128 << drop) - 1);
        let mut mag = mantissa >> drop;
        if sign != 0 && dropped != 0 {
            mag += 1;
        }
        mag
    };
    let signed = if sign == 0 { magnitude } else { -magnitude };
    // power は 11 未満なので毛髪 (53 ビット) は 63 ビットに届かないが、型は飽和で落とす。
    match i64::try_from(signed) {
        Ok(v) => v,
        Err(_) => {
            if sign == 0 { i64::MAX } else { i64::MIN }
        }
    }
}

/// xform を矩形の四つの角に掛けて写した領域の行。
///
/// 実機 (main の専用プローブで測定): 軸に平行な変換では角の座標を浮動小数点で変換し、半は上への
/// 最近接に丸める (16.5→17・12.25→12)。丸めた四つの角が軸に平行な矩形を成せば (x と y が
/// それぞれ 2 値だけ) その矩形 — 平行移動・拡大縮小・反転・90 度ちょうどの回転。
/// 斜めの回転やせん断では変換した四角形を画素の走査で階段状の領域にするが、その走査の規則は
/// 1/16 の精度の走査線の基盤が要る — ここでは軸に平行な変換だけを写す。
///
/// # 契約
/// - 拒む: 角が軸に平行な矩形を成さない (斜めの回転・せん断) なら `None`
/// - 後: 丸めた矩形の行 (一つ。潰れていても返す — 空への落としは呼び手)
/// - 変える: なし
/// - 失敗: 何も変えない
fn transform_rect(m: [f32; 6], left: i32, top: i32, right: i32, bottom: i32) -> Option<Area> {
    let widen = f64::from;
    let point = |x: i32, y: i32| -> (f64, f64) {
        let (xf, yf) = (f64::from(x), f64::from(y));
        (xf * widen(m[0]) + yf * widen(m[2]) + widen(m[4]), xf * widen(m[1]) + yf * widen(m[3]) + widen(m[5]))
    };
    let floats = [point(left, top), point(right, top), point(right, bottom), point(left, bottom)];
    let corners: Vec<(i64, i64)> = floats.iter().map(|c| (round_half_up(c.0), round_half_up(c.1))).collect();
    let xmin = corners.iter().map(|c| c.0).min().unwrap_or(0);
    let xmax = corners.iter().map(|c| c.0).max().unwrap_or(0);
    let ymin = corners.iter().map(|c| c.1).min().unwrap_or(0);
    let ymax = corners.iter().map(|c| c.1).max().unwrap_or(0);
    let aligned = corners.iter().all(|c| (c.0 == xmin || c.0 == xmax) && (c.1 == ymin || c.1 == ymax));
    if aligned {
        Some(Area { left: xmin, top: ymin, right: xmax, bottom: ymax })
    } else {
        None
    }
}

/// gdi32 の ExtCreateRegion: RGNDATA のバイト列から領域を作る。
///
/// 実機で測った規則 (guest/gdiclip.golden): ヘッダ (32 バイト) と矩形の並びを読む。数が足りなければ失敗、
/// 0 や NULL なら NULL。xform は矩形の角に掛ける — 軸に平行なら丸めた矩形 (main の専用プローブ)。
/// 斜めの回転やせん断は画素の走査の規則で、走査線の基盤が要るので Unsupported に残す。
///
/// # 契約
/// - 拒む: 読めないデータ、軸に平行でない xform なら `End`
/// - 後: データの矩形の領域を作ってハンドルを返す (尽きれば 0)。0 や NULL、数の足りないデータなら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
fn ext_create_region(ctx: &mut Ctx<'_, '_, Gdi>, (xform, count, data): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ExtCreateRegion";
    if data == 0 || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count < 32 {
        return Ok(Reply::Return(0));
    }
    // xform は読んで各矩形の角に掛ける — 実機 (main の専用プローブで測定) は角の座標を浮動小数点で
    // 変換して半は上へ丸め、結果が軸に平行な矩形ならその矩形の領域を返す (平行移動・拡大縮小・
    // 反転・90 度ちょうどの回転)。斜めの回転やせん断は画素の走査の規則で、走査線の基盤が要るので
    // Unsupported に残す。
    let matrix = if xform != 0 {
        let Ok(bytes) = abi::read_value::<[u8; 24]>(ctx.core().process, ctx.env(), Va::new(xform)).or_raise(at)? else { return Err(unsupported(API, Gdi32Case::UnreadableXform)) };
        let f32at = |i: usize| bytes.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)).and_then(|part| part.try_into().ok()).map(f32::from_le_bytes).unwrap_or(0.0);
        Some([f32at(0), f32at(1), f32at(2), f32at(3), f32at(4), f32at(5)])
    } else {
        None
    };
    
    // 実機は語を +8 (nCount) から読む (membad プローブの extrgn.wild/edge — wild なら +8、
    // 縁またぎなら +8 の語の届く不通のバイトで落ちる)。先に触れて違反の場所を揃える。
    if let Err(reply) = abi::read_value::<[u8; 4]>(ctx.core().process, ctx.env(), Va::new(data.wrapping_add(8))).or_raise(at)? {
        return Ok(reply);
    }
    let Ok(header) = abi::read_value::<[u8; 32]>(ctx.core().process, ctx.env(), Va::new(data)).or_raise(at)? else { return Err(unsupported(API, Gdi32Case::UnreadableData)) };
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
        match matrix {
            None => {
                if right > left && bottom > top {
                    rows.push(Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) });
                }
            }
            Some(m) => {
                let Some(area) = transform_rect(m, left, top, right, bottom) else { return Err(unsupported(API, Gdi32Case::NonAxisAlignedXform)) };
                // 零の行列などで潰れた矩形は領域に入らない (実機は零の行列で 0 個の矩形)。
                if area.right > area.left && area.bottom > area.top {
                    rows.push(area);
                }
            }
        }
        i = i.saturating_add(1);
    }
    let region = combine_scanline(&rows, &[], Mode::Or);
    let handle = insert_region(ctx, region);
    Ok(Reply::Return(handle))
}
