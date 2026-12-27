//! D3DXSaveSurfaceToFileInMemory と D3DXSaveTextureToFileInMemory が作る画像ファイル (guest/d3dxsave.golden)。
//!
//! 受けるのは行の間を詰めた上から並ぶ画素で、どの形式をどう直すかは入れ物ごとに違う。BMP (DIB も同じ) と DDS は面の形式のバイトを
//! そのまま置き、TGA は 8 ビットの BGR か BGRA に順序ディザで直す。

use sake_geom::Size;
use sake_num::Clamped as _;

use crate::address::Rows;
use crate::dxt::Codec;
use crate::load::{At, Format, Precision, bias};

/// 書くファイルの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// BMP と DIB。
    Bmp,
    /// TGA。
    Tga,
    /// DDS。
    Dds,
}

impl Container {
    /// D3DXIMAGE_FILEFORMAT の値の入れ物。移していない値は無い。
    ///
    /// # 契約
    /// - 後: BMP (0) と DIB (6)、TGA (2)、DDS (4) @test(containers_of_the_file_formats)
    #[must_use]
    pub const fn of(file_format: u32) -> Option<Self> {
        match file_format {
            0 | 6 => Some(Self::Bmp),
            2 => Some(Self::Tga),
            4 => Some(Self::Dds),
            _ => None,
        }
    }
}

/// 読む面の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 画素ごとの形式。
    Plain(Format),
    /// 4×4 の塊の形式。
    Blocks(Codec),
}

impl Source {
    /// D3DFORMAT の形式。移していない値は無い。
    ///
    /// # 契約
    /// - 後: DDS の画素の欄を持つ十の形式か DXT1 から DXT5 @test(rows_of_a_source)
    #[must_use]
    pub fn of(code: u32) -> Option<Self> {
        match Codec::from_code(code) {
            Some(codec) => Some(Self::Blocks(codec)),
            None => Format::from_code(code).filter(|format| pixels(*format).is_some()).map(Self::Plain),
        }
    }

    /// 大きさ `size` の面の、行の並び。行の間は `pitch`。
    ///
    /// # 契約
    /// - 後: 一行は画素か塊の列のバイト数で、塊の形式の行は 4 画素ごと @test(rows_of_a_source)
    #[must_use]
    pub const fn rows(self, size: Size<u32>, pitch: u32) -> Rows {
        match self {
            Self::Plain(format) => Rows { pitch, line: format.row_bytes(size.width), height: size.height },
            Self::Blocks(codec) => Rows { pitch, line: codec.row_bytes(size.width), height: size.height.div_ceil(crate::dxt::SIDE) },
        }
    }
}

/// 行の間の空いた並び `bytes` を詰める。
///
/// # 契約
/// - 後: 行ごとの一行分を上から並べたもの @test(packing_drops_the_gaps)
#[must_use]
pub fn packed(rows: Rows, bytes: &[u8]) -> Vec<u8> {
    let line = usize::clamped(rows.line);
    bytes.chunks(usize::clamped(rows.pitch).max(1)).take(usize::clamped(rows.height)).flat_map(|row| row.iter().take(line).copied()).collect()
}

/// 塊の画素を、BMP と TGA にする A8R8G8B8 の行にする。`control` は x87 の制御語。
///
/// # 契約
/// - 後: 大きさの画素数の四倍のバイト。塊が足りなければ無い @test(unpacked_blocks_fill_the_size)
#[must_use]
pub fn unpacked(codec: Codec, level: Level<'_>, control: u16) -> Option<Vec<u8>> {
    let width = level.size.width;
    let colors = crate::dxt::decode(codec, level.rows, level.size, control)?;
    let mut rows = Vec::with_capacity(colors.len().saturating_mul(4));
    for (y, row) in (0u32..).zip(colors.chunks(usize::clamped(width).max(1))) {
        for (x, color) in (0u32..).zip(row) {
            rows.extend(Format::A8R8G8B8.encode(*color, bias(true, At { x, y, z: 0 }, width), Precision::Double).into_iter().take(4));
        }
    }
    Some(rows)
}

/// 書く段の画素。
#[derive(Clone, Copy, Debug)]
pub struct Level<'a> {
    /// 大きさ。
    pub size: Size<u32>,
    /// 行の間を詰めた、上の行からの画素。
    pub rows: &'a [u8],
}

/// BMP の画素の置き方。
struct Layout {
    /// 一画素のビット数。
    bits: u16,
    /// 赤・緑・青・アルファの桁。無ければ BI_RGB。
    masks: &'static [u32],
}

const fn layout(format: Format) -> Option<Layout> {
    let (bits, masks): (u16, &[u32]) = match format {
        Format::A8R8G8B8 | Format::X8R8G8B8 => (32, &[]),
        Format::X1R5G5B5 => (16, &[]),
        Format::R5G6B5 => (16, &[0xF800, 0x07E0, 0x001F]),
        Format::A1R5G5B5 => (16, &[0x7C00, 0x03E0, 0x001F, 0x8000]),
        Format::A4R4G4B4 => (16, &[0x0F00, 0x00F0, 0x000F, 0xF000]),
        // d3dx は A8 を A8R3G3B2 の 16 ビットにする (色は 0)。
        Format::A8 => (16, &[0x00E0, 0x001C, 0x0003, 0xFF00]),
        Format::A8L8 => (16, &[0x00FF, 0x00FF, 0x00FF, 0xFF00]),
        Format::L8 => (8, &[]),
        Format::A2B10G10R10 => (32, &[0x0000_03FF, 0x000F_FC00, 0x3FF0_0000, 0xC000_0000]),
        Format::R8G8B8 | Format::X4R4G4B4 | Format::A8B8G8R8 | Format::X8B8G8R8 | Format::L16 | Format::A16B16G16R16 | Format::A2R10G10B10 => return None,
    };
    Some(Layout { bits, masks })
}

fn words(to: &mut Vec<u8>, values: &[u32]) {
    to.extend(values.iter().flat_map(|value| value.to_le_bytes()));
}

fn length(value: usize) -> u32 {
    u32::clamped(value)
}

/// 一行のバイト数。
fn line(format: Format, width: u32) -> usize {
    usize::clamped(format.row_bytes(width))
}

/// `level` の BMP ファイル。移していない形式は無い。
///
/// # 契約
/// - 前: `level.rows` は大きさの画素 @caller
/// - 後: 下の行から並べて行を 4 の倍数にし、終わりに 0 を二つ足した、大きさの欄が全体の長さのファイル @test(a_bitmap_says_its_length)
#[must_use]
pub fn bmp(format: Format, level: Level<'_>) -> Option<Vec<u8>> {
    let Layout { bits, masks } = layout(format)?;
    let Size { width, height } = level.size;
    let palette: Vec<u32> = if bits == 8 { (0u32..256).map(|value| value.saturating_mul(0x0001_0101)).collect() } else { Vec::new() };
    let header = 40usize.saturating_add(masks.len().saturating_mul(4));
    let offset = header.saturating_add(14).saturating_add(palette.len().saturating_mul(4));
    // 行は画素のビット数の長さを 4 の倍数にする。A8 は一画素一バイトの値を 16 ビットの画素の上のバイトに置く。
    let stored = usize::clamped(width).saturating_mul(usize::clamped(u32::from(bits / 8))).saturating_add(3) & !3;
    let line = line(format, width);
    let total = offset.saturating_add(stored.saturating_mul(usize::clamped(height))).saturating_add(2);
    let mut file = b"BM".to_vec();
    words(&mut file, &[length(total), 0, length(offset), length(header), width, height]);
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&bits.to_le_bytes());
    words(&mut file, &[if masks.is_empty() { 0 } else { 3 }, 0, 2834, 2834, 0, 0]);
    words(&mut file, masks);
    words(&mut file, &palette);
    for row in level.rows.chunks_exact(line.max(1)).rev() {
        let end = file.len().saturating_add(stored);
        if format == Format::A8 {
            file.extend(row.iter().flat_map(|value| [0, *value]));
        } else {
            file.extend_from_slice(row);
        }
        file.resize(end, 0);
    }
    file.resize(total, 0);
    Some(file)
}

/// `level` の TGA ファイル。
///
/// # 契約
/// - 前: `level.rows` は大きさの画素 @caller
/// - 後: 上の行から並べた、アルファを持つ形式は 32 ビットで持たない形式は 24 ビットの非圧縮のファイル @test(a_targa_holds_every_pixel)
#[must_use]
pub fn tga(format: Format, level: Level<'_>) -> Vec<u8> {
    const ID: &[u8] = b"Saved by D3DX";
    let Size { width, height } = level.size;
    let alpha = matches!(format, Format::A8R8G8B8 | Format::A1R5G5B5 | Format::A4R4G4B4 | Format::A8 | Format::A8L8 | Format::A2B10G10R10);
    let (depth, held, descriptor) = if alpha { (32u8, 4usize, 0x28u8) } else { (24, 3, 0x20) };
    let mut file = vec![13, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    for side in [width, height] {
        let [low, high, ..] = side.to_le_bytes();
        file.extend_from_slice(&[low, high]);
    }
    file.extend_from_slice(&[depth, descriptor]);
    file.extend_from_slice(ID);
    let pixel = usize::clamped(format.bytes());
    for (y, row) in (0u32..).zip(level.rows.chunks_exact(line(format, width).max(1))) {
        for (x, texel) in (0u32..).zip(row.chunks_exact(pixel)) {
            let color = format.decode(texel);
            let made = Format::A8R8G8B8.encode(color, bias(true, At { x, y, z: 0 }, width), Precision::Double);
            file.extend(made.into_iter().take(held));
        }
    }
    file
}

/// DDS の画素の形式の欄。
struct Pixels {
    flags: u32,
    fourcc: u32,
    bits: u32,
    masks: [u32; 4],
}

const fn pixels(format: Format) -> Option<Pixels> {
    const RGB: u32 = 0x40;
    const ALPHA: u32 = 0x41;
    let (flags, bits, masks) = match format {
        Format::A8R8G8B8 => (ALPHA, 32, [0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
        Format::X8R8G8B8 => (RGB, 32, [0x00FF_0000, 0xFF00, 0xFF, 0]),
        Format::R5G6B5 => (RGB, 16, [0xF800, 0x07E0, 0x001F, 0]),
        Format::X1R5G5B5 => (RGB, 16, [0x7C00, 0x03E0, 0x001F, 0]),
        Format::A1R5G5B5 => (ALPHA, 16, [0x7C00, 0x03E0, 0x001F, 0x8000]),
        Format::A4R4G4B4 => (ALPHA, 16, [0x0F00, 0x00F0, 0x000F, 0xF000]),
        Format::A8 => (0x02, 8, [0, 0, 0, 0xFF]),
        Format::L8 => (0x0002_0000, 8, [0xFF, 0, 0, 0]),
        Format::A8L8 => (0x0002_0001, 16, [0x00FF, 0, 0, 0xFF00]),
        Format::A2B10G10R10 => (ALPHA, 32, [0x3FF0_0000, 0x000F_FC00, 0x0000_03FF, 0xC000_0000]),
        Format::R8G8B8 | Format::X4R4G4B4 | Format::A8B8G8R8 | Format::X8B8G8R8 | Format::L16 | Format::A16B16G16R16 | Format::A2R10G10B10 => return None,
    };
    Some(Pixels { flags, fourcc: 0, bits, masks })
}

/// DDS にする画素の形式。
#[derive(Clone, Copy, Debug)]
pub enum Stored {
    /// 画素ごとの形式。
    Plain(Format),
    /// 4×4 の塊の形式の FourCC。
    Blocks(u32),
}

/// `levels` を大きい段から並べた DDS ファイル。移していない形式か段が無ければ無い。
///
/// # 契約
/// - 前: 各段の `rows` はその大きさの画素か塊 @caller
/// - 後: 128 バイトの先頭の後に段の中身をそのまま並べたファイル。段が二つ以上なら段の数と旗を書く @test(a_surface_file_keeps_every_level)
#[must_use]
pub fn dds(format: Stored, levels: &[Level<'_>]) -> Option<Vec<u8>> {
    let Pixels { flags, fourcc, bits, masks } = match format {
        Stored::Plain(format) => pixels(format)?,
        Stored::Blocks(fourcc) => Pixels { flags: 4, fourcc, bits: 0, masks: [0; 4] },
    };
    let Size { width, height } = levels.first()?.size;
    let many = levels.len() > 1;
    let mut file = b"DDS ".to_vec();
    words(&mut file, &[124, if many { 0x0002_1007 } else { 0x1007 }, height, width, 0, 0, if many { length(levels.len()) } else { 0 }]);
    words(&mut file, &[0; 11]);
    words(&mut file, &[32, flags, fourcc, bits]);
    words(&mut file, &masks);
    let caps = if many { 0x0040_1008 } else { 0x1000 };
    // アルファの桁を持つ形式は DDSCAPS_ALPHA も立てる。
    let alpha = if masks[3] == 0 { 0 } else { 2 };
    words(&mut file, &[caps | alpha, 0, 0, 0, 0]);
    for level in levels {
        file.extend_from_slice(level.rows);
    }
    Some(file)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const FORMATS: [Format; 10] = [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5, Format::X1R5G5B5, Format::A1R5G5B5, Format::A4R4G4B4, Format::A8, Format::L8, Format::A8L8, Format::A2B10G10R10];

    fn picture() -> impl Strategy<Value = (Format, Size<u32>, Vec<u8>)> {
        (proptest::sample::select(FORMATS.to_vec()), 0u32..9, 0u32..9).prop_flat_map(|(format, width, height)| {
            let bytes = line(format, width).saturating_mul(usize::clamped(height));
            (Just(format), Just(Size { width, height }), proptest::collection::vec(any::<u8>(), bytes))
        })
    }

    #[test]
    fn containers_of_the_file_formats() {
        let held: Vec<_> = (0u32..9).map(Container::of).collect();
        assert_eq!(held, [Some(Container::Bmp), None, Some(Container::Tga), None, Some(Container::Dds), None, Some(Container::Bmp), None, None]);
    }

    proptest! {
        #[test]
        fn rows_of_a_source(width in 0u32..64, height in 0u32..64) {
            let size = Size { width, height };
            let plain = Source::of(21).unwrap().rows(size, 0);
            prop_assert_eq!((plain.line, plain.height), (width.saturating_mul(4), height));
            let blocks = Source::of(Codec::Dxt1.code()).unwrap().rows(size, 0);
            prop_assert_eq!((blocks.line, blocks.height), (width.max(1).div_ceil(4).saturating_mul(8), height.div_ceil(4)));
            prop_assert_eq!(Source::of(20), None);
        }

        #[test]
        fn packing_drops_the_gaps((line, gap, height) in (1u32..8, 0u32..4, 1u32..8)) {
            let pitch = line.saturating_add(gap);
            let row = |y: u32| (0..pitch).map(move |x| u8::try_from(x.saturating_add(y)).unwrap());
            let bytes: Vec<u8> = (0..height).flat_map(row).collect();
            let kept: Vec<u8> = (0..height).flat_map(|y| row(y).take(usize::clamped(line))).collect();
            prop_assert_eq!(packed(Rows { pitch, line, height }, &bytes), kept);
        }

        #[test]
        fn unpacked_blocks_fill_the_size((width, height) in (1u32..12, 1u32..12)) {
            let size = Size { width, height };
            let rows = vec![0u8; usize::clamped(Codec::Dxt1.row_bytes(width).saturating_mul(height.div_ceil(4)))];
            let made = unpacked(Codec::Dxt1, Level { size, rows: &rows }, 0x027F).unwrap();
            prop_assert_eq!(made.len(), usize::clamped(width.saturating_mul(height).saturating_mul(4)));
        }

        #[test]
        fn a_bitmap_says_its_length((format, size, rows) in picture()) {
            let file = bmp(format, Level { size, rows: &rows }).unwrap();
            let said = length(file.len()).to_le_bytes();
            prop_assert_eq!(file.get(2..6), Some(said.as_slice()));
            prop_assert!(file.ends_with(&[0, 0]));
        }

        #[test]
        fn a_targa_holds_every_pixel((format, size, rows) in picture()) {
            let file = tga(format, Level { size, rows: &rows });
            let pixels = usize::clamped(size.width.saturating_mul(size.height));
            let held = usize::from(file.get(16).copied().unwrap() / 8);
            prop_assert_eq!(file.len(), pixels.saturating_mul(held).saturating_add(31));
        }

        #[test]
        fn a_surface_file_keeps_every_level((format, size, rows) in picture()) {
            let level = Level { size, rows: &rows };
            let file = dds(Stored::Plain(format), &[level, level]).unwrap();
            prop_assert_eq!(file.len(), rows.len().saturating_mul(2).saturating_add(128));
        }
    }
}
