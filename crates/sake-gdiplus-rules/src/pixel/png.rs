//! GDI+ の PNG の符号化器 (guest/gdippng.golden)。ファイルは [`sake_image::png_write`] の書くものと同じ。

use sake_image::png_write::{self, Filtering, Header, Sample, per_metre, row_length, Scan};
use sake_vector::real::Real;

use crate::pixel::convert::color_of;
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use crate::pixel::spot::pixel;

/// 並び `format` の絵を書く PNG の色の持ち方。測っていない並びなら `None`。
#[must_use]
pub const fn sample(format: PixelFormat) -> Option<Sample> {
    match format {
        PixelFormat::Index1 => Some(Sample::Indexed1),
        PixelFormat::Index4 => Some(Sample::Indexed4),
        PixelFormat::Index8 => Some(Sample::Indexed8),
        PixelFormat::Rgb24 => Some(Sample::Rgb8),
        PixelFormat::Rgb48 => Some(Sample::Rgb16),
        PixelFormat::Argb64 => Some(Sample::Rgba16),
        PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Rgb555 | PixelFormat::Rgb565 | PixelFormat::Argb1555 => Some(Sample::Rgba8),
        PixelFormat::Gray16 | PixelFormat::Pargb64 | PixelFormat::Cmyk32 | PixelFormat::Undefined => None,
    }
}

/// 並び `format` の幅 `width` の行 `source` を、PNG の行に直す。番号の色の行は詰め物のビットまでそのまま、16 ビットの成分は上の桁が先になる。
///
/// # 契約
/// - 後: [`sample`] の持ち方の一行の長さ @proptest(sake_gdiplus_rules::pixel::png::tests::a_row_fills_the_sample)
#[must_use]
pub fn row(format: PixelFormat, source: &[u8], width: u32) -> Option<Vec<u8>> {
    let sample = sample(format)?;
    let length = row_length(width, sample)?;
    match sample {
        Sample::Indexed1 | Sample::Indexed4 | Sample::Indexed8 => source.get(..length).map(<[u8]>::to_vec),
        Sample::Rgb8 => Some(source.get(..length)?.as_chunks::<3>().0.iter().flat_map(|&[blue, green, red]| [red, green, blue]).collect()),
        Sample::Rgb16 => Some(source.get(..length)?.as_chunks::<6>().0.iter().flat_map(|&[b0, b1, g0, g1, r0, r1]| [r1, r0, g1, g0, b1, b0]).collect()),
        Sample::Rgba16 => Some(source.get(..length)?.as_chunks::<8>().0.iter().flat_map(|&[b0, b1, g0, g1, r0, r1, a0, a1]| [r1, r0, g1, g0, b1, b0, a1, a0]).collect()),
        Sample::Rgba8 => {
            let palette = Palette::default();
            let mut out = Vec::with_capacity(length);
            for x in 0..width {
                let [blue, green, red, alpha] = color_of(format, pixel(format, source, x)?, &palette)?;
                out.extend([red, green, blue, alpha]);
            }
            Some(out)
        }
        Sample::Indexed2 | Sample::Gray1 | Sample::Gray2 | Sample::Gray4 | Sample::Gray8 | Sample::Gray16 => None,
    }
}

/// 書く PNG の、行の他のこと。
#[derive(Clone, Copy, Debug)]
pub struct Heading<'a> {
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// 色の持ち方。
    pub sample: Sample,
    /// 横と縦の dpi。
    pub dpi: [Real; 2],
    /// パレットの色 (ARGB)。番号の色の他は空。
    pub colors: &'a [u32],
}

/// 行 `rows` (上から詰めて並べる) を持つ PNG のファイル。行の数が合わないか、解像度が書けなければ `None`。
///
/// # 契約
/// - 後: 幅と高さが `heading` の PNG @proptest(sake_gdiplus_rules::pixel::png::tests::a_file_has_the_size)
#[must_use]
pub fn file(heading: &Heading<'_>, rows: &[u8]) -> Option<Vec<u8>> {
    let [across, down] = heading.dpi.map(|dpi| per_metre(f64::from(f32::from_bits(dpi.bits()))));
    let colors: Vec<[u8; 4]> = heading.colors.iter().map(|&color| {
        let [blue, green, red, alpha] = color.to_le_bytes();
        [red, green, blue, alpha]
    }).collect();
    let header = Header { width: heading.size.width, height: heading.size.height, sample: heading.sample, per_metre: Some([across?, down?]), colors: &colors, filtering: Filtering::Off, scan: Scan::Progressive };
    png_write::file(&header, rows)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const FORMATS: [PixelFormat; 12] = [
        PixelFormat::Index1, PixelFormat::Index4, PixelFormat::Index8, PixelFormat::Rgb24, PixelFormat::Rgb48, PixelFormat::Argb64,
        PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Rgb555, PixelFormat::Rgb565, PixelFormat::Argb1555,
    ];

    proptest! {
        #[test]
        fn a_row_fills_the_sample(format in prop::sample::select(FORMATS.to_vec()), width in 1_u32..20, source in prop::collection::vec(any::<u8>(), 160)) {
            let expected = sample(format).and_then(|sample| row_length(width, sample));
            prop_assert_eq!(row(format, &source, width).map(|row| row.len()), expected);
        }

        #[test]
        fn a_file_has_the_size(width in 1_u32..20, height in 1_u32..20) {
            let rows = vec![0; sake_num::host_len(width.saturating_mul(height).saturating_mul(4))];
            let heading = Heading { size: sake_geom::Size { width, height }, sample: Sample::Rgba8, dpi: [Real::of(96.0); 2], colors: &[] };
            let file = file(&heading, &rows).ok_or_else(|| TestCaseError::fail("書けない"))?;
            let (wide, tall) = (width.to_be_bytes(), height.to_be_bytes());
            prop_assert_eq!(file.get(16..20), Some(wide.as_slice()));
            prop_assert_eq!(file.get(20..24), Some(tall.as_slice()));
        }
    }
}
