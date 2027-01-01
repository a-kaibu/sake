//! GDI のビットマップの画素と色表から、絵の行と色表を作る (guest/gdiphfb.golden)。

use sake_num::host_len;
use sake_raster::color::Quad;

/// GDI のビットマップから作った絵の印の、画素の並びによらない分 (読むだけ、実際の画素の大きさ、色の空間は RGB ほか)。
pub const HANDLE_FLAGS: u32 = 0x0005_2010;

/// [`HANDLE_FLAGS`] のうち、流れから読んだ絵の印には無い分。
const HANDLE_ONLY: u32 = 0x0004_0000;

/// 画素を写して書く前の絵の印と、画素の並びの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    /// 今の絵の印。
    pub kept: u32,
    /// 画素の並びの印。
    pub plain: u32,
}

/// 分け合う画素を写して書いた絵の印。GDI のビットマップから作った絵は、画素の並びの印になる。他の絵は変わらない。
///
/// # 契約
/// - 後: `kept` が GDI のビットマップだけの印を持てば `plain`、他は `kept` @proptest(sake_gdiplus_rules::pixel::tests::only_a_handle_image_loses_its_flags_on_a_split)
#[must_use]
pub const fn split_flags(Flags { kept, plain }: Flags) -> u32 {
    if kept & HANDLE_ONLY == 0 { kept } else { plain }
}

/// 色の番号の画素の並びの深さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 1 ビット。
    One,
    /// 4 ビット。
    Four,
    /// 8 ビット。
    Eight,
}

impl Depth {
    /// 色表の色の数。
    ///
    /// # 契約
    /// - 後: 2 のビット数乗 @proptest(sake_gdiplus_rules::pixel::tests::a_color_table_is_filled_with_black)
    #[must_use]
    pub const fn colors(self) -> usize {
        match self {
            Depth::One => 2,
            Depth::Four => 16,
            Depth::Eight => 256,
        }
    }
}

/// 一行の長さ (バイト) と、そのうち画素が使うビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 絵の行の幅 (バイト)。
    pub stride: usize,
    /// 画素が使うビット数 (幅 × 1 画素のビット数)。
    pub used: u32,
}

/// DIB の色表 `table` から作る、`depth` ビットの絵の色表の色 (ARGB)。全部で 2 の `depth` 乗個で、表に無い分は黒。
///
/// # 契約
/// - 後: 個数は 2 の `depth` 乗、`i` 番は表の `i` 番の色で不透明、表より後は黒 @proptest(sake_gdiplus_rules::pixel::tests::a_color_table_is_filled_with_black)
#[must_use]
pub fn indexed_colors(table: &[Quad], depth: Depth) -> Vec<u32> {
    let count = depth.colors();
    let mut colors = Vec::with_capacity(count);
    colors.extend(table.iter().take(count).map(|quad| u32::from_le_bytes([quad.blue, quad.green, quad.red, u8::MAX])));
    colors.resize(count, u32::from_le_bytes([0, 0, 0, u8::MAX]));
    colors
}

/// 読んだ行 `given` を絵の行にする。長さは `row.stride` で、画素の使わないビットと余りのバイトは 0。
///
/// # 契約
/// - 後: 長さは `row.stride`、先の `row.used` ビット (上のビットから) は `given` のまま、残りは 0 @proptest(sake_gdiplus_rules::pixel::tests::a_row_keeps_only_the_used_bits)
#[must_use]
pub fn padded_row(given: &[u8], row: Row) -> Vec<u8> {
    let whole = host_len(row.used.div_ceil(8)).min(row.stride);
    let mut line = vec![0; row.stride];
    for (to, from) in line.iter_mut().zip(given.iter().take(whole)) {
        *to = *from;
    }
    let spare = row.used % 8;
    if spare != 0
        && let Some(last) = line.get_mut(host_len(row.used / 8))
    {
        *last &= !u8::MAX.wrapping_shr(spare);
    }
    line
}
