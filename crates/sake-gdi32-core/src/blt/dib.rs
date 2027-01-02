//! ゲストのメモリの DIB (StretchDIBits と SetDIBitsToDevice の転送元) の見出しと、画素を転送先の形式にして読むことと写すこと。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Conversion, Placing, Scanned, broken, refused, replace};
use crate::canvas::{Canvas, Pixels, Target};
use crate::cases::Gdi32Case;
use crate::rows::Rows;
use crate::surface::{Area, Band, Depth, Layout, Quad};
use crate::transfer::{Columns, Cut, DibRows, ScanLines, buffer_row, sized_area};

/// BITMAPINFOHEADER のバイト数。
pub const INFO_HEADER: usize = 40;
/// 8 ビットの DIB の色表の色の数。
const FULL_TABLE: u32 = 256;
/// BI_RGB。
const BI_RGB: u32 = 0;

/// 見出しから読む転送元の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DibForm {
    /// 幅・高さ・形式と行の幅。
    pub layout: Layout,
    /// 見出しの後に続く色表の色の数 (8 ビット以下の形式だけ、他は 0)。
    pub colors: u32,
}

/// BITMAPINFOHEADER と色の使い方 `usage` から転送元の形を読む。
///
/// # Errors
///
/// BITMAPINFOHEADER 以外、BI_RGB 以外の圧縮、DIB_RGB_COLORS でない使い方、8・24・32 以外のビット数、並びを作れない大きさ、
/// ビット数より多い色。
pub fn dib_form(header: &[u8; INFO_HEADER], usage: u32) -> Result<DibForm, Gdi32Case> {
    let (words, _) = header.as_chunks::<4>();
    let word = |at: usize| words.get(at).map(|word| u32::from_le_bytes(*word)).absent(Absent::PastEnd, 0);
    let [.., bits_low, bits_high] = word(3).to_le_bytes();
    if word(0) != 40 {
        return Err(Gdi32Case::OtherInfoHeader);
    }
    if word(4) != BI_RGB {
        return Err(Gdi32Case::OtherCompression);
    }
    if usage != 0 {
        return Err(Gdi32Case::DibPalColors);
    }
    let depth = match Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])) {
        Some(depth @ (Depth::Indexed8 | Depth::Rgb24 | Depth::Rgb32)) => depth,
        Some(Depth::Indexed1 | Depth::Indexed4 | Depth::Rgb555 | Depth::Rgb565) | None => return Err(Gdi32Case::OtherBitCount),
    };
    let size = Size { width: word(1).cast_signed(), height: word(2).cast_signed() };
    let layout = Layout::new(size, depth).ok_or(Gdi32Case::DibBadSize)?;
    let colors = if depth == Depth::Indexed8 {
        match word(8) {
            0 => FULL_TABLE,
            used if used <= FULL_TABLE => used,
            _ => return Err(Gdi32Case::ColorsBeyondBitCount),
        }
    } else {
        0
    };
    Ok(DibForm { layout, colors })
}

/// SetDIBitsToDevice の写し方。
#[derive(Clone, Copy, Debug)]
pub struct Scans {
    /// 転送先の矩形の左上 (装置の座標)。
    pub to: Point<i64>,
    /// 転送先の幅。
    pub width: u32,
    /// 転送元の始まりの列。
    pub column: i64,
    /// 画像の走査線の範囲。
    pub asked: Cut,
    /// バッファの持つ走査線の範囲。
    pub buffer: Cut,
    /// 写す走査線。
    pub lines: ScanLines,
}

/// ゲストのメモリの DIB。
#[derive(Clone, Debug)]
pub struct MemoryDib {
    /// 幅・高さ・形式と行の幅。
    pub layout: Layout,
    /// 色表 (8 ビット以下の形式だけ)。
    pub palette: Vec<Quad>,
    /// 画素の先頭の番地。
    pub bits: u32,
}

impl MemoryDib {
    /// メモリの `row` 行目から `count` 行を一度に読む。
    fn rows(&self, guest: &mut Guest<'_>, row: u32, count: u32, bytes: &mut Vec<u8>) -> Result<(), Halt> {
        let unreadable = || refused(Gdi32Case::UnreadablePixels);
        let rows = DibRows { row, count, stride: self.layout.stride() };
        let at = rows.address(self.bits).ok_or_else(unreadable)?;
        // 全体を読んで上書きするので、前の中身は消さない。
        bytes.resize(rows.bytes().ok_or_else(unreadable)?, 0);
        guest.read_into(Va::new(at), bytes).map_err(|halt| if matches!(halt, Halt::Fault(_)) { unreadable() } else { halt })
    }

    /// 転送元の一行の全体を読む帯と、転送先 `target` の値への変換。
    fn reader<'a>(&'a self, target: &'a Pixels, placing: Placing) -> Result<(Band, Conversion<'a>), Halt> {
        let span = self.layout.span(0, 0..self.layout.width()).ok_or(broken("転送元の行"))?;
        Ok((span, Conversion::of_memory((self.layout.depth(), &self.palette), (target.layout().depth(), target.palette()), placing)))
    }

    /// 列 `columns` と行 `lines` の矩形の画素を、上の行から `dest` の形式の値にする。行はメモリの先頭の行から数える (下から並ぶ
    /// DIB は画像の下、上から並ぶ DIB は画像の上。guest/ddbtops.golden の dibits)。画素は `scanned.pixels` に置く。
    ///
    /// # Errors
    ///
    /// 画像の外の矩形、読めない画素、[`Conversion::row`] の誤り。
    pub fn picture(&self, guest: &mut Guest<'_>, columns: Cut, lines: Cut, (dest, placing): (&Pixels, Placing), scanned: &mut Scanned) -> Result<(), Halt> {
        let outside = || refused(Gdi32Case::BltOutsideSourceBitmap);
        let (span, mut conversion) = self.reader(dest, placing)?;
        let across = columns.range().ok_or_else(outside)?;
        if lines.range().is_none_or(|rows| rows.end > self.layout.height()) {
            return Err(outside());
        }
        let Scanned { bytes, raws, pixels } = scanned;
        self.rows(guest, lines.from, lines.len, bytes)?;
        pixels.clear();
        let same = conversion.keeps(super::Mix::Same);
        // 読めた画像の内側だけを予約する。上限は bytes の長さで、ゲストの指定した幅をそのまま使わない。
        if same && self.layout.depth() == Depth::Rgb32 && across.end <= self.layout.width()
            && let Some(count) = sake_num::host_len(columns.len).checked_mul(sake_num::host_len(lines.len))
            && count <= bytes.len() / 4
        {
            pixels.reserve_exact(count);
        }
        let mut add = |line: &[u8]| -> Result<(), Halt> {
            if same {
                return span.append_row(line, 0, across.clone(), pixels).ok_or_else(outside);
            }
            span.read_row(line, 0, across.clone(), raws).ok_or_else(outside)?;
            conversion.row(raws, pixels)
        };
        let stride = sake_num::host_len(self.layout.stride()).max(1);
        let memory = bytes.chunks_exact(stride);
        if self.layout.top_down() { memory.into_iter().try_for_each(&mut add) } else { memory.rev().try_for_each(&mut add) }
    }

    /// 走査線を一本ずつ読んで、転送先の clip の中へ伸縮せずに写し、写した画素の数を返す。走査線 s の行は転送先の上から
    /// (ys+高さ-1-s) 番目。
    ///
    /// # Errors
    ///
    /// 高さが負の画像の一部の走査線、画像の外の列、読めない画素。
    pub fn copy(&self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, scans: Scans) -> Result<u64, Halt> {
        let Scans { to, width, column: start_column, asked, buffer, lines } = scans;
        let (span, mut conversion) = self.reader(&target.pixels, Placing::Copied)?;
        let flipped = self.layout.top_down();
        if flipped && (buffer.from != 0 || buffer.len != self.layout.height()) {
            return Err(refused(Gdi32Case::TopDownScanLines));
        }
        let (mut bytes, mut raws, mut values) = (Vec::new(), Vec::new(), Vec::new());
        let mut copied = 0u64;
        for scanline in lines.first..lines.end {
            let from_top = asked.from_top(scanline).ok_or(broken("走査線"))?;
            let row_y = to.y.checked_add(i64::from(from_top)).ok_or(broken("行の位置"))?;
            let memory = buffer_row(scanline, buffer, flipped).ok_or(broken("走査線"))?;
            self.rows(guest, memory, 1, &mut bytes)?;
            let area: Area = sized_area(sake_raster::geom::Point { x: to.x, y: row_y }, sake_raster::geom::Size { width: i64::from(width), height: 1 }).ok_or(broken("矩形"))?;
            for part in target.clip.intersect(area).areas() {
                // 転送先の列 px の画素は、転送元の列 px - dx + xs。
                let source = |px: i64| Columns { left: to.x, start: start_column }.source(px).ok_or(broken("画素の位置"));
                let (first, end) = (source(part.left)?, source(part.right)?);
                let across = u32::try_from(first).ok().zip(u32::try_from(end).ok());
                across.and_then(|(first, end)| span.read_row(&bytes, 0, first..end, &mut raws)).ok_or(refused(Gdi32Case::BltOutsideSourceBitmap))?;
                values.clear();
                conversion.row(&raws, &mut values)?;
                copied = copied.saturating_add(replace(canvas, guest, &target.pixels, *part, &Rows::packed(&values, values.len()))?);
            }
        }
        Ok(copied)
    }
}
