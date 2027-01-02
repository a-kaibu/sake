//! PNG のファイルを書く計算。Windows の WIC の符号化器と同じバイトを出す (docs/measured/windowscodecs.md 「PNG の書き出し」)。
//!
//! チャンクは IHDR、sRGB、gAMA、あれば pHYs・PLTE・tRNS、IDAT、IEND。行は [`filter`] が選び、[`deflate`] が圧縮する。

mod deflate;
mod filter;
mod huffman;
mod matching;

#[cfg(test)]
mod tests;

/// 1 画素の色の持ち方と、値一つのビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    /// 行の選び方と圧縮の仕方。
    const fn effort(self) -> deflate::Effort {
        match self {
            Sample::Gray1 | Sample::Gray2 | Sample::Gray4 | Sample::Indexed1 | Sample::Indexed2 | Sample::Indexed4 => deflate::Effort::Packed,
            Sample::Indexed8 => deflate::Effort::Palette,
            Sample::Gray8 | Sample::Gray16 | Sample::Rgb8 | Sample::Rgb16 | Sample::Rgba8 | Sample::Rgba16 => deflate::Effort::Filtered,
        }
    }
}

/// 書き出す絵。
#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    /// 幅 (画素)。
    pub width: u32,
    /// 色の持ち方。
    pub sample: Sample,
    /// 上の行から、幅のバイト数に詰めた行。16 ビットは上の桁が先。端数のビットは上の桁から詰める。
    pub rows: &'a [u8],
    /// 1 メートルの画素の数 (横と縦)。無ければ pHYs を書かない。
    pub per_metre: Option<[u32; 2]>,
    /// PLTE の色 (赤・緑・青・不透明度)。番号の形式の他は空。
    pub colors: &'a [[u8; 4]],
}

/// 一つの IDAT に入れる圧縮した中身の上限。
const IDAT: usize = 65466;

/// 行のバイト数。幅が 0 か 32 ビットに収まらなければ `None`。
///
/// # 契約
/// - 後: 画素を収める一番小さいバイト数 @test(sake_image::png_write::tests::a_row_holds_the_pixels)
#[must_use]
pub fn row_length(width: u32, sample: Sample) -> Option<usize> {
    let bits = u64::from(width).checked_mul(u64::from(sample.bits()))?;
    usize::try_from(bits.div_ceil(8)).ok().filter(|&length| length != 0)
}

/// `picture` の PNG のファイル。行の長さで割り切れないか、高さが 0 か 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: 上の通りのチャンクの並び @test(sake_image::png_write::tests::windows_files_are_reproduced)
#[must_use]
pub fn file(picture: &Picture<'_>) -> Option<Vec<u8>> {
    let row = row_length(picture.width, picture.sample)?;
    if picture.rows.is_empty() || !picture.rows.len().is_multiple_of(row) {
        return None;
    }
    let height = u32::try_from(picture.rows.len().checked_div(row)?).ok()?;
    let (depth, color) = picture.sample.codes();
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    let mut header = Vec::new();
    header.extend(picture.width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([depth, color, 0, 0, 0]);
    chunk(&mut out, *b"IHDR", &header)?;
    chunk(&mut out, *b"sRGB", &[0])?;
    chunk(&mut out, *b"gAMA", &45455_u32.to_be_bytes())?;
    if let Some([x, y]) = picture.per_metre {
        let mut density = Vec::from(x.to_be_bytes());
        density.extend(y.to_be_bytes());
        density.push(1);
        chunk(&mut out, *b"pHYs", &density)?;
    }
    palette(&mut out, picture.colors)?;
    let filtered = filter::rows(picture.rows, row, picture.sample);
    for part in deflate::zlib(&filtered, picture.sample.effort())?.chunks(IDAT) {
        chunk(&mut out, *b"IDAT", part)?;
    }
    chunk(&mut out, *b"IEND", &[])?;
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
