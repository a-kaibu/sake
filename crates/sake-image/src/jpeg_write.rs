//! JPEG (baseline の JFIF) の書き出し。Windows の WIC の JPEG のエンコーダーと同じバイトにする
//! (docs/measured/windowscodecs.md 「JPEG の書き出し」)。
//!
//! 画質 0.9 (IJG の 90)、色は YCbCr で色差を縦横半分、ハフマン表は JPEG の附属書 K のもの、DCT は整数の正確な方。

mod dct;
mod entropy;
mod plane;
mod tables;
#[cfg(test)]
mod tests;

use sake_num::host_len;

use self::entropy::Entropy;
use self::plane::{At, Component, components};
use self::tables::{CHROMA_AC, CHROMA_DC, Huffman, LUMA_AC, LUMA_DC, Quantizer};

/// 渡す画素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixels {
    /// 一画素 1 バイトの灰色。
    Gray,
    /// 一画素 3 バイト、青・緑・赤の順。
    Bgr,
}

impl Pixels {
    /// 一画素のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Pixels::Gray => 1,
            Pixels::Bgr => 3,
        }
    }
}

/// 書き出す絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素の並び。
    pub pixels: Pixels,
}

/// 区切り `marker` の後に長さと `data` を足す。長さが 16 ビットに収まらなければ `None`。
fn segment(out: &mut Vec<u8>, marker: u8, data: &[u8]) -> Option<()> {
    out.extend([0xff, marker]);
    out.extend(u16::try_from(data.len().checked_add(2)?).ok()?.to_be_bytes());
    out.extend_from_slice(data);
    Some(())
}

/// 画素の前のバイト: SOI・JFIF・量子化の表・大きさと色差の比・ハフマン表・走査の見出し。
fn prelude(header: &Header, parts: &[Component]) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    // 版 1.01、単位はインチ、解像度は 0、縮小画像は無し。
    segment(&mut out, 0xe0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 0, 0, 0, 0, 0])?;
    let color = parts.len() > 1;
    let quantizers: &[Quantizer] = if color { &[Quantizer::Luma, Quantizer::Chroma] } else { &[Quantizer::Luma] };
    for (id, quantizer) in (0_u8..).zip(quantizers) {
        let mut data = vec![id];
        data.extend(quantizer.zigzag());
        segment(&mut out, 0xdb, &data)?;
    }
    let mut frame = vec![8];
    for side in [header.height, header.width] {
        frame.extend(u16::try_from(side).ok()?.to_be_bytes());
    }
    frame.push(u8::try_from(parts.len()).ok()?);
    for (id, part) in (1_u8..).zip(parts) {
        frame.extend([id, part.sampling(color), part.quantizer.id()]);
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
    let sides = [header.width, header.height];
    if sides.iter().any(|&side| side == 0 || side > u32::from(u16::MAX)) {
        return None;
    }
    let row = host_len(header.width.checked_mul(header.pixels.bytes())?);
    if rows.len() != row.checked_mul(host_len(header.height))? {
        return None;
    }
    let parts = components(header, rows);
    let mut out = prelude(header, &parts)?;
    let mut entropy = Entropy::new(parts.len());
    // 一つの MCU は、色なら 16x16 画素 (明るさ 4 ブロックと色差 1 ブロックずつ)、灰色なら 8x8 画素。
    let side = if parts.len() > 1 { 16 } else { 8 };
    for y in 0..header.height.div_ceil(side) {
        for x in 0..header.width.div_ceil(side) {
            for (index, part) in parts.iter().enumerate() {
                let across = if parts.len() > 1 && part.quantizer == Quantizer::Luma { 2_u32 } else { 1 };
                for down in 0..across {
                    for right in 0..across {
                        let block = At { x: x.saturating_mul(across).saturating_add(right), y: y.saturating_mul(across).saturating_add(down) };
                        entropy.block(&mut out, index, part.quantizer, part.coefficients(block));
                    }
                }
            }
        }
    }
    entropy.finish(&mut out);
    out.extend([0xff, 0xd9]);
    Some(out)
}
