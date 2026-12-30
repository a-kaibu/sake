//! ビットマップの模様のブラシを作る関数: `CreatePatternBrush`・`CreateDIBPatternBrushPt` と、`CreateDIBPatternBrush` が
//! `GlobalLock` した後の詰めた DIB。
//!
//! 全て Windows 実機 (guest/bmpmake.golden と guest/gdipat.golden) で測った。模様は作ったときのビットマップの写しで、
//! 後でビットマップを変えても消しても変わらない。大きさはビットマップの大きさのまま (8x8 へ切らない)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::host_len;
use sake_winapi::args::{Hbitmap, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{BS_PATTERN, Cells, Painting, Tile, white_of};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::making::header_word;
use crate::measures::pixel_count;
use crate::state::{Bitmap, Dib};
use crate::surface::{Depth, Layout, Quad, from_raw, to_raw};
use crate::tile::{Table, after_table, color_entries, table_len};

/// `BITMAPINFOHEADER` の大きさ。
const HEADER_LEN: usize = 40;
/// `LOGBRUSH` の形 `BS_DIBPATTERN`。
const BS_DIBPATTERN: u32 = 5;
/// 色の表の使い方の `DIB_RGB_COLORS` と `BI_RGB`。
const DIB_RGB_COLORS: u32 = 0;
const BI_RGB: u32 = 0;
/// 色の表の使い方の、知らない値の始め (`DIB_PAL_INDICES` の 2 の次)。
const UNKNOWN_USAGE: u32 = 3;

/// 処理の関数が借りる状態。
pub trait Brushes {
    /// ビットマップの中身。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// 模様のブラシを登録する。オブジェクトが尽きれば `None`。
    fn add_tile(&mut self, tile: Tile) -> Option<Hgdi>;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Brushing<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Brushes,
    /// DIB を読むゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 色の表の `RGBQUAD` の並びを、並びの順の色にする。
#[must_use]
pub fn quads(bytes: &[u8]) -> Vec<Quad> {
    bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
}

/// 並び `layout` の画素 `bytes` の、上の行からの画素。画素が足りないか、色表の外の番号の画素があれば `None`。
/// 32 ビットの画素の値はそのまま (上の 8 ビットも)、他は色 (上の 8 ビットは 0)。
fn cells_of(bytes: &[u8], layout: Layout, palette: &[Quad]) -> Option<Painting> {
    let band = layout.band(0..layout.height())?;
    let white = white_of(layout.depth(), palette);
    let count = pixel_count(Size { width: layout.width(), height: layout.height() });
    let (mut words, mut whites) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let mut row = Vec::new();
    for y in 0..layout.height() {
        band.read_row(bytes, y, 0..layout.width(), &mut row)?;
        for raw in &row {
            let cell = if layout.depth() == Depth::Rgb32 { *raw } else { to_raw(from_raw(*raw, layout.depth(), palette)?, Depth::Rgb32, &[])? };
            words.push(cell);
            whites.push(Some(*raw) == white);
        }
    }
    Some(Painting { words, whites })
}

/// DIB セクション `dib` の画素の値を読む。
fn section_cells(guest: &mut Guest<'_>, dib: &Dib) -> Result<Painting, Halt> {
    let bytes = match guest.read_vec(dib.bits, host_len(dib.layout.bytes())) {
        Err(Halt::Fault(_)) => return Err(Halt::Broken(Broken::State("DIB のメモリを読めない"))),
        read => read?,
    };
    cells_of(&bytes, dib.layout, &dib.palette).ok_or_else(|| refused(Gdi32Case::PixelOutsideColorTable))
}

/// 模様を登録してハンドルを返す。
fn added(table: &mut dyn Brushes, tile: Tile) -> Result<Answer, Halt> {
    match table.add_tile(tile) {
        Some(handle) => Ok(Answer::new(handle.0)),
        None => Err(Halt::Exhausted(kome::Resource::Objects)),
    }
}

/// `CreatePatternBrush`: ビットマップの今の画素を写した模様のブラシを作る (DC に選んであるビットマップでも)。
/// ビットマップでなければ NULL。最後のエラーは変えない。
///
/// # Errors
///
/// 色表の外の番号の画素のある DIB セクションと、システムのカーソルの絵。オブジェクトが尽きれば上限。
pub fn create_pattern_brush(lent: Brushing<'_>, (bitmap,): (Hbitmap,)) -> Result<Answer, Halt> {
    let Brushing { table, mut guest } = lent;
    let tile = match table.bitmap(Hgdi(bitmap.0)) {
        None => return Ok(Answer::new(0)),
        Some(Bitmap::Artwork(_)) => return Err(refused(Gdi32Case::ArtworkPixels)),
        Some(Bitmap::Default) => Tile { width: 1, height: 1, cells: Cells::Mono(vec![false]), depth: Depth::Indexed1, style: BS_PATTERN },
        Some(Bitmap::Device(device)) => Tile::of_device(device),
        Some(Bitmap::Dib(dib)) => Tile { width: dib.layout.width(), height: dib.layout.height(), cells: Cells::Color(section_cells(&mut guest, dib)?), depth: dib.layout.depth(), style: BS_PATTERN },
    };
    added(table, tile)
}

/// 詰めた DIB `packed` の模様のブラシを作る。NULL か、知らない `usage` なら NULL。最後のエラーは変えない。
///
/// # Errors
///
/// `DIB_PAL_COLORS` と `DIB_PAL_INDICES`、読めない `BITMAPINFO` と画素、`BITMAPINFOHEADER` 以外の見出し、planes が 1 でない、
/// 知らないビット数、`BI_RGB` 以外の圧縮、作れない大きさ、ビット数の全てを超える色の数、色表の外の番号の画素。
/// オブジェクトが尽きれば上限。
pub fn packed_brush(mut lent: Brushing<'_>, (packed, usage): (Va, Number)) -> Result<Answer, Halt> {
    if packed.get() == 0 || usage.0 >= UNKNOWN_USAGE {
        return Ok(Answer::new(0));
    }
    if usage.0 != DIB_RGB_COLORS {
        return Err(refused(Gdi32Case::DibPalColors));
    }
    let header = refuse_fault(lent.guest.read_vec(packed, HEADER_LEN), Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(refused(Gdi32Case::OtherInfoHeader));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(refused(Gdi32Case::PlanesNotOne));
    }
    let depth = Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])).ok_or_else(|| refused(Gdi32Case::OtherBitCount))?;
    if header_word(&header, 16) != BI_RGB {
        return Err(refused(Gdi32Case::OtherCompression));
    }
    let size = Size { width: header_word(&header, 4).cast_signed(), height: header_word(&header, 8).cast_signed() };
    let layout = Layout::new(size, depth).ok_or_else(|| refused(Gdi32Case::DibBadSize))?;
    let count = color_entries(depth, header_word(&header, 32)).ok_or_else(|| refused(Gdi32Case::PackedColorsUsed))?;
    let table = packed.get().checked_add(40).ok_or_else(|| refused(Gdi32Case::UnreadableBitmapInfo))?;
    let colors = refuse_fault(lent.guest.read_vec(Va::new(table), host_len(table_len(count))), Gdi32Case::UnreadableBitmapInfo)?;
    let bits = after_table(Table { at: table, count }).ok_or_else(|| refused(Gdi32Case::UnreadablePixels))?;
    let bytes = refuse_fault(lent.guest.read_vec(Va::new(bits), host_len(layout.bytes())), Gdi32Case::UnreadablePixels)?;
    let cells = cells_of(&bytes, layout, &quads(&colors)).ok_or_else(|| refused(Gdi32Case::PixelOutsideColorTable))?;
    added(lent.table, Tile { width: layout.width(), height: layout.height(), cells: Cells::Color(cells), depth, style: BS_DIBPATTERN })
}
