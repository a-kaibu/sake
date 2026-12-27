//! 転送: PatBlt・BitBlt・MaskBlt・PlgBlt・GradientFill・StretchBlt。メモリの DIB からの転送は [`super::dib_blit`]。
use sake_num::{Absent, OrAbsent};
use super::texts;
use sake_raster::geom::{Point, Size};
use sake::guest::Va;
use sake::win::args::{Coord, DataLength, Extent, Hbitmap, Hdc, Number, RasterOp};
use sake::win::division::floor_div;

use crate::cases::Gdi32Case;
use sake_raster::gdi::colormap::Colormap;
use sake_raster::gdi::gradient::{self, Corner, Dither, Ink, Ramp, Shade, Span};
use crate::mapping::Shift;
use crate::surface::{Operands, Region};
use super::pixel::{Mix, Placing, mix_of};
use super::rows::{Rows, replace};
use sake_raster::gdi::halftone;
use super::*;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;

/// 論理の矩形を選んだブラシと ROP で塗って TRUE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Reply, End>)]
pub(crate) fn pat_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, rop): (Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Reply, End> {
    const API: &str = "PatBlt";
    let code = rop_code(rop.0);
    if uses_source(code) {
        return Err(unsupported(API, Gdi32Case::RopWithSource));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let covered = patch(&target, crate::mapping::bits(ctx), Point { x: x.0, y: y.0 }, Size { width: width.0, height: height.0 });
    fill_region(ctx, API, &target, &covered, selected_brush(ctx, &target.dc)?, code)?;
    Ok(Reply::Return(TRUE))
}

/// ブリット系の転送の入り口で作るもの: 転送先と転送元の面、矩形、ずらし、パターン。
pub(super) struct BlitInput {
    pub(super) target: Target,
    pub(super) area: Area,
    pub(super) source: Target,
    pub(super) shift: (i64, i64),
    /// 白黒と色の組。
    pub(super) mix: Mix,
    pub(super) pat: Option<Pattern>,
}

/// ブリット系の転送の入り口の処理: 面と矩形とパターンを作り、白黒と色の組を決める。
pub(super) fn blit_input(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, args: [u32; 8], use_pattern: bool) -> Result<BlitInput, End> {
    let [dc, x, y, width, height, source_dc, source_x, source_y] = args;
    let target = draw_target(ctx, api, dc)?;
    let area = area(api, &target.dc, x, y, width, height)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let source = target_of_source(ctx, api, source_dc)?;
    let mix = mix_of(ctx.dll(), api, &source, &target)?;
    // 負の幅・高さは転送元の矩形も同じだけ動かすので、画素のずれは二つの点の差のまま (guest/patworld.golden)。
    let Point { x: left, y: top } = target.dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    let Point { x: sx, y: sy } = source.dc.shift(api)?.point(source_x.cast_signed(), source_y.cast_signed());
    let shift = (sx.saturating_sub(left), sy.saturating_sub(top));
    let pat = if use_pattern { pattern(ctx.dll(), api, brush, &target)? } else { Some(Pattern::Solid(0)) };
    Ok(BlitInput { target, area, source, shift, mix, pat })
}

/// 転送先の矩形 `area` のうち、`shift` だけずらした画素が転送元の範囲 `bounds` の中にある部分 (Windows 実機
/// guest/bltedge.golden: 転送元のビットマップの外に当たる転送先の画素は、ROP によらず変わらない)。
///
/// # 契約
/// - 後: `area` の点で、`shift` だけずらした点が `bounds` にある点の矩形。無ければ空 @kani(gdi_blit_within_source) @test(sake::guests bltedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (あふれは端の値で止める)
#[must_use]
pub(super) fn within_source(area: Area, bounds: Area, (dx, dy): (i64, i64)) -> Area {
    area.intersect(bounds.shift(Point { x: dx.saturating_neg(), y: dy.saturating_neg() }))
}

/// # 契約
/// - 拒む: DC でない、負の大きさ、転送元を使う ROP で NULL か DC でない転送元、`source_pixels`・`pattern` の拒むもの、帯を読み書きできなければ `End`
/// - 後: 転送元を使わない ROP なら `fill` と同じ。使うなら、clip と重なる矩形ごとに転送元の画素を転送先の形式にして全て読み、ROP (パターン、転送元、転送先) の値で書いて TRUE。転送元のビットマップの外に写る画素は描かない ([`within_source`])。転送元の DC が既定の 1x1 のビットマップのままなら何も描かずに TRUE @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送元を読むために借りるか、前の矩形を書いた後で止まる
/// - 順序: 転送元の全ての部分を読んでから、転送先の各部分を書く (同じ面で重なっても読んだ値を使う)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, RasterOp)) -> Result<Reply, End>)]
pub(crate) fn bit_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, RasterOp)) -> Result<Reply, End> {
    const API: &str = "BitBlt";
    if uses_source(rop_code(rop.0)) && selects_default_bitmap(ctx.dll(), source_dc.0) {
        draw_target(ctx, API, dc.0)?;
        return Ok(Reply::Return(TRUE));
    }
    let Some((code, input)) = blit_entry(ctx, API, rop.0, [dc.0, x.0.cast_unsigned(), y.0.cast_unsigned(), width.0.cast_unsigned(), height.0.cast_unsigned(), source_dc.0, source_x.0.cast_unsigned(), source_y.0.cast_unsigned()])? else {
        return Ok(Reply::Return(TRUE));
    };
    // 中空のブラシでパターンを使う ROP は何も描かずに成功する (Windows 実機 guest/hollowfill.golden)。
    if let Some(pat) = &input.pat {
        // 裏の画面に描いた文字は、写した先でも読める。
        let moved = if code == SRCCOPY { texts::carried(ctx, API, &input.source, (&input.target, input.area), input.shift)? } else { Vec::new() };
        blit(ctx, API, &input.target, input.area, (&input.source.pixels, input.mix, input.shift), (code, pat))?;
        texts::carry(ctx, API, &input.target, moved)?;
    }
    Ok(Reply::Return(TRUE))
}

/// BitBlt 系の入り口: ROP の番号を読み、入力を用意し、転送元を使わない番号なら塗りつぶす。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, [u32; 8]) -> Result<Option<(u8, BlitInput)>, End>)]
pub(super) fn blit_entry(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rop: u32, args: [u32; 8]) -> Result<Option<(u8, BlitInput)>, End> {
    let code = rop_code(rop);
    let input = blit_input(ctx, api, args, uses_pattern(code))?;
    if !uses_source(code) {
        let brush = selected_brush(ctx, &input.target.dc)?;
        // 転送元を使わない転送は、PatBlt と同じ画素を塗る。
        let [_, x, y, width, height, ..] = args.map(u32::cast_signed);
        let covered = patch(&input.target, crate::mapping::bits(ctx), Point { x, y }, Size { width, height });
        fill_region(ctx, api, &input.target, &covered, brush, code)?;
        return Ok(None);
    }
    Ok(Some((code, input)))
}

/// 転送の矩形の並びごとに、転送元の画素を全て読んだ並び (書くのは呼び出し側)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, (&Pixels, Mix, (i64, i64))) -> Result<Vec<(Area, Vec<u32>)>, End>)]
pub(super) fn read_blit_parts(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, (source, mix, (dx, dy)): (&Pixels, Mix, (i64, i64))) -> Result<Vec<(Area, Vec<u32>)>, End> {
    let mut parts = Vec::new();
    for part in target.clip.intersect(area).areas() {
        let from = part.shift(Point { x: dx, y: dy });
        if from.intersect(source.layout().bounds()) != from {
            return Err(unsupported(api, Gdi32Case::BltOutsideSourceBitmap));
        }
        parts.push((*part, source_pixels(ctx, api, source, from, (&target.pixels, mix, Placing::Copied))?));
    }
    Ok(parts)
}

/// 転送元の画素を ROP で転送先の clip と重なる矩形へ写す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, (&Pixels, Mix, (i64, i64)), (u8, &Pattern)) -> Result<(), End>)]
pub(super) fn blit(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, (source, mix, (dx, dy)): (&Pixels, Mix, (i64, i64)), (code, pat): (u8, &Pattern)) -> Result<(), End> {
    // 転送元のビットマップの外に写る画素は描かない (guest/bmpmake.golden の copied)。
    let within = within_source(area, source.layout().bounds(), (dx, dy));
    let parts = read_blit_parts(ctx, api, target, within, (source, mix, (dx, dy)))?;
    for (part, pixels) in parts {
        if code == SRCCOPY {
            let width = usize::try_from(part.right.saturating_sub(part.left)).map_err(|_| state("転送元の画素の数"))?;
            replace(ctx, &target.pixels, part, &Rows::packed(&pixels, width))?;
            continue;
        }
        let mut next = pixels.into_iter();
        let pat = pat.laid(part, Reading::of_rop3(code))?;
        paint(ctx, &target.pixels, part, |x, y, old| Ok(rop3(code, Operands { pattern: pat.at(x, y), source: next.next().ok_or(state("転送元の画素の数"))?, destination: old })))?;
    }
    Ok(())
}

/// GDI の MaskBlt: マスクの画素ごとに 2 つの ROP のどちらかで写す。
///
/// 実機で測った規則 (guest/gdimask.golden):
/// - ROP4 の並び: 第 2 バイト (16–23 ビット) が前景、第 3 バイト (24–31 ビット) が背景の ROP3 の番号。
/// - マスクの白 (ビット 1) の画素は前景、他は背景の ROP で写す。位置は (mx+x, my+y) にずらす。マスクが NULL なら全ての画素が
///   前景 (guest/patshape.golden の others)。
/// - 幅か高さが 0 か負でも TRUE、DC が NULL なら FALSE、色のマスクなら FALSE。マスクが NULL でも TRUE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Hbitmap, Coord, Coord, RasterOp)) -> Result<Reply, End>)]
pub(crate) fn mask_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, mask, mx, my, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Hbitmap, Coord, Coord, RasterOp)) -> Result<Reply, End> {
    const API: &str = "MaskBlt";
    if width.0 <= 0 || height.0 <= 0 {
        return Ok(Reply::Return(TRUE));
    }
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [_, _, fore, back] = rop.0.to_le_bytes();
    let input = blit_input(ctx, API, [dc.0, x.0.cast_unsigned(), y.0.cast_unsigned(), width.0.cast_unsigned(), height.0.cast_unsigned(), source_dc.0, source_x.0.cast_unsigned(), source_y.0.cast_unsigned()], uses_pattern(fore) || uses_pattern(back))?;
    let target = input.target;
    let area = input.area;
    let source = input.source;
    let pat = input.pat.ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?;
    let shift = input.shift;
    // マスク: 白黒の装置のビットマップならその画素、他は FALSE (実機と同じ)。
    let mask_pixels = if mask.0 == 0 {
        None
    } else {
        match ctx.dll().bitmap(Hgdi(mask.0)) {
            Some(Bitmap::Device(device)) if matches!(device.format, Format::Mono) => Some(device.clone()),
            Some(Bitmap::Device(_) | Bitmap::Dib(_) | Bitmap::Default | Bitmap::Artwork(_)) => return Ok(Reply::Return(FALSE)),
            None => return Err(unsupported(API, Gdi32Case::MaskNotBitmap)),
        }
    };
    // 転送の矩形の並びごとに、転送元を全部読んでから書く。マスクの位置は転送先の矩形の原点からのずれ。
    let parts = read_blit_parts(ctx, API, &target, area, (&source.pixels, input.mix, shift))?;
    let (origin_x, origin_y) = (area.left, area.top);
    let (mx, my) = (i64::from(mx.0), i64::from(my.0));
    for (part, pixels) in parts {
        let mut next = pixels.into_iter();
        // マスクが無ければ、前景の ROP だけの転送と同じ読み方。
        let pat = pat.laid(part, if mask_pixels.is_some() { Reading::Mixed } else { Reading::of_rop3(fore) })?;
        paint(ctx, &target.pixels, part, |x, y, old| {
            let s = next.next().ok_or(state("転送元の画素の数"))?;
            // マスクの画素: 白なら前景、他は背景。面の外は背景とみなす。
            let foreground = mask_pixels.as_ref().is_none_or(|mask| {
                let bit_x = i64::from(x).saturating_sub(origin_x).saturating_add(mx);
                let bit_y = i64::from(y).saturating_sub(origin_y).saturating_add(my);
                if bit_x < 0 || bit_x >= i64::from(mask.width.cast_signed()) || bit_y < 0 || bit_y >= i64::from(mask.height.cast_signed()) {
                    return false;
                }
                let index = usize::try_from(bit_y).ok().and_then(|row| row.checked_mul(usize::try_from(mask.width).ok()?)).and_then(|base| base.checked_add(usize::try_from(bit_x).ok()?));
                index.is_some_and(|index| mask.pixels.get(index) == Some(&device::WHITE))
            });
            let code = if foreground { fore } else { back };
            Ok(rop3(code, Operands { pattern: pat.at(x, y), source: s, destination: old }))
        })?;
    }
    Ok(Reply::Return(TRUE))
}


/// 伸縮する転送 (StretchBlt・PlgBlt) が何もしないで返す答え。DC が NULL なら FALSE、幅か高さが 0 か負なら
/// 何もせず TRUE (実機で測った — guest/gdistr.golden の zero.width・neg.width)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 何もしないならその答え、転送するなら `None` @kani(gdi_nothing_to_stretch)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (確かめるだけ)
pub(super) fn nothing_to_stretch(dc: u32, width: u32, height: u32) -> Option<Reply> {
    if dc == 0 {
        return Some(Reply::Return(FALSE));
    }
    (width.cast_signed() <= 0 || height.cast_signed() <= 0).then_some(Reply::Return(TRUE))
}

/// GDI の PlgBlt: 転送元の矩形を平行四辺形に写す。
///
/// 実機で測った規則 (guest/gdiplg.golden):
/// - 3 つの点は上左・上右・下左で、転送元の (0,0) が上左・(幅,0) 方向が上右・(0,高さ) 方向が下左へ写る。
/// - 転送先の画素ごとに逆のアフィン写像で転送元の位置を求め、切り捨てた画素を写す。
///   逆の位置が転送元の矩形の内側の画素だけが写る。
/// - DC が NULL なら FALSE。幅か高さが 0 か負でも TRUE。
///
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Hdc, Coord, Coord, Extent, Extent, Hbitmap, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn plg_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, source_dc, sx, sy, swidth, sheight, mask, _mx, _my): (Hdc, Va, Hdc, Coord, Coord, Extent, Extent, Hbitmap, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "PlgBlt";
    if let Some(reply) = nothing_to_stretch(dc.0, swidth.0.cast_unsigned(), sheight.0.cast_unsigned()) {
        return Ok(reply);
    }
    if mask.0 != 0 {
        return Err(unsupported(API, Gdi32Case::MaskBlt));
    }
    // 3 つの点を読む: 上左・上右・下左。
    let target = draw_target(ctx, API, dc.0)?;
    let shift = target.dc.shift(API)?;
    let pts = logical_points(ctx, points.get(), 3)?.ok_or(unsupported(API, Gdi32Case::UnreadablePoint))?;
    let [(x0, y0), (x1, y1), (x2, y2)] = match pts.as_slice() {
        [a, b, c] => shift.points([*a, *b, *c]),
        _ => return Err(state("点の並び")),
    };
    let source = target_of_source(ctx, API, source_dc.0)?;
    if !matches!(source.pixels.layout().depth(), Depth::Rgb32) || !matches!(target.pixels.layout().depth(), Depth::Rgb32) {
        return Err(unsupported(API, Gdi32Case::SurfaceNot32));
    }
    let mix = mix_of(ctx.dll(), API, &source, &target)?;
    if mix != Mix::Same {
        return Err(unsupported(API, Gdi32Case::MixedMonoAndColorBlt));
    }
    // 転送元の矩形全体を読む。
    let sw = i64::from(swidth.0);
    let sh = i64::from(sheight.0);
    let source_area = Area { left: i64::from(sx.0), top: i64::from(sy.0), right: i64::from(sx.0).checked_add(sw).ok_or(state("転送元の矩形"))?, bottom: i64::from(sy.0).checked_add(sh).ok_or(state("転送元の矩形"))? };
    if source_area.intersect(source.pixels.layout().bounds()) != source_area {
        return Err(unsupported(API, Gdi32Case::BltOutsideSourceBitmap));
    }
    let pixels = source_pixels(ctx, API, &source.pixels, source_area, (&target.pixels, mix, Placing::Copied))?;
    // 逆のアフィン写像を整数の有理数演算で: dst = p0 + (u/sw)(p1-p0) + (v/sh)(p2-p0) を
    // u,v について解くと u = sw·sh·(dx·D - B·dy)/det (切り捨ては床)。実機で測った規則と一致する
    // (guest/gdiplg.golden の shear: ちょうど半分の位置は下へ切り捨て)。
    let a = x1.checked_sub(x0).and_then(|d| d.checked_mul(sh)).ok_or(state("写像の係数"))?;
    let b = x2.checked_sub(x0).and_then(|d| d.checked_mul(sw)).ok_or(state("写像の係数"))?;
    let c = y1.checked_sub(y0).and_then(|d| d.checked_mul(sh)).ok_or(state("写像の係数"))?;
    let d = y2.checked_sub(y0).and_then(|d| d.checked_mul(sw)).ok_or(state("写像の係数"))?;
    let det = a.checked_mul(d).and_then(|ad| b.checked_mul(c).and_then(|bc| ad.checked_sub(bc))).ok_or(state("写像の係数"))?;
    if det == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let scale = sw.checked_mul(sh).ok_or(state("写像の係数"))?;
    // 4 つの角を囲む矩形を走査する。
    let x3 = x1.checked_sub(x0).and_then(|d| x2.checked_add(d)).ok_or(state("角の位置"))?;
    let y3 = y1.checked_sub(y0).and_then(|d| y2.checked_add(d)).ok_or(state("角の位置"))?;
    let left = x0.min(x1).min(x2).min(x3);
    let right = x0.max(x1).max(x2).max(x3);
    let top = y0.min(y1).min(y2).min(y3);
    let bottom = y0.max(y1).max(y2).max(y3);
    let bounds = Area { left, top, right: right.checked_add(1).ok_or(state("走査の矩形"))?, bottom: bottom.checked_add(1).ok_or(state("走査の矩形"))? };
    for part in target.clip.intersect(bounds).areas() {
        let part = *part;
        paint(ctx, &target.pixels, part, |x, y, old| {
            let dx = i64::from(x).checked_sub(x0).ok_or(state("画素の位置"))?;
            let dy = i64::from(y).checked_sub(y0).ok_or(state("画素の位置"))?;
            let unum = dx.checked_mul(d).and_then(|xd| b.checked_mul(dy).and_then(|bd| xd.checked_sub(bd))).and_then(|v| v.checked_mul(scale)).ok_or(state("写像の分子"))?;
            let vnum = a.checked_mul(dy).and_then(|ad| dx.checked_mul(c).and_then(|xc| ad.checked_sub(xc))).and_then(|v| v.checked_mul(scale)).ok_or(state("写像の分子"))?;
            let su = floor_div(unum, det);
            let sv = floor_div(vnum, det);
            if su < 0 || su >= sw || sv < 0 || sv >= sh {
                return Ok(old);
            }
            let index = usize::try_from(sv).ok().and_then(|row| row.checked_mul(usize::try_from(sw).ok()?)).and_then(|base| base.checked_add(usize::try_from(su).ok()?));
            let pixel = index.and_then(|index| pixels.get(index).copied()).ok_or(state("転送元の画素"))?;
            Ok(pixel)
        })?;
    }
    Ok(Reply::Return(TRUE))
}

/// TRIVERTEX: 位置と、16 ビットの赤・緑・青・アルファ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Vertex {
    /// 論理の座標。
    at: [i32; 2],
    /// 青・緑・赤・アルファ (書く 32 ビットの画素のバイトの順)。
    colors: [u16; 4],
}

impl Vertex {
    /// TRIVERTEX の 16 バイトを読む。
    ///
    /// # 契約
    /// - 後: 位置と、青・緑・赤・アルファの順の色 @test(sake::guests gdigrad::the_default_host_matches_windows)
    /// - 変える: なし
    const fn read(bytes: &[u8; 16]) -> Vertex {
        let [x0, x1, x2, x3, y0, y1, y2, y3, r0, r1, g0, g1, b0, b1, a0, a1] = *bytes;
        Vertex {
            at: [i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])],
            colors: [u16::from_le_bytes([b0, b1]), u16::from_le_bytes([g0, g1]), u16::from_le_bytes([r0, r1]), u16::from_le_bytes([a0, a1])],
        }
    }

    /// 装置の座標の頂点にする。座標の和は 32 ビットで折り返す。
    ///
    /// # 契約
    /// - 後: `shift` でずらした位置と同じ色 @test(sake::guests msimg::the_default_host_matches_windows)
    /// - 変える: なし
    fn placed(&self, shift: &Shift) -> Corner {
        let Point { x, y } = shift.point(self.at[0], self.at[1]);
        let low = |value: i64| {
            let [a, b, c, d, ..] = value.to_le_bytes();
            i32::from_le_bytes([a, b, c, d])
        };
        Corner { x: low(x), y: low(y), color: self.colors }
    }
}

/// GradientFill と GdiGradientFill: 矩形と三角形のグラデーション。
///
/// 実機で測った規則 (guest/gdigrad.golden、guest/msimg.golden、guest/gradtri.golden、guest/gradrect.golden):
/// - 矩形は頂点の番号の組で、頂点の論理の座標が左上を含み右下を含まない矩形を決める。縦 (RECT_V) なら色は y だけで変わる。
/// - 矩形の番号が頂点の数と等しい要素は何も描かず、超える要素があれば全体が何も描かずに FALSE。三角形は等しい番号でも FALSE。
/// - 色の歩みは [`gradient`]、16 ビットの面の並びは [`Ink`] の規則。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めない頂点か要素、番号の色の面で逆引きの表に書かれないますの色なら `End`
/// - 後: NULL の DC・頂点・要素、0 の数、知らない形は ERROR_INVALID_PARAMETER で FALSE。番号が頂点の数を超える (三角形は以上の) 要素があるか、座標が ±2^27 の外なら最後のエラーを変えずに FALSE。他は clip の中を塗る。矩形は TRUE、三角形は最後に掛かった三角形に面積があれば TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gdigrad::the_default_host_matches_windows) @test(sake::guests gradtri::the_default_host_matches_windows) @test(sake::guests gradrect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点を読むために借りるか、前の図形を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End>)]
pub fn fill_gradient(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, vertices, nvertices, elements, nelements, mode): (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End> {
    if dc.0 == 0 || vertices.get() == 0 || elements.get() == 0 || nvertices.0 == 0 || nelements.0 == 0 || mode.0 > TRIANGLES {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), vertices, host_len(nvertices.0.saturating_mul(16))).or_unsupported(api, Gdi32Case::UnreadableVertex)?;
    let corners: Vec<Vertex> = bytes.as_chunks::<16>().0.iter().map(Vertex::read).collect();
    let width: u32 = if mode.0 == TRIANGLES { 3 } else { 2 };
    let length = host_len(nelements.0.saturating_mul(width.saturating_mul(4)));
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), elements, length).or_unsupported(api, Gdi32Case::UnreadableElement)?;
    let indices: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let limit = if mode.0 == TRIANGLES { nvertices.0 } else { nvertices.0.saturating_add(1) };
    if indices.iter().any(|&index| index >= limit) {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, api, dc.0)?;
    let shift = target.dc.shift(api)?;
    let corners: Vec<Corner> = corners.iter().map(|vertex| vertex.placed(&shift)).collect();
    let Some(extent) = gradient::extent(&corners, indices.iter().copied()) else { return Ok(Reply::Return(FALSE)) };
    let clipped = target.clip.intersect(extent);
    let Some(bounds) = clipped.bounds() else { return Ok(Reply::Return(TRUE)) };
    let map = colormap_of(&target.pixels);
    let ink = ink_of(&target.pixels, map.as_ref(), ctx.dll().halftone_palette(target.dc.palette));
    if mode.0 == TRIANGLES {
        let mesh: Vec<[u32; 3]> = indices.as_chunks::<3>().0.to_vec();
        let (shades, drawn) = gradient::triangles(corners, &mesh, extent, bounds);
        for shade in &shades {
            gradient_triangle(ctx, &target, &clipped, ink, shade)?;
        }
        return Ok(Reply::Return(if drawn { TRUE } else { FALSE }));
    }
    for &[first, second] in indices.as_chunks::<2>().0 {
        let (Some(first), Some(second)) = (corners.get(host_len(first)).copied(), corners.get(host_len(second)).copied()) else { continue };
        gradient_rect(ctx, &target, &clipped, ink, &gradient::rectangle([first, second], mode.0 == RECT_V))?;
    }
    Ok(Reply::Return(TRUE))
}

/// 面の色表の逆引きの表。直の色の面は `None`。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests gradpal::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: どの面でも (色表を写すだけ)
fn colormap_of(pixels: &Pixels) -> Option<Colormap> {
    pixels.layout().depth().masks().is_none().then(|| {
        let colors: Vec<[u8; 3]> = pixels.palette().iter().map(|quad| quad.rgb()).map(|color| [color.red, color.green, color.blue]).collect();
        Colormap::new(&colors)
    })
}

/// グラデーションを塗る面の画素の形式。`map` は [`colormap_of`] の表で、`halftone` は DC のパレットが中間調のパレットか。
/// 白黒のビットマップには何も描かれないので `None` (GradientFill は TRUE を返して画素を変えない。guest/gradpal.golden)。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests gradrect::the_default_host_matches_windows) @test(sake::guests gradpal::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: どの面でも (形式を引くだけ)
fn ink_of<'a>(pixels: &Pixels, map: Option<&'a Colormap>, halftone: bool) -> Option<Ink<'a>> {
    if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
        return None;
    }
    match pixels.layout().depth() {
        Depth::Indexed1 => map.map(|map| Ink::Indexed(map, Dither::Bilevel)),
        Depth::Indexed4 => map.map(|map| Ink::Indexed(map, Dither::Cube3)),
        Depth::Indexed8 => map.map(|map| Ink::Indexed(map, if halftone { Dither::Cube6 } else { Dither::Cube3 })),
        Depth::Rgb555 => Some(Ink::Rgb555),
        Depth::Rgb565 => Some(Ink::Rgb565),
        Depth::Rgb24 => Some(Ink::Bgr24),
        Depth::Rgb32 => Some(Ink::Bgra32),
    }
}

/// 一行の区間の `part` の中の画素を塗る。
///
/// # 契約
/// - 拒む: 帯を読み書きできないか、番号の色の面で逆引きの表に書かれないますの色なら `End`
/// - 後: `part` の中の区間の画素を [`gradient::Span::at`] の色にする。`ink` が `None` なら何も変えない @test(sake::guests gradtri::the_default_host_matches_windows) @test(sake::guests gradrect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書けない帯の前の画素を書いた後で止まる
///
/// 篩型で絞らない: 区間はどの値でも (`part` の外は塗らない)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, Area, Option<Ink>, i64, &Span) -> Result<(), End>)]
fn gradient_span(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, part: Area, ink: Option<Ink<'_>>, y: i64, span: &Span) -> Result<(), End> {
    let row = Area { left: span.left.max(part.left), top: y, right: span.right.min(part.right), bottom: y.saturating_add(1) };
    let Some(ink) = ink.filter(|_| row.left < row.right) else { return Ok(()) };
    paint(ctx, &target.pixels, row, |x, y, _| ink.encode(span.at(i64::from(x)), Point { x: i64::from(x), y: i64::from(y) }).ok_or(unsupported("GradientFill", Gdi32Case::GradientColorOffTable)))
}

/// 三角形の clip の中の画素を塗る。
///
/// # 契約
/// - 前: `ink` は `target` の面の形式
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: `clip` の中の区間の画素を塗る @test(sake::guests gradtri::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の行を書いた後で止まる
///
/// 篩型で絞らない: 三角形はどの値でも (面の外は塗らない)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &Region, Option<Ink>, &Shade) -> Result<(), End>)]
fn gradient_triangle(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, clip: &Region, ink: Option<Ink<'_>>, shade: &Shade) -> Result<(), End> {
    let (top, bottom) = shade.rows();
    for part in clip.areas() {
        for y in top.max(part.top)..bottom.min(part.bottom) {
            let Some(span) = shade.span(y) else { continue };
            gradient_span(ctx, target, *part, ink, y, &span)?;
        }
    }
    Ok(())
}

/// GRADIENT_FILL_RECT_V。
const RECT_V: u32 = 1;
/// GRADIENT_FILL_TRIANGLE。
const TRIANGLES: u32 = 2;

/// 矩形の clip の中の画素を塗る。
///
/// # 契約
/// - 前: `ink` は `target` の面の形式
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: `clip` の中の画素を [`Ramp::span`] の色にする @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gradrect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の行を書いた後で止まる
///
/// 篩型で絞らない: 矩形はどの値でも (面の外は塗らない)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &Region, Option<Ink>, &Ramp) -> Result<(), End>)]
fn gradient_rect(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, clip: &Region, ink: Option<Ink<'_>>, ramp: &Ramp) -> Result<(), End> {
    for part in clip.intersect(ramp.area()).areas() {
        for y in part.top..part.bottom {
            gradient_span(ctx, target, *part, ink, y, &ramp.span(y))?;
        }
    }
    Ok(())
}

/// # 契約
/// - 拒む: [`fill_gradient`] の拒むもの
/// - 後: [`fill_gradient`] の答え @test(sake::guests gdigrad::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill_gradient` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End>)]
pub(crate) fn gradient_fill(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End> {
    fill_gradient(ctx, "GdiGradientFill", args)
}

/// COLORONCOLOR。
const COLORONCOLOR: u32 = 3;

/// HALFTONE。
const HALFTONE: u32 = 4;

/// HALFTONE で一度に作る画素の数の上限。
const HALFTONE_PIXELS: usize = 1 << 24;

/// 転送元の矩形の画素 `job.pixels` を HALFTONE で `job.dw`×`job.dh` に伸縮した画素。規則は [`halftone`]。
///
/// # 契約
/// - 拒む: 24・32 ビットでない面、大きすぎる先、大きな元の拡大は Unsupported
/// - 後: 画素の上の 8 ビットは 0 @test(sake::guests halftone::the_default_host_matches_windows)
///
/// 篩型で絞らない: 注文はどの値でも (扱えなければ止める)
fn halftoned(job: &ScaledBlit<'_>) -> Result<Vec<u32>, End> {
    let byte_depth = |depth| matches!(depth, Depth::Rgb24 | Depth::Rgb32);
    if !byte_depth(job.source) || !byte_depth(job.target.pixels.layout().depth()) {
        return Err(unsupported(job.api, Gdi32Case::HalftoneDepth));
    }
    let size = |n: i64| usize::try_from(n).map_err(|_| state("伸縮の大きさ"));
    let (dw, dh) = (size(job.dw)?, size(job.dh)?);
    if dw.checked_mul(dh).is_none_or(|count| count > HALFTONE_PIXELS) {
        return Err(unsupported(job.api, Gdi32Case::HalftoneTooLarge));
    }
    if job.pixels.is_empty() || dw == 0 || dh == 0 {
        return Ok(Vec::new());
    }
    let colors = job.pixels.iter().map(|raw| {
        let [blue, green, red, _] = raw.to_le_bytes();
        [blue, green, red]
    });
    let source = halftone::Picture::new(size(job.sw)?, colors.collect()).ok_or(state("転送元の画素の並び"))?;
    let stretched = halftone::stretched(&source, Size { width: dw, height: dh }).ok_or(unsupported(job.api, Gdi32Case::HalftoneLargeSource))?;
    Ok(stretched.pixels().iter().map(|&[blue, green, red]| u32::from_le_bytes([blue, green, red, 0])).collect())
}

/// GDI の StretchBlt: 大きさの違う矩形を伸縮して写す。
///
/// 実機で測った規則 (guest/gdistr.golden):
/// - 拡大は転送先の画素の真ん中にいちばん近い転送元の画素 ((2×先+1)×元÷(2×先の数) の切り捨て — 3→5 は 0,0,1,2,2)。
/// - 縮小はモードで変わる: BLACKONWHITE (作ったとき) は画素の積 (AND)、WHITEONBLACK は和 (OR)、COLORONCOLOR は真ん中にいちばん近い画素を選ぶ。
/// - COLORONCOLOR で一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす (kikizake scale-x・scale-y)。
/// - DC が NULL なら FALSE。幅か高さが 0 か負でも TRUE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Reply, End>)]
pub(crate) fn stretch_blt(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, source_dc, source_x, source_y, swidth, sheight, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Reply, End> {
    const API: &str = "StretchBlt";
    if let Some(reply) = nothing_to_stretch(dc.0, width.0.cast_unsigned(), height.0.cast_unsigned()) {
        return Ok(reply);
    }
    let Some((code, input)) = blit_entry(ctx, API, rop.0, [dc.0, x.0.cast_unsigned(), y.0.cast_unsigned(), width.0.cast_unsigned(), height.0.cast_unsigned(), source_dc.0, source_x.0.cast_unsigned(), source_y.0.cast_unsigned()])? else {
        return Ok(Reply::Return(TRUE));
    };
    // 転送元の矩形を全部読む。形式の変換は転送先の形式で。
    let mode = input.target.dc.attributes.stretch;
    if mode > 4 {
        return Err(unsupported(API, Gdi32Case::StretchModeAbove4));
    }
    if input.mix != Mix::Same && mode != COLORONCOLOR {
        return Err(unsupported(API, Gdi32Case::MonoColorBlt));
    }
    let Point { x: sx, y: sy } = input.source.dc.shift(API)?.point(source_x.0, source_y.0);
    let srect = Area { left: sx, top: sy, right: sx.checked_add(i64::from(swidth.0)).ok_or(state("転送元の矩形"))?, bottom: sy.checked_add(i64::from(sheight.0)).ok_or(state("転送元の矩形"))? };
    if swidth.0 != 0 && sheight.0 != 0 && width.0 != 0 && height.0 != 0 && srect.intersect(input.source.pixels.layout().bounds()) != srect {
        return Err(unsupported(API, Gdi32Case::BltOutsideSourceBitmap));
    }
    let placing = Placing::between((width.0.cast_unsigned(), height.0.cast_unsigned()), (swidth.0.cast_unsigned(), sheight.0.cast_unsigned()));
    let pixels = if width.0 != 0 && height.0 != 0 && swidth.0 != 0 && sheight.0 != 0 { source_pixels(ctx, API, &input.source.pixels, srect, (&input.target.pixels, input.mix, placing))? } else { Vec::new() };
    // 転送先の画素ごとに転送元を選ぶ。縮む方向ではモードに従って畳む。
    let (sw, sh) = (i64::from(swidth.0), i64::from(sheight.0));
    let (dw, dh) = (i64::from(width.0), i64::from(height.0));
    let job = ScaledBlit { api: API, target: &input.target, area: input.area, pat: input.pat.as_ref().ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?, pixels: &pixels, source: input.source.pixels.layout().depth(), sw, sh, dw, dh, mode, code };
    // 等倍の SRCCOPY は BitBlt と同じに文字の覚えも写す。
    let moved = if code == SRCCOPY && (sw, sh) == (dw, dh) && dw > 0 && dh > 0 {
        texts::carried(ctx, API, &input.source, (&input.target, input.area), (srect.left.saturating_sub(input.area.left), srect.top.saturating_sub(input.area.top)))?
    } else {
        Vec::new()
    };
    paint_scaled(ctx, &job)?;
    texts::carry(ctx, API, &input.target, moved)?;
    Ok(Reply::Return(TRUE))
}

/// 伸縮の転送の注文。
pub(super) struct ScaledBlit<'a> {
    /// 呼んでいる API の名前。
    pub(super) api: &'static str,
    /// 転送先。
    pub(super) target: &'a Target,
    /// 転送先の矩形。
    pub(super) area: Area,
    /// パターン。
    pub(super) pat: &'a Pattern,
    /// 転送元の画素 (上の行から、幅 sw)。
    pub(super) pixels: &'a [u32],
    /// 転送元の幅と高さ。
    pub(super) sw: i64,
    /// 転送元の高さ。
    pub(super) sh: i64,
    /// 転送先の幅。
    pub(super) dw: i64,
    /// 転送先の高さ。
    pub(super) dh: i64,
    /// 転送元の画素の形式 (`pixels` に変える前)。
    pub(super) source: Depth,
    /// 伸縮のモード。
    pub(super) mode: u32,
    /// ROP の番号。
    pub(super) code: u8,
}

/// 転送先の 1 画素に対応する転送元の区間を、一軸ずつ求める。
pub(super) fn scaled_span(at: i64, src: i64, dst: i64, mode: u32, other_unscaled: bool) -> Result<std::ops::Range<i64>, End> {
    if matches!(mode, 1 | 2) && src > dst {
        let edge = |i: i64| i.checked_mul(src).and_then(|v| v.checked_div(dst)).ok_or(state("写像"));
        return Ok(edge(at)?..edge(at.checked_add(1).ok_or(state("写像"))?)?);
    }
    let index = match mode {
        // GDI.STRETCH.DDA: 一軸だけ 1 画素伸縮するときは末尾の画素を繰り返すか落とす。
        3 if src > 0 && other_unscaled && src.abs_diff(dst) == 1 => at.min(src.saturating_sub(1)),
        // (2i + 1) × 元 ÷ (2 × 先) で画素の中央を選ぶ。
        _ => at.checked_mul(2).and_then(|v| v.checked_add(1)).and_then(|v| v.checked_mul(src)).and_then(|v| v.checked_div(dst.checked_mul(2)?)).ok_or(state("写像"))?,
    };
    Ok(index..index.checked_add(1).ok_or(state("写像"))?)
}

/// 転送先の一点に対応する色を求める。縮む方向ではモードに従って畳む。
pub(super) fn scaled_pixel(job: &ScaledBlit<'_>, px: u32, py: u32) -> Result<u32, End> {
    let col = i64::from(px).checked_sub(job.area.left).ok_or(state("画素の位置"))?;
    let row = i64::from(py).checked_sub(job.area.top).ok_or(state("画素の位置"))?;
    let columns = scaled_span(col, job.sw, job.dw, job.mode, job.sh == job.dh)?;
    let rows = scaled_span(row, job.sh, job.dh, job.mode, job.sw == job.dw)?;
    let coord = |n: i64| usize::try_from(n).map_err(|_| state("転送元の画素"));
    // 単一点は直接読む。幅や高さが 0 のときも、負の添字は拒み、画素が無ければ黒。
    if job.pixels.is_empty() || (columns.end.abs_diff(columns.start) == 1 && rows.end.abs_diff(rows.start) == 1) {
        let offset = rows.start.checked_mul(job.sw).and_then(|base| base.checked_add(columns.start)).ok_or(state("転送元の画素"))?;
        return Ok(job.pixels.get(coord(offset)?).copied().absent(Absent::PastEnd, 0));
    }
    // 行の帯を先に確定し、画素ごとの乗算と添字検査を省く。
    let stride = coord(job.sw)?;
    let top = coord(rows.start)?.checked_mul(stride).ok_or(state("転送元の画素"))?;
    let bottom = coord(rows.end)?.checked_mul(stride).ok_or(state("転送元の画素"))?;
    let band = job.pixels.get(top..bottom).ok_or(state("転送元の画素"))?;
    let left = coord(columns.start)?;
    let right = coord(columns.end)?;
    let mut color = if job.mode == 1 { u32::MAX } else { 0 };
    for line in band.chunks_exact(stride.max(1)) {
        let span = line.get(left..right).ok_or(state("転送元の画素"))?;
        color = if job.mode == 1 {
            span.iter().fold(color, |acc, pixel| acc & pixel)
        } else {
            span.iter().fold(color, |acc, pixel| acc | pixel)
        };
    }
    Ok(color)
}

/// 伸縮の転送の核: 転送先の画素ごとに転送元を選び、ROP を適用する。
/// `pixels` は転送元の矩形を上の行から並べたもの (幅 sw)。
pub(super) fn paint_scaled(ctx: &mut Ctx<'_, '_, Gdi>, job: &ScaledBlit<'_>) -> Result<(), End> {
    // SRCCOPY でない ROP の HALFTONE は、中央の画素を一つ選ぶ (1 画素の伸縮の特例も無い)。
    if job.mode == HALFTONE && job.code == SRCCOPY {
        // 絵全体を先に作り、それを等倍で写す (どの画素も周りの画素で決まる)。
        let pixels = halftoned(job)?;
        let painted = ScaledBlit { pixels: &pixels, sw: job.dw, sh: job.dh, mode: COLORONCOLOR, ..*job };
        return paint_scaled(ctx, &painted);
    }
    let ScaledBlit { target, area, pat, code, .. } = *job;
    for part in target.clip.intersect(area).areas() {
        let part = *part;
        if code == SRCCOPY && let Some(rows) = Rows::scaled(job, part) {
            replace(ctx, &target.pixels, part, &rows)?;
            continue;
        }
        let pat = pat.laid(part, Reading::of_rop3(code))?;
        paint(ctx, &target.pixels, part, |px, py, old| {
            let src = scaled_pixel(job, px, py)?;
            Ok(rop3(code, Operands { pattern: pat.at(px, py), source: src, destination: old }))
        })?;
    }

    Ok(())
}
