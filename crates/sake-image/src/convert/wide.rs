//! 8 ビットより深い画素の行の読み書き。

use super::*;

/// 16 ビットの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Wide {
    #[save(1)]
    Gray,
    #[save(2)]
    Color,
    #[save(3)]
    Alpha,
}

impl Wide {
    /// 16 ビットの形式なら、その種類。
    ///
    /// # 契約
    /// - 拒む: ほかの形式は `None`
    /// - 後: 16 ビットの灰色・三色・透明度つきだけ `Some` @test(conversions_match_the_measured_rules)
    pub(super) const fn of(format: Format) -> Option<Wide> {
        match format {
            Format::Gray16 => Some(Wide::Gray),
            Format::Rgb48 => Some(Wide::Color),
            Format::Rgba64 => Some(Wide::Alpha),
            Format::BlackWhite
            | Format::Gray2
            | Format::Gray4
            | Format::Gray8
            | Format::Bgr555
            | Format::Bgr565
            | Format::Bgr24
            | Format::Rgb24
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Cmyk32
            | Format::Alpha8
            | Format::Index(_) => None,
        }
    }

    /// 一つの画素の 16 ビットの値の数。
    ///
    /// # 契約
    /// - 後: 1・3・4 @test(conversions_match_the_measured_rules)
    #[flux_rs::spec(fn(Self) -> usize{v: v > 0})]
    pub(super) const fn words(self) -> usize {
        match self {
            Wide::Gray => 1,
            Wide::Color => 3,
            Wide::Alpha => 4,
        }
    }

    /// 一つの画素のバイト数。
    ///
    /// # 契約
    /// - 後: 2・6・8 @test(conversions_match_the_measured_rules)
    #[flux_rs::spec(fn(Self) -> usize{v: v > 0})]
    pub(super) const fn bytes(self) -> usize {
        match self {
            Wide::Gray => 2,
            Wide::Color => 6,
            Wide::Alpha => 8,
        }
    }
}

/// 16 ビットの形式の一行の変換。
///
/// # 契約
/// - 後: 灰色から色へは線形の値を通り、色から灰色へは明るさ。無い透明度は 65535 @test(conversions_match_the_measured_rules)
#[flux_rs::spec(fn(Wide, Wide, &[u8], &mut [u8]))]
pub(super) fn wide_row(from: Wide, to: Wide, source: &[u8], target: &mut [u8]) {
    let source = source.as_chunks::<2>().0;
    for (out, pixel) in target.chunks_mut(to.bytes()).zip(source.chunks_exact(from.words())) {
        let color = match *pixel {
            [gray] => {
                let word = color_word(u16::from_le_bytes(gray)).to_le_bytes();
                [word, word, word, [u8::MAX; 2]]
            }
            [red, green, blue] => [red, green, blue, [u8::MAX; 2]],
            [red, green, blue, alpha, ..] => [red, green, blue, alpha],
            [] | [_, _] => continue,
        };
        let color = if to == Wide::Gray {
            let [red, green, blue, _] = color.map(u16::from_le_bytes);
            [gray_word(red, green, blue).to_le_bytes(); 4]
        } else {
            color
        };
        for (byte, value) in out.iter_mut().zip(color.as_flattened()) {
            *byte = *value;
        }
    }
}

/// 語の `at` ビット目から `bits` ビットを、上のビットを繰り返して 8 ビットに広げる。
///
/// # 契約
/// - 前: `bits` は 5 か 6
/// - 後: 0 は 0、全てのビットが立てば 255 @kani(fields_widen_by_repeating_bits)
pub(super) const fn widened(word: u16, at: u32, bits: u32) -> u8 {
    let [byte, _] = word.unbounded_shr(at).to_le_bytes();
    let high = byte.unbounded_shl(8_u32.saturating_sub(bits));
    high | high.unbounded_shr(bits)
}
