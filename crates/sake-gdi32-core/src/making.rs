//! 装置のビットマップを作る関数の計算: 頼まれた大きさと形の読み方、行の画素の集め方、白黒で白になる色、DIB の見出しの向き。
//!
//! 全て Windows 実機 (guest/bmpmake.golden・guest/dibmono.golden・guest/gdifault.golden) で測った。gdi32 の関数は [`calls`]。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _, host_len};

use crate::mono::{Cells, stride as mono_stride};

pub use rows::{apply_mono_bits, apply_screen_bits, header_word};

pub mod calls;
mod rows;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 装置のビットマップの画素の数の上限 (4096 × 4096)。
const MAX_PIXELS: u32 = 1 << 24;
/// 見出しの高さの位置。
const HEIGHT: usize = 8;

/// 頼まれた大きさの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extents {
    /// 標準の 1x1 のビットマップ。
    Stock,
    /// 作れない大きさ。
    Negative,
    /// 幅と高さ。
    Made(Size<u32>),
}

/// 幅と高さの引数の読み方。
///
/// # 契約
/// - 後: どちらかが 0 なら `Stock`、どちらかが符号つきで負なら `Negative`、他は幅と高さ @kani(gdi_bitmap_size) @test(a_size_is_stock_negative_or_made)
#[must_use]
pub const fn extent(size: Size<u32>) -> Extents {
    if size.width == 0 || size.height == 0 {
        Extents::Stock
    } else if size.width.cast_signed() < 0 || size.height.cast_signed() < 0 {
        Extents::Negative
    } else {
        Extents::Made(size)
    }
}

/// planes とビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// planes。
    pub planes: u32,
    /// 一画素のビット数。
    pub bits: u32,
}

/// 測っていない planes とビット数の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// planes とビット数のビットマップの画素の持ち方。
///
/// # 契約
/// - 拒む: 測っていない組 (planes が 2 以上か、ビット数が 0・1・32 でない) なら `Err` @test(only_measured_shapes_are_made)
/// - 後: planes とビット数がどちらも 1 以下なら白黒、1 と 32 なら 32 ビット、0 と 32 は作れず `None` @kani(gdi_bitmap_format) @test(only_measured_shapes_are_made)
pub const fn format_of(shape: Shape) -> Result<Option<Cells>, Unmeasured> {
    match (shape.planes, shape.bits) {
        (0 | 1, 0 | 1) => Ok(Some(Cells::Mono)),
        (1, 32) => Ok(Some(Cells::Screen)),
        (0, 32) => Ok(None),
        _ => Err(Unmeasured),
    }
}

/// 持ち方 `cells` の、行の画素に要るバイト数 (16 ビットへ揃えた長さ)。
///
/// # 契約
/// - 後: 白黒は [`mono_stride`]、32 ビットは幅の 4 倍 (あふれは飽和) @test(a_row_is_as_long_as_its_cells)
#[must_use]
pub const fn row_bytes(cells: Cells, width: u32) -> u32 {
    match cells {
        Cells::Mono => mono_stride(width),
        Cells::Screen => width.saturating_mul(4),
    }
}

/// 大きさ `size` のビットマップの画素の数。
///
/// # 契約
/// - 拒む: 4096 × 4096 より多ければ `None` @test(the_pixel_count_is_bounded)
/// - 後: 幅 × 高さ @test(the_pixel_count_is_bounded)
#[must_use]
pub const fn pixel_count(size: Size<u32>) -> Option<u32> {
    let count = size.width.saturating_mul(size.height);
    if count > MAX_PIXELS { None } else { Some(count) }
}

/// ゲストの画素の行の並び: `stride` バイトおきの `height` 行で、行の始めの `used` バイトが画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    /// 行の幅。
    pub stride: u32,
    /// 行の中の画素のバイト数。
    pub used: u32,
    /// 行の数。
    pub height: u32,
}

impl Lines {
    /// 読むバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅 × 行の数 (あふれは飽和) @test(the_rows_are_gathered_without_padding)
    #[must_use]
    pub const fn whole(self) -> u32 {
        self.stride.saturating_mul(self.height)
    }

    /// 読んだ中身 `bytes` の、詰め物を除いた画素。
    ///
    /// # 契約
    /// - 拒む: 画素に足りない行があれば `None` @test(the_rows_are_gathered_without_padding)
    /// - 後: 行の順に、各行の始めの `used` バイト @test(the_rows_are_gathered_without_padding)
    #[must_use]
    pub fn gather(self, bytes: &[u8]) -> Option<Vec<u8>> {
        let used = host_len(self.used);
        let mut rows = Vec::new();
        for row in bytes.chunks(host_len(self.stride).max(1)) {
            rows.extend_from_slice(row.get(..used)?);
        }
        Some(rows)
    }
}

/// BITMAP の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    /// 幅と高さ。
    pub size: Size<u32>,
    /// 行の幅。
    pub stride: u32,
    /// planes (下の 16 ビット)。
    pub planes: u32,
    /// 画素の番地。
    pub data: u32,
}

impl Fields {
    /// BITMAP のバイト列を読む。届かない欄は 0。
    ///
    /// # 契約
    /// - 後: バイト 4・8・12・16・20 の語 (planes は下の 16 ビットだけ) @test(the_fields_are_read_from_their_words)
    #[must_use]
    pub fn read(bytes: &[u8]) -> Fields {
        let word = |at: usize| sake_raster::pixels::read_le(bytes, sake_geom::Span { start: at, len: 4 }).absent(Absent::PastEnd, 0);
        Fields { size: Size { width: word(4), height: word(8) }, stride: word(12), planes: word(16) & 0xFFFF, data: word(20) }
    }
}

/// BITMAP の行の幅と、入れる画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 行の幅 (バイト)。
    pub stride: u32,
    /// 画素の数。
    pub width: u32,
    /// 一画素のビット数。
    pub bits: u32,
}

/// BITMAP の行の幅を受けるか。
///
/// # 契約
/// - 後: 0 でない偶数で、画素に足りれば真 @kani(gdi_bitmap_stride) @test(a_stride_must_be_even_and_wide_enough)
#[must_use]
pub fn whole_rows(row: Row) -> bool {
    row.stride != 0 && row.stride.is_multiple_of(2) && u64::from(row.width).saturating_mul(u64::from(row.bits)) <= u64::from(row.stride).saturating_mul(8)
}

/// 色表 `table` (4 バイトずつの青・緑・赤) のうち、白黒のビットマップで白になる番号。
///
/// # 契約
/// - 後: 白に最も近い (差の二乗の和が最も小さい) 番号で、同じなら前の番号。空なら 0 @kani(gdi_mono_white) @test(the_whitest_is_the_first_of_the_closest_to_white)
#[must_use]
pub fn whitest(table: &[[u8; 4]]) -> usize {
    let mut least = u32::MAX;
    let mut found = 0;
    for (index, [blue, green, red, _]) in table.iter().enumerate() {
        let mut far = 0u32;
        for value in [blue, green, red] {
            far = far.wrapping_add(u32::from(!*value).wrapping_mul(u32::from(!*value)));
        }
        if far < least {
            least = far;
            found = index;
        }
    }
    found
}

/// `bytes` の終わりの `table` バイトの色表を、[`whitest`] の番号だけを白、他を黒にする。
///
/// # 契約
/// - 後: 色表の前は変えない @test(only_the_whitest_entry_stays_white)
pub fn whiten_table(bytes: &mut [u8], table: usize) {
    let start = bytes.len().saturating_sub(table);
    let Some(entries) = bytes.get_mut(start..) else { return };
    let entries = entries.as_chunks_mut::<4>().0;
    let white = whitest(entries);
    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = if index == white { [0xFF; 4] } else { [0; 4] };
    }
}

/// 上から下の DIB の見出しなら、高さを正にした見出しと真。
///
/// # 契約
/// - 拒む: 高さの欄に届かないか、符号を替えられない高さなら `None` @test(a_top_down_header_is_turned_upright)
/// - 後: 高さが負なら符号を替えた見出しと真、他は見出しのままと偽 @kani(gdi_upright_header) @test(a_top_down_header_is_turned_upright)
#[must_use]
pub fn upright(mut head: Vec<u8>) -> Option<(Vec<u8>, bool)> {
    let field = head.get_mut(HEIGHT..)?.first_chunk_mut::<4>()?;
    let height = i32::from_le_bytes(*field);
    if height < 0 {
        *field = height.checked_neg()?.to_le_bytes();
    }
    Some((head, height < 0))
}
