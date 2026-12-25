//! メモリの DIB からの転送: StretchDIBits・SetDIBitsToDevice。

use crate::guest::Va;
use crate::win::args::{Span, Coord, Extent, Hdc, Number, RasterOp};
use super::blit::{ScaledBlit, paint_scaled};
use super::pixel::{Conversion, Mix, Placing};
use super::rows::{Rows, replace};
use super::*;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::{BI_RGB, header_word};

/// DIB のメモリ `bits` の `row` 行目から `count` 行 (一行は `row_bytes` バイト) を一度に読む。
///
/// # 契約
/// - 拒む: 読めないか、行の場所が 32 ビットを越えれば `api` の扱わない使い方。kome の失敗は `End`
/// - 後: `bits + row * row_bytes` からの `count * row_bytes` バイト @test(sake::guests gdistretch::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, (u32, u32)) -> Result<Vec<u8>, End>)]
pub(super) fn dib_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bits: u32, row: u32, (count, row_bytes): (u32, u32)) -> Result<Vec<u8>, End> {
    let at = row.checked_mul(row_bytes).and_then(|offset| bits.checked_add(offset)).ok_or(unsupported(api, Gdi32Case::UnreadablePixels))?;
    let len = count.checked_mul(row_bytes).and_then(|len| usize::try_from(len).ok()).ok_or(unsupported(api, Gdi32Case::UnreadablePixels))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(at), len).or_unsupported(api, Gdi32Case::UnreadablePixels)
}

/// gdi32 の StretchDIBits: メモリの DIB を伸縮して DC に写す。写像は StretchBlt と同じ規則
/// (拡大は真ん中・縮小は伸縮のモードで畳む — 実機で測った)。走査線はメモリの先頭の行から数える (下から並ぶ DIB は画像の下、
/// 上から並ぶ DIB は画像の上)。
///
/// # 契約
/// - 拒む: DC でない、BITMAPINFOHEADER 以外の見出し、32 ビットの BI_RGB 以外の形、DIB_PAL_COLORS、読めない画素か見出し、白黒と色の混ざった転送、4 より大きい伸縮の形、[`Conversion::row`] と `pattern` の拒むものは `End`
/// - 後: 画素を転送先の形式の値 ([`Conversion`]) にしてから写し、転送元の画像の高さ (絶対値) を返す。DC が NULL なら 0。幅か高さが 0 か負なら何もせず成功 @test(sake::guests gdistretch::the_default_host_matches_windows) @test(sake::guests dibnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End>)]
pub(in crate::win) fn stretch_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, swidth, sheight, bits, info, usage, rop): (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End> {
    const API: &str = "StretchDIBits";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc.0)?;
    if matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(unsupported(API, Gdi32Case::MixedMonoAndColorBlt));
    }
    // 見出しを読む。
    let (src_width, src_height) = read_dib_header(ctx, API, info.get(), usage.0)?;
    let image_height = src_height.unsigned_abs();
    let success = image_height;
    // 幅か高さが 0 か負なら何もせず成功 (実機で測った — zero.dw・neg.dw)。
    if width.0 <= 0 || height.0 <= 0 {
        return Ok(Reply::Return(success));
    }
    let (sw, sh) = (i64::from(swidth.0), i64::from(sheight.0));
    if sw <= 0 || sh <= 0 {
        return Ok(Reply::Return(success));
    }
    let mode = target.dc.attributes.stretch;
    if mode > 4 {
        return Err(unsupported(API, Gdi32Case::StretchModeAbove4));
    }
    // 転送元の画素を上の行から並べて読む (走査線はメモリの先頭の行から数える)。
    // 大きさも位置もゲストの渡す値なので、32 ビットのメモリに収まらない組は読めない画素になる。
    let unreadable = || unsupported(API, Gdi32Case::UnreadablePixels);
    let row_bytes = src_width.checked_mul(4).ok_or_else(unreadable)?;
    let first = i64::from(ys.0);
    // 上から並ぶ DIB は、ys も上から数える (guest/ddbtops.golden の dibits)。
    let top_down = src_height < 0;
    let place = |value: i64| u32::try_from(value).map_err(|_| unreadable());
    let bytes = dib_rows(ctx, API, bits.get(), place(first)?, (place(sh)?, row_bytes))?;
    let column = |value: Option<i64>| value.and_then(|value| usize::try_from(value).ok()).ok_or_else(unreadable);
    let left = i64::from(xs.0);
    let columns = column(Some(left))?..column(left.checked_add(sw))?;
    if columns.end > crate::guest::host_len(src_width) {
        return Err(unreadable());
    }
    let placing = Placing::between((width.0.cast_unsigned(), height.0.cast_unsigned()), (swidth.0.cast_unsigned(), sheight.0.cast_unsigned()));
    let mut conversion = Conversion::of_memory(API, (Depth::Rgb32, &[]), (target.pixels.layout().depth(), target.pixels.palette()), placing);
    let mut row = Vec::with_capacity(columns.len());
    let mut pixels = Vec::with_capacity(columns.len().saturating_mul(column(Some(sh))?));
    let mut add = |line: &[u8]| -> Result<(), End> {
        let quads = line.as_chunks::<4>().0.get(columns.clone()).ok_or_else(unreadable)?;
        let raws = quads.iter().map(|quad| u32::from_le_bytes(*quad));
        if conversion.keeps(Mix::Same) {
            pixels.extend(raws);
            return Ok(());
        }
        row.clear();
        row.extend(raws);
        conversion.row(&row, &mut pixels)
    };
    let lines = bytes.chunks_exact(crate::guest::host_len(row_bytes).max(1));
    if top_down { lines.into_iter().try_for_each(&mut add)? } else { lines.rev().try_for_each(&mut add)? }
    // 転送先の矩形とパターン。
    let code = rop_code(rop.0);
    let (dx, dy) = target.dc.shift(API)?.point(x.0, y.0);
    let (dw, dh) = (i64::from(width.0), i64::from(height.0));
    let area = Area { left: dx, top: dy, right: dx.checked_add(dw).ok_or(state("矩形"))?, bottom: dy.checked_add(dh).ok_or(state("矩形"))? };
    let brush = selected_brush(ctx, &target.dc)?;
    let pat = pattern(ctx.dll(), API, brush, &target)?.ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?;
    if !uses_source(code) {
        fill(ctx, API, &target, area, brush, code)?;
        return Ok(Reply::Return(success));
    }
    let job = ScaledBlit { target: &target, area, pat: &pat, pixels: &pixels, sw, sh, dw, dh, mode, code };
    paint_scaled(ctx, &job)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素か見出しを読むために借りるか、帯を借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Span, Span, Coord, Coord, Number, Number, Va, Va, Number)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_di_bits_to_device(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, width, height, xs, ys, start, lines, bits, info, usage): (Hdc, Coord, Coord, Span, Span, Coord, Coord, Number, Number, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "SetDIBitsToDevice";
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let source = read_source(ctx, API, info.get(), usage.0)?;
    let scan = scan_lines((ys.0.cast_unsigned(), height.0), (start.0, lines.0));
    if width.0 == 0 || height.0 == 0 {
        return Ok(Reply::Return(scan.answer));
    }
    let span = source.layout.span(0, 0, source.layout.width()).ok_or(state("転送元の行"))?;
    let mut conversion = Conversion::of_memory(API, (source.layout.depth(), &source.palette), (target.pixels.layout().depth(), target.pixels.palette()), Placing::Copied);
    let (mut raws, mut values) = (Vec::new(), Vec::new());
    let (dx, dy) = target.dc.shift(API)?.point(x.0, y.0);
    let flipped = source.layout.top_down();
    if flipped && (start.0 != 0 || lines.0 != source.layout.height()) {
        return Err(unsupported(API, Gdi32Case::TopDownScanLines));
    }
    let mut scanline = scan.first;
    while scanline < scan.end {
        // 走査線 s の行は転送先の上から (ys+高さ-1-s) 番目。
        let from_top = ys.0.cast_unsigned().checked_add(height.0).and_then(|v| v.checked_sub(1)).and_then(|v| v.checked_sub(scanline)).ok_or(state("走査線"))?;
        let row_y = dy.checked_add(i64::from(from_top)).ok_or(state("行の位置"))?;
        let memory = buffer_row(scanline, (start.0, lines.0), flipped).ok_or(state("走査線"))?;
        let bytes = dib_rows(ctx, API, bits.get(), memory, (1, source.layout.stride()))?;
        let xoff = i64::from(xs.0);
        let w = i64::from(width.0);
        let area = Area { left: dx, top: row_y, right: dx.checked_add(w).ok_or(state("矩形"))?, bottom: row_y.checked_add(1).ok_or(state("矩形"))? };
        for part in target.clip.intersect(area).areas() {
            // 転送先の列 px の画素は、転送元の列 px - dx + xs。
            let column = |px: i64| px.checked_sub(dx).and_then(|c| c.checked_add(xoff)).ok_or(state("画素の位置"));
            let (first, end) = (column(part.left)?, column(part.right)?);
            let columns = u32::try_from(first).ok().zip(u32::try_from(end).ok());
            columns.and_then(|(first, end)| span.read_row(&bytes, 0, first..end, &mut raws)).ok_or(unsupported(API, Gdi32Case::BltOutsideSourceBitmap))?;
            values.clear();
            conversion.row(&raws, &mut values)?;
            replace(ctx, &target.pixels, *part, &Rows::packed(&values, values.len()))?;
        }
        scanline = scanline.checked_add(1).ok_or(state("走査線"))?;
    }
    Ok(Reply::Return(scan.answer))
}

/// SetDIBitsToDevice が写す走査線と答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScanLines {
    /// 返す数。
    pub(super) answer: u32,
    /// 写す最初の走査線。
    pub(super) first: u32,
    /// 写す終わりの走査線の次 (`first` 以下なら写さない)。
    pub(super) end: u32,
}

/// 画像の走査線 `ys` から `height` 本を、走査線 `start` から `lines` 本のバッファから写すときの走査線と答え。
///
/// # 契約
/// - 後: 答えは min(start+行数, ys+高さ) - start (0 未満なら 0) でバッファの行数以下、写す走査線は画像の範囲とバッファの範囲の両方に入る @kani(gdi_scan_lines) @test(sake::guests gditodev::the_default_host_matches_windows)
///
/// 篩型で絞らない: 走査線の番号はどの値でも (あふれは止める)
pub(super) fn scan_lines((ys, height): (u32, u32), (start, lines): (u32, u32)) -> ScanLines {
    let image_end = ys.cast_signed().checked_add(height.cast_signed()).and_then(|end| u32::try_from(end).ok()).unwrap_or(0);
    let end = start.saturating_add(lines).min(image_end);
    ScanLines { answer: end.saturating_sub(start), first: ys.max(start), end: ys.saturating_add(height).min(end) }
}

/// 走査線 `scanline` を持つ、走査線 `start` から `lines` 本のバッファのメモリの行。`flipped` は上の行から並ぶ画像。
///
/// # 契約
/// - 拒む: 走査線がバッファに無ければ `None`
/// - 後: 下の行から並ぶなら始めから、上の行から並ぶなら終わりから数えた行 @kani(gdi_scan_lines) @test(sake::guests dibdevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 走査線の番号はどの値でも (範囲の外は拒む)
pub(super) fn buffer_row(scanline: u32, (start, lines): (u32, u32), flipped: bool) -> Option<u32> {
    let row = scanline.checked_sub(start).filter(|row| *row < lines)?;
    if flipped { lines.checked_sub(1)?.checked_sub(row) } else { Some(row) }
}

/// メモリの DIB (SetDIBitsToDevice の転送元) の並びと色表。
struct SourceDib {
    /// 幅・高さ・形式と行の幅。
    layout: Layout,
    /// 色表 (8 ビット以下の形式だけ)。
    palette: Vec<Quad>,
}

/// SetDIBitsToDevice の転送元の見出しと色表を読む。
///
/// # 契約
/// - 拒む: 読めない、BITMAPINFOHEADER 以外、BI_RGB 以外の圧縮、8・24・32 以外のビット数、DIB_PAL_COLORS、並びを作れない大きさ、ビット数より多い色なら `End`
/// - 後: 転送元の並びと、8 ビットなら biClrUsed (0 なら 256) 個の色表 @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<SourceDib, End>)]
fn read_source(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, info: u32, usage: u32) -> Result<SourceDib, End> {
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO_HEADER).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let [bits_low, bits_high] = [14, 15].map(|at: usize| header.get(at).copied().unwrap_or(0));
    if header_word(&header, 0) != 40 {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(api, Gdi32Case::OtherCompression));
    }
    if usage != 0 {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let depth = match Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])) {
        Some(depth @ (Depth::Indexed8 | Depth::Rgb24 | Depth::Rgb32)) => depth,
        Some(Depth::Indexed1 | Depth::Indexed4 | Depth::Rgb555 | Depth::Rgb565) | None => return Err(unsupported(api, Gdi32Case::OtherBitCount)),
    };
    let layout = Layout::new(header_word(&header, 4).cast_signed(), header_word(&header, 8).cast_signed(), depth).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let palette = if depth == Depth::Indexed8 {
        let count = match header_word(&header, 32) {
            0 => FULL_TABLE,
            used if used <= FULL_TABLE => used,
            _ => return Err(unsupported(api, Gdi32Case::ColorsBeyondBitCount)),
        };
        let table = info.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
        tile::color_table(ctx, api, table, count)?
    } else {
        Vec::new()
    };
    Ok(SourceDib { layout, palette })
}

/// BITMAPINFOHEADER のバイト数。
const INFO_HEADER: usize = 40;
/// 8 ビットの DIB の色表の色の数。
const FULL_TABLE: u32 = 256;

/// DIB の見出しを読んで検査する (32 ビットの BI_RGB の BITMAPINFOHEADER)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<(u32, i32), End>)]
pub(super) fn read_dib_header(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, info: u32, usage: u32) -> Result<(u32, i32), End> {
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), 40).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let word = |at: usize| header.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes);
    if usize::try_from(word(0)) != Ok(40) {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    let depth = word(12) >> 16;
    let compression = word(16);
    if depth != 32 || compression != 0 {
        return Err(unsupported(api, Gdi32Case::Other32BitCompression));
    }
    if usage != 0 {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    Ok((word(4), word(8).cast_signed()))
}
