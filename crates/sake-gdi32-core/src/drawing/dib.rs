//! メモリの DIB からの転送: `StretchDIBits`・`SetDIBitsToDevice` (guest/gdistretch.golden・guest/gditodev.golden・guest/dibdevice.golden)。

#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_raster::gdi::map::Bits;
use sake_core::end::Broken;
use sake_geom::Size;
use sake_winapi::args::{Coord, Extent, Hdc, Number, RasterOp, Span};
use sake_winapi::guest::{Guest, Painting, Va};
use sake_winapi::step::{Answer, Halt};

use super::texts::Remembering;
use super::{device_point, draw_target, rop_code, selected_brush};
use crate::blt::{DibForm, INFO_HEADER, MemoryDib, Placing, Scaled, Scans, dib_form};
use crate::brushing::{self, calls::quads};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::state::Format;
use crate::stretch::Stretch;
use crate::surface::{Quad, uses_source};
use crate::canvas::{Pixels, Target};
use crate::tile::table_len;
use crate::transfer::{Cut, scan_lines, sized_area};

/// 画素を写す関数が引数のほかに借りるもの。
pub struct Blitting<'a> {
    /// オブジェクトと文字の覚えの表。
    pub table: &'a mut dyn Remembering,
    /// 画素を置くゲストのメモリ。
    pub memory: &'a mut dyn Painting,
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `len` バイトを読む。読めなければ見出しが読めないと扱う。
fn read(guest: &mut Guest<'_>, at: u32, len: usize) -> Result<Vec<u8>, Halt> {
    guest.read_vec(Va::new(at), len).map_err(|_fault| refused(Gdi32Case::UnreadableBitmapInfo))
}

/// 転送元の見出し (形は [`dib_form`]) と色表を読む。画素の番地は `bits`。
fn read_source(guest: &mut Guest<'_>, (info, usage): (u32, u32), bits: u32) -> Result<MemoryDib, Halt> {
    let mut header = [0; INFO_HEADER];
    guest.read_into(Va::new(info), &mut header).map_err(|_fault| refused(Gdi32Case::UnreadableBitmapInfo))?;
    let DibForm { layout, colors } = dib_form(&header, usage).map_err(refused)?;
    let palette: Vec<Quad> = if colors == 0 {
        Vec::new()
    } else {
        let table = info.checked_add(40).ok_or_else(|| refused(Gdi32Case::UnreadableBitmapInfo))?;
        quads(&read(guest, table, sake_num::host_len(table_len(colors)))?)
    };
    Ok(MemoryDib { layout, palette, bits })
}

/// 白黒の転送先を扱うか。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mono {
    Allowed,
    Refused,
}

/// 転送の始まり: 描く先、ゲストのメモリ、転送元。
struct Opened<'a> {
    target: Target,
    guest: Guest<'a>,
    source: MemoryDib,
}

/// DC `dc` の描く先と、番地 `info` の見出しと番地 `bits` の画素の転送元。
fn open<'a>(table: &dyn Table, (memory, process): (&'a mut dyn Painting, ProcessId), dc: Hdc, (info, usage, bits): (Va, Number, Va), mono: Mono) -> Result<Opened<'a>, Halt> {
    let target = draw_target(table, dc)?;
    if mono == Mono::Refused && matches!(&target.pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(refused(Gdi32Case::MixedMonoAndColorBlt));
    }
    let mut guest = Guest::new(memory, process);
    let source = read_source(&mut guest, (info.get(), usage.0), bits.get())?;
    Ok(Opened { target, guest, source })
}

/// `StretchDIBits`: メモリの DIB を伸縮して DC に写し、転送元の画像の高さ (絶対値) を返す。
///
/// 走査線はメモリの先頭の行から数える (下から並ぶ DIB は画像の下、上から並ぶ DIB は画像の上)。DC が NULL なら 0。
/// 幅か高さが 0 か負なら何もせず成功。
///
/// # Errors
///
/// 描けない DC、白黒の転送先、拒む形の DIB、読めない画素、4 より大きい伸縮の形、中空のブラシ。
pub fn stretch_di_bits(
    lent: Blitting<'_>,
    (dc, x, y, width, height, xs, ys, swidth, sheight, bits, info, usage, rop): (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp),
) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let Opened { target, mut guest, source } = open(lent.table, (&mut *lent.memory, lent.process), dc, (info, usage, bits), Mono::Refused)?;
    let success = Answer::new(source.layout.height());
    let (sw, sh) = (i64::from(swidth.0), i64::from(sheight.0));
    if width.0 <= 0 || height.0 <= 0 || sw <= 0 || sh <= 0 {
        return Ok(success);
    }
    let mode = target.dc.attributes.drawing_stretch().map_err(refused)?;
    if mode > 4 {
        return Err(refused(Gdi32Case::StretchModeAbove4));
    }
    let placing = Placing::of_scaled((width.0, height.0) != (swidth.0, sheight.0));
    let (from_x, from_y) = (Cut { from: xs.0.cast_unsigned(), len: swidth.0.cast_unsigned() }, Cut { from: ys.0.cast_unsigned(), len: sheight.0.cast_unsigned() });
    // 置き場は表から借り出し、描き終えたら戻す (止まった実行は置き場を残さなくてよい)。
    let mut scanned = std::mem::take(lent.table.scanned());
    source.picture(&mut guest, from_x, from_y, (&target.pixels, placing), &mut scanned).map_err(drawn)?;
    let code = rop_code(rop.0);
    let at = device_point(&target, x.0, y.0)?;
    let (dw, dh) = (i64::from(width.0), i64::from(height.0));
    let area = sized_area(at, Size { width: dw, height: dh }).ok_or(Halt::Broken(Broken::State("矩形")))?;
    let brush = selected_brush(lent.table, &target.dc)?;
    let pattern = brushing::pattern(lent.table, brush, &target)?.ok_or_else(|| refused(Gdi32Case::RopWithHollowBrush))?;
    if !uses_source(code) {
        brushing::fill(lent.table, &mut guest, &target, &target.clip.intersect(area), brush, code).map_err(drawn)?;
        *lent.table.scanned() = scanned;
        return Ok(success);
    }
    let stretch = Stretch { source: Size { width: sw, height: sh }, target: Size { width: dw, height: dh }, origin: at, mode };
    let job = Scaled { pixels: &scanned.pixels, stretch, source: source.layout.depth(), code };
    let copied = job.draw(lent.table, &mut guest, &target, area, &pattern).map_err(drawn)?;
    lent.memory.drew(copied);
    *lent.table.scanned() = scanned;
    Ok(success)
}

/// `SetDIBitsToDevice`: メモリの DIB を伸縮せず DC に写す。
///
/// 走査線は画像の下から数える。写す走査線は [ys, ys+高さ) と [start, start+行数) の両方に入るもので、バッファのメモリの行 j は
/// 走査線 start+j を持つ。戻り値は min(start+行数, ys+高さ) - start (0 未満なら 0)。DC が NULL なら 0。
///
/// # Errors
///
/// 描けない DC、拒む形の DIB、読めない画素、高さが負の画像の一部の走査線。
pub fn set_di_bits_to_device(
    lent: Blitting<'_>,
    (dc, x, y, width, height, xs, ys, start, lines, bits, info, usage): (Hdc, Coord, Coord, Span, Span, Coord, Coord, Number, Number, Va, Va, Number),
) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let Opened { target, mut guest, source } = open(lent.table, (&mut *lent.memory, lent.process), dc, (info, usage, bits), Mono::Allowed)?;
    let asked = Cut { from: ys.0.cast_unsigned(), len: height.0 };
    let buffer = Cut { from: start.0, len: lines.0 };
    let scan = scan_lines(asked, buffer);
    let answer = Answer::new(scan.answer);
    if width.0 == 0 || height.0 == 0 {
        return Ok(answer);
    }
    let to = device_point(&target, x.0, y.0)?;
    let scans = Scans { to, width: width.0, column: i64::from(xs.0), asked, buffer, lines: scan };
    let copied = source.copy(lent.table, &mut guest, &target, scans).map_err(drawn)?;
    lent.memory.drew(copied);
    Ok(answer)
}
