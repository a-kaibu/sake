//! PNG のファイルを書く計算。Windows の WIC の符号化器と同じバイトを出す (docs/measured/windowscodecs.md 「PNG の書き出し」)。
//!
//! チャンクは IHDR、sRGB、gAMA、あれば PLTE・tRNS・pHYs、IDAT、IEND。行は [`filter`] が選び、[`deflate`] が圧縮する。
//! Windows は行を受け取りながら、ファイルを 64KiB ずつ書き出す。各 IDAT は 64KiB の区切りで中身が終わる長さになる
//! ([`Writer`])。

mod adam7;
mod deflate;
mod filter;
mod huffman;
mod matching;
mod writer;

pub use writer::Writer;

#[cfg(test)]
mod tests;

use sake_save::Save;

pub use filter::Filter;

use crate::linear::{narrow, whole};

/// 1 画素の色の持ち方と、値一つのビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sample {
    /// 灰色 1 ビット。
    Gray1,
    /// 灰色 2 ビット。
    Gray2,
    /// 灰色 4 ビット。
    Gray4,
    /// 灰色 8 ビット。
    Gray8,
    /// 灰色 16 ビット。
    Gray16,
    /// 赤緑青 8 ビットずつ。
    Rgb8,
    /// 赤緑青 16 ビットずつ。
    Rgb16,
    /// 赤緑青と不透明度 8 ビットずつ。
    Rgba8,
    /// 赤緑青と不透明度 16 ビットずつ。
    Rgba16,
    /// パレットの番号 1 ビット。
    Indexed1,
    /// パレットの番号 2 ビット。
    Indexed2,
    /// パレットの番号 4 ビット。
    Indexed4,
    /// パレットの番号 8 ビット。
    Indexed8,
}

impl Sample {
    /// IHDR のビット深度と色の型。
    const fn codes(self) -> (u8, u8) {
        match self {
            Sample::Gray1 => (1, 0),
            Sample::Gray2 => (2, 0),
            Sample::Gray4 => (4, 0),
            Sample::Gray8 => (8, 0),
            Sample::Gray16 => (16, 0),
            Sample::Rgb8 => (8, 2),
            Sample::Rgb16 => (16, 2),
            Sample::Rgba8 => (8, 6),
            Sample::Rgba16 => (16, 6),
            Sample::Indexed1 => (1, 3),
            Sample::Indexed2 => (2, 3),
            Sample::Indexed4 => (4, 3),
            Sample::Indexed8 => (8, 3),
        }
    }

    /// 1 画素のビット数。
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Sample::Gray1 | Sample::Indexed1 => 1,
            Sample::Gray2 | Sample::Indexed2 => 2,
            Sample::Gray4 | Sample::Indexed4 => 4,
            Sample::Gray8 | Sample::Indexed8 => 8,
            Sample::Gray16 => 16,
            Sample::Rgb8 => 24,
            Sample::Rgb16 => 48,
            Sample::Rgba8 => 32,
            Sample::Rgba16 => 64,
        }
    }

    /// 行の選び方と圧縮の仕方。フィルターを掛けなければ、色の行も絵具の行と同じ仕方で圧縮する。
    const fn effort(self, filtering: Filtering) -> deflate::Effort {
        match self {
            Sample::Gray1 | Sample::Gray2 | Sample::Gray4 | Sample::Indexed1 | Sample::Indexed2 | Sample::Indexed4 => match filtering {
                Filtering::Every | Filtering::Fixed(Filter::Sub | Filter::Up | Filter::Average | Filter::Paeth) => deflate::Effort::PackedFiltered,
                Filtering::Adaptive | Filtering::Off | Filtering::Fixed(Filter::None) => deflate::Effort::Packed,
            },
            Sample::Indexed8 => deflate::Effort::Palette,
            Sample::Gray8 | Sample::Gray16 | Sample::Rgb8 | Sample::Rgb16 | Sample::Rgba8 | Sample::Rgba16 => match filtering {
                Filtering::Adaptive | Filtering::Every | Filtering::Fixed(Filter::Sub | Filter::Up | Filter::Average | Filter::Paeth) => deflate::Effort::Filtered,
                Filtering::Off | Filtering::Fixed(Filter::None) => deflate::Effort::Palette,
            },
        }
    }
}

/// 書き出す絵の、行の他のこと。
#[derive(Clone, Copy, Debug)]
pub struct Header<'a> {
    /// 幅 (画素)。
    pub width: u32,
    /// 高さ (行)。
    pub height: u32,
    /// 色の持ち方。
    pub sample: Sample,
    /// 1 メートルの画素の数 (横と縦)。無ければ pHYs を書かない。
    pub per_metre: Option<[u32; 2]>,
    /// PLTE の色 (赤・緑・青・不透明度)。番号の形式の他は空。
    pub colors: &'a [[u8; 4]],
    /// 行のフィルター。
    pub filtering: Filtering,
    /// 行を並べる順。
    pub scan: Scan,
}

/// 行を並べる順。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Scan {
    /// 上から一行ずつ。
    #[default]
    Progressive,
    /// Adam7 の七回の飛び越し。全ての行がそろうまで書き出さない。
    Adam7,
}

/// 行に掛けるフィルター。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Filtering {
    #[default]
    /// 8 ビット以上の灰色と色の行ごとに選ぶ (WIC)。
    Adaptive,
    /// どの行も掛けない (GDI+)。
    Off,
    /// 8 ビット未満の行も、行ごとに選ぶ (WIC の FilterOption の Adaptive)。
    Every,
    /// どの行にも同じものを掛ける (WIC の FilterOption)。
    Fixed(Filter),
}

/// 行を一つも持たない絵のファイル (IEND だけ)。WIC が大きさを決めずに終えた絵に書く。
pub const END_ONLY: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];

/// 1 インチの画素数 `per_inch` を、pHYs の 1 メートルの画素数にする。Windows は単精度にしてから割って切り捨てる。
/// 単精度で最小の刻み (2 の -23 乗) に満たない値と負の数と非数は `None`。
///
/// # 契約
/// - 後: 32 ビットを超える値は `u32::MAX` @test(sake_image::png_write::tests::densities_are_cut_in_single_precision)
#[must_use]
pub fn per_metre(per_inch: f64) -> Option<u32> {
    if per_inch.is_nan() || per_inch < f64::from(f32::EPSILON) / 2.0 {
        return None;
    }
    if per_inch >= 1e38 {
        return Some(u32::MAX);
    }
    let single = narrow(per_inch);
    if single < f32::EPSILON {
        return None;
    }
    let cut = f64::from(single / 0.0254_f32);
    Some(if cut >= 4_294_967_296.0 { u32::MAX } else { whole(cut) })
}

/// 行のバイト数。幅が 0 か 32 ビットに収まらなければ `None`。
///
/// # 契約
/// - 後: 画素を収める一番小さいバイト数 @test(sake_image::png_write::tests::a_row_holds_the_pixels)
#[must_use]
pub fn row_length(width: u32, sample: Sample) -> Option<usize> {
    let bits = u64::from(width).checked_mul(u64::from(sample.bits()))?;
    usize::try_from(bits.div_ceil(8)).ok().filter(|&length| length != 0)
}

/// 行 `rows` を全て持つ絵の PNG のファイル。行は上から、幅のバイト数に詰める。16 ビットは上の桁が先で、端数のビットは上の桁から
/// 詰める。行の数が高さと違えば `None`。
///
/// # 契約
/// - 後: 上の通りのチャンクの並び @test(sake_image::png_write::tests::windows_files_are_reproduced)
#[must_use]
pub fn file(header: &Header<'_>, rows: &[u8]) -> Option<Vec<u8>> {
    let mut writer = Writer::new(header)?;
    let mut out = writer.rows(rows)?;
    out.extend(writer.finish()?);
    Some(out)
}

/// PLTE と、不透明でない色があれば tRNS (最後の不透明でない色まで)。
fn palette(out: &mut Vec<u8>, colors: &[[u8; 4]]) -> Option<()> {
    if colors.is_empty() {
        return Some(());
    }
    let table: Vec<u8> = colors.iter().flat_map(|&[red, green, blue, _]| [red, green, blue]).collect();
    chunk(out, *b"PLTE", &table)?;
    if let Some(last) = colors.iter().rposition(|&[.., alpha]| alpha != u8::MAX) {
        let alphas: Vec<u8> = colors.iter().take(last.saturating_add(1)).map(|&[.., alpha]| alpha).collect();
        chunk(out, *b"tRNS", &alphas)?;
    }
    Some(())
}

/// 長さ・型・中身・CRC。
fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) -> Option<()> {
    out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut crc = zlib_rs::crc32::crc32(0, &kind);
    crc = zlib_rs::crc32::crc32(crc, data);
    out.extend(crc.to_be_bytes());
    Some(())
}
