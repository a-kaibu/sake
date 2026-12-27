//! メモリの DIB からの転送: StretchDIBits・SetDIBitsToDevice。

use crate::mapping::Mapped as _;
use sake_raster::geom::{Point, Size};
use sake::guest::Va;
use sake::win::args::{Span, Coord, Extent, Hdc, Number, RasterOp};
use super::blit::paint_scaled;
use super::pixel::Placing;
use sake_gdi32_core::blt::{DibForm, INFO_HEADER, MemoryDib, Scans, dib_form};
use sake_gdi32_core::stretch::Stretch;
use super::*;
use sake_gdi32_core::transfer::{Cut, scan_lines, sized_area};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// gdi32 の StretchDIBits: メモリの DIB を伸縮して DC に写す。写像は StretchBlt と同じ規則
/// (拡大は真ん中・縮小は伸縮のモードで畳む — 実機で測った)。走査線はメモリの先頭の行から数える (下から並ぶ DIB は画像の下、
/// 上から並ぶ DIB は画像の上)。
///
/// # 契約
/// - 拒む: DC でない、BITMAPINFOHEADER 以外の見出し、[`dib_form`] の拒む形、読めない画素、転送元の行の外の画素、白黒と色の混ざった転送、4 より大きい伸縮の形、`pattern` の拒むものは `End`
/// - 後: 画素を転送先の形式の値 ([`MemoryDib::picture`]) にしてから写し、転送元の画像の高さ (絶対値) を返す。DC が NULL なら 0。幅か高さが 0 か負なら何もせず成功 @test(sake::guests gdistretch::the_default_host_matches_windows) @test(sake::guests dibnear::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End>)]
pub fn stretch_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, swidth, sheight, bits, info, usage, rop): (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End> {
    const API: &str = "StretchDIBits";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc.0)?;
    if matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(API, Gdi32Case::MixedMonoAndColorBlt));
    }
    let source = read_source(ctx, API, (info.get(), usage.0), bits.get())?;
    let image_height = source.layout.height();
    let success = image_height;
    // 幅か高さが 0 か負なら何もせず成功 (実機で測った — zero.dw・neg.dw)。
    if width.0 <= 0 || height.0 <= 0 {
        return Ok(Reply::Return(success));
    }
    let (sw, sh) = (i64::from(swidth.0), i64::from(sheight.0));
    if sw <= 0 || sh <= 0 {
        return Ok(Reply::Return(success));
    }
    let mode = target.dc.attributes.stretch();
    if mode > 4 {
        return Err(unsupported(API, Gdi32Case::StretchModeAbove4));
    }
    let placing = Placing::of_scaled((width.0, height.0) != (swidth.0, sheight.0));
    let (xs, ys, swidth, sheight) = (xs.0.cast_unsigned(), ys.0.cast_unsigned(), swidth.0.cast_unsigned(), sheight.0.cast_unsigned());
    let process = ctx.core().process;
    let pixels = source.picture(&mut sake::win::step::Guest::new(ctx.env(), process), Cut { from: xs, len: swidth }, Cut { from: ys, len: sheight }, &target.pixels, placing).map_err(|halt| stopped(API, halt))?;
    // 転送先の矩形とパターン。
    let code = rop_code(rop.0);
    let Point { x: dx, y: dy } = target.dc.shift(API)?.point(x.0, y.0);
    let (dw, dh) = (i64::from(width.0), i64::from(height.0));
    let area = sized_area(Point { x: dx, y: dy }, Size { width: dw, height: dh }).ok_or(state("矩形"))?;
    let brush = selected_brush(ctx, &target.dc)?;
    let pat = pattern(ctx.dll(), brush, &target).map_err(|halt| stopped(API, halt))?.ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?;
    if !uses_source(code) {
        fill(ctx, API, &target, area, brush, code)?;
        return Ok(Reply::Return(success));
    }
    let stretch = Stretch { source: Size { width: sw, height: sh }, target: Size { width: dw, height: dh }, origin: sake_geom::Point { x: dx, y: dy }, mode };
    let job = sake_gdi32_core::blt::Scaled { pixels: &pixels, stretch, source: source.layout.depth(), code };
    paint_scaled(ctx, API, &target, (area, &pat), job)?;
    Ok(Reply::Return(success))
}

/// gdi32 の SetDIBitsToDevice: メモリの DIB を伸縮せず DC に写す (実機で測った規則)。
///
/// 走査線は画像の下から数える。写す行走用は [ys, ys+高さ) と [start, start+行数) の両方に入るもので、
/// バッファのメモリの行 j は走査線 start+j を持つ。高さが負 (上の行から) の画像を全部写すなら、行は逆に
/// 並ぶ (guest/dibdevice.golden の rgb24.topdown)。戻り値は
/// min(start+行数, ys+高さ) - start (0 未満なら 0 — 実機で測った)。
///
/// # 契約
/// - 拒む: DC でない、[`read_source`] の拒む見出し、読めない画素、転送元の行の外の画素、高さが負の画像の一部の走査線は `End`
/// - 後: 行走用を転送先の形式にして写し (色表の外の番号の画素は黒)、上の式の数を返す。DC が NULL なら 0 @test(sake::guests gditodev::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Span, Span, Coord, Coord, Number, Number, Va, Va, Number)) -> Result<Reply, End>)]
pub(crate) fn set_di_bits_to_device(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, start, lines, bits, info, usage): (Hdc, Coord, Coord, Span, Span, Coord, Coord, Number, Number, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "SetDIBitsToDevice";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let source = read_source(ctx, API, (info.get(), usage.0), bits.get())?;
    let scan = scan_lines(Cut { from: ys.0.cast_unsigned(), len: height.0 }, Cut { from: start.0, len: lines.0 });
    if width.0 == 0 || height.0 == 0 {
        return Ok(Reply::Return(scan.answer));
    }
    let to = target.dc.shift(API)?.point(x.0, y.0);
    let scans = Scans { to, width: width.0, column: i64::from(xs.0), asked: Cut { from: ys.0.cast_unsigned(), len: height.0 }, buffer: Cut { from: start.0, len: lines.0 }, lines: scan };
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let copied = source.copy(gdi, &mut sake::win::step::Guest::new(env, process), &target, scans).map_err(|halt| stopped(API, halt))?;
    ctx.env().drew(copied);
    Ok(Reply::Return(scan.answer))
}

/// SetDIBitsToDevice と StretchDIBits の転送元の見出し (形は [`dib_form`]) と色表を読む。
///
/// # 契約
/// - 拒む: 読めない見出し、[`dib_form`] の拒むもの、読めない色表なら `End`
/// - 後: 画素の番地が `bits` の転送元 @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見出しを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32), u32) -> Result<MemoryDib, End>)]
fn read_source(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (info, usage): (u32, u32), bits: u32) -> Result<MemoryDib, End> {
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO_HEADER).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let header: &[u8; INFO_HEADER] = header.first_chunk().ok_or(state("DIB の見出しの長さ"))?;
    let DibForm { layout, colors } = dib_form(header, usage).map_err(|case| unsupported(api, case))?;
    let palette = if colors == 0 {
        Vec::new()
    } else {
        let table = info.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
        tile::color_table(ctx, api, table, colors)?
    };
    Ok(MemoryDib { layout, palette, bits })
}
