//! JPEG (baseline の JFIF) の書き出し。Windows の WIC の JPEG のエンコーダーと同じバイトにする
//! (docs/measured/windowscodecs.md 「JPEG の書き出し」)。
//!
//! 色は YCbCr (CMYK は Adobe の YCCK)、ハフマン表は JPEG の附属書 K のもの、DCT は整数の正確な方。画質と色差の間引きは選べる (既定は IJG の 90 と縦横半分)。

mod dct;
mod entropy;
mod options;
mod plane;
mod tables;
#[cfg(test)]
mod tests;
mod writer;

use sake_num::Clamped as _;
use sake_save::Save;

use crate::linear::whole;

pub use self::options::{Quality, Sampling};
pub use self::writer::Writer;

use self::plane::Component;
use self::tables::{CHROMA_AC, CHROMA_DC, Huffman, LUMA_AC, LUMA_DC, Quantizer};

/// 渡す画素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 一画素 1 バイトの灰色。
    Gray,
    /// 一画素 3 バイト、青・緑・赤の順。
    Bgr,
    /// 一画素 4 バイト、シアン・マゼンタ・黄・黒の順。
    Cmyk,
}

impl Pixels {
    /// 一画素のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Pixels::Gray => 1,
            Pixels::Bgr => 3,
            Pixels::Cmyk => 4,
        }
    }

    /// ファイルの成分の数。
    const fn components(self) -> usize {
        match self {
            Pixels::Gray => 1,
            Pixels::Bgr => 3,
            Pixels::Cmyk => 4,
        }
    }
}

/// 書き出す絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Header {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素の並び。
    pub pixels: Pixels,
    /// JFIF の 1 インチの画素数 (横と縦)。決めていなければ 0。`None` は JFIF の区切りを書かない。CMYK は JFIF を持たない。
    pub jfif: Option<[u16; 2]>,
    /// 画質。
    pub quality: Quality,
    /// 色差の間引き。灰色の絵は持たず、CMYK は常に縦横半分。
    pub sampling: Sampling,
}

impl Header {
    /// MCU の中の明るさのブロックの数 (横と縦)。
    const fn mcu(&self) -> [u32; 2] {
        match self.pixels {
            Pixels::Gray => [1, 1],
            Pixels::Bgr => self.sampling.factors(),
            Pixels::Cmyk => Sampling::Quarter.factors(),
        }
    }
}

/// 1 インチの画素数 `per_inch` を JFIF の解像度にする。四捨五入して 65535 までにする。単精度にして `f32::EPSILON` に足りない
/// 値と非数は `None`。
///
/// # 契約
/// - 後: `f32::EPSILON` 以上の値は、足して 0.5 の切り捨てと 65535 の小さいほう @test(sake_image::jpeg_write::tests::density_rounds_half_up)
#[must_use]
pub fn density(per_inch: f64) -> Option<u16> {
    // PNG の書き手と同じ下限。
    crate::png_write::per_metre(per_inch)?;
    let rounded = (per_inch + 0.5).min(f64::from(u16::MAX));
    Some(u16::clamped(whole(rounded)))
}

/// 区切り `marker` の後に長さと `data` を足す。長さが 16 ビットに収まらなければ `None`。
fn segment(out: &mut Vec<u8>, marker: u8, data: &[u8]) -> Option<()> {
    out.extend([0xff, marker]);
    out.extend(u16::try_from(data.len().checked_add(2)?).ok()?.to_be_bytes());
    out.extend_from_slice(data);
    Some(())
}

/// Adobe の区切り (APP14): 版 100、旗は無し、色の変換は 2 (YCCK)。
const ADOBE: &[u8] = b"Adobe\x00\x64\x00\x00\x00\x00\x02";

/// 画素の前のバイト: SOI・JFIF か Adobe・量子化の表・大きさと色差の比・ハフマン表・走査の見出し。
fn prelude(header: &Header, parts: &[Component]) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    if header.pixels == Pixels::Cmyk {
        segment(&mut out, 0xee, ADOBE)?;
    } else if let Some([x, y]) = header.jfif {
        // 版 1.01、単位はインチ、解像度、縮小画像は無し。
        let [[x_high, x_low], [y_high, y_low]] = [x.to_be_bytes(), y.to_be_bytes()];
        segment(&mut out, 0xe0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 1, x_high, x_low, y_high, y_low, 0, 0])?;
    }
    let color = parts.len() > 1;
    let quantizers: &[Quantizer] = if color { &[Quantizer::Luma, Quantizer::Chroma] } else { &[Quantizer::Luma] };
    for (id, quantizer) in (0_u8..).zip(quantizers) {
        let mut data = vec![id];
        data.extend(quantizer.zigzag(header.quality));
        segment(&mut out, 0xdb, &data)?;
    }
    let mut frame = vec![8];
    for side in [header.height, header.width] {
        frame.extend(u16::try_from(side).ok()?.to_be_bytes());
    }
    frame.push(u8::try_from(parts.len()).ok()?);
    for (id, part) in (1_u8..).zip(parts) {
        frame.extend([id, part.sampling(), part.quantizer.id()]);
    }
    segment(&mut out, 0xc0, &frame)?;
    let tables: &[(u8, &Huffman)] = if color { &[(0x00, &LUMA_DC), (0x10, &LUMA_AC), (0x01, &CHROMA_DC), (0x11, &CHROMA_AC)] } else { &[(0x00, &LUMA_DC), (0x10, &LUMA_AC)] };
    for &(class, table) in tables {
        let mut data = vec![class];
        data.extend_from_slice(&table.counts);
        data.extend_from_slice(table.values);
        segment(&mut out, 0xc4, &data)?;
    }
    let mut scan = vec![u8::try_from(parts.len()).ok()?];
    for (id, part) in (1_u8..).zip(parts) {
        scan.extend([id, part.quantizer.id().wrapping_mul(0x11)]);
    }
    scan.extend([0, 63, 0]);
    segment(&mut out, 0xda, &scan)?;
    Some(out)
}

/// `rows` (上の行から、行の間は詰めたもの) の JPEG のファイル。大きさが 0 か 65535 を越えるか、`rows` の長さが合わなければ `None`。
///
/// # 契約
/// - 後: Windows の WIC が同じ画素から書くファイルと同じ @test(sake_image::jpeg_write::tests::windows_files_are_reproduced)
#[must_use]
pub fn file(header: &Header, rows: &[u8]) -> Option<Vec<u8>> {
    let mut writer = Writer::new(header)?;
    let mut out = writer.rows(rows)?;
    out.extend(writer.finish()?);
    Some(out)
}
