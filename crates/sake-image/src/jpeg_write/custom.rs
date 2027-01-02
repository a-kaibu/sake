//! 附属書 K の代わりに呼び手が渡す、量子化の表とハフマン表。
//!
//! Windows 実機 (WIC の JPEG のエンコーダーの Luminance・Chrominance・Jpeg*HuffmanTable の性質) の受け方に合わせる
//! (docs/measured/windowscodecs.md 「JPEG の表の指定」)。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;

use super::Quality;
use super::tables::{Class, Huffman, Quantizer};

/// 呼び手の量子化の表 (行の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Quant([u8; 64]);

impl Quant {
    /// 行の順の値 `natural` の表。画質を指定したときだけ、libjpeg と同じに値を画質の百分率で掛けて四捨五入する。どちらも 1 から
    /// 255 にする。
    ///
    /// # 契約
    /// - 後: どの値も 1 以上 @test(sake_image::jpeg_write::custom::tests::given_values_are_clamped_and_scaled_only_by_a_given_quality)
    #[must_use]
    pub fn new(natural: &[i32; 64], quality: Option<Quality>) -> Self {
        let percent = quality.map(Quality::percent);
        Quant(natural.map(|value| {
            let scaled = match percent {
                // Windows の long は 32 ビット。
                Some(percent) => value.wrapping_mul(percent).wrapping_add(50) / 100,
                None => value,
            };
            u8::clamped(scaled.max(1))
        }))
    }

    pub(super) const fn steps(self) -> [u8; 64] {
        self.0
    }
}

/// 呼び手のハフマン表。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Coding {
    counts: [u8; 16],
    values: Vec<u8>,
}

impl Coding {
    /// 直流の表: 長さ 1 から 12 の符号の数の 12 バイトと、値の 12 バイト。
    ///
    /// 短いか、数の和が 12 を超えるか、符号が長さに収まらなければ `None`。
    ///
    /// # 契約
    /// - 後: 値は数の和だけ @test(sake_image::jpeg_write::custom::tests::a_table_is_refused_when_its_codes_do_not_fit)
    #[must_use]
    pub fn dc(bytes: &[u8]) -> Option<Self> {
        Coding::split(bytes, 12, 12)
    }

    /// 交流の表: 長さ 1 から 16 の符号の数の 16 バイトと、値の 162 バイト。断るのは [`Coding::dc`] と同じ (和の上限は 162)。
    ///
    /// # 契約
    /// - 後: 値は数の和だけ @test(sake_image::jpeg_write::custom::tests::a_table_is_refused_when_its_codes_do_not_fit)
    #[must_use]
    pub fn ac(bytes: &[u8]) -> Option<Self> {
        Coding::split(bytes, 16, 162)
    }

    /// `bytes` の初めの `lengths` バイトを数、次の `limit` バイトを値にする。後ろの余りは見ない。
    fn split(bytes: &[u8], lengths: usize, limit: usize) -> Option<Self> {
        let (given, rest) = bytes.split_at_checked(lengths)?;
        let values = rest.get(..limit)?;
        let mut counts = [0; 16];
        for (count, &from) in counts.iter_mut().zip(given) {
            *count = from;
        }
        let mut code = 0_u32;
        for (length, &count) in (1_u32..).zip(&counts) {
            code = code.saturating_add(u32::from(count));
            if code > 1_u32 << (length & 31) {
                return None;
            }
            code <<= 1;
        }
        let total = counts.iter().map(|&count| usize::from(count)).sum::<usize>();
        Some(Coding { counts, values: values.get(..total)?.to_vec() })
    }

    fn table(&self) -> Huffman<'_> {
        Huffman { counts: self.counts, values: &self.values }
    }
}

/// 明るさか色差の一組の指定。`None` は附属書 K の表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Chosen {
    /// 量子化の表。
    pub quant: Option<Quant>,
    /// 直流のハフマン表。
    pub dc: Option<Coding>,
    /// 交流のハフマン表。
    pub ac: Option<Coding>,
}

/// 呼び手の表の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Custom {
    /// 明るさ (灰色、CMYK の黒も)。
    pub luma: Chosen,
    /// 色差。
    pub chroma: Chosen,
}

impl Custom {
    const fn chosen(&self, quantizer: Quantizer) -> &Chosen {
        match quantizer {
            Quantizer::Luma => &self.luma,
            Quantizer::Chroma => &self.chroma,
        }
    }

    /// `quantizer` の量子化の表の値 (行の順)。指定が無ければ附属書 K の表を画質 `quality` で縮める。
    pub(super) fn steps(&self, quantizer: Quantizer, quality: Quality) -> [u8; 64] {
        match self.chosen(quantizer).quant {
            Some(quant) => quant.steps(),
            None => quantizer.steps(quality),
        }
    }

    /// `quantizer` の種類 `class` のハフマン表。
    pub(super) fn huffman(&self, class: Class, quantizer: Quantizer) -> Huffman<'_> {
        let chosen = self.chosen(quantizer);
        let own = match class {
            Class::Dc => &chosen.dc,
            Class::Ac => &chosen.ac,
        };
        own.as_ref().map(Coding::table).absent(Absent::Omitted, quantizer.annex(class))
    }
}

#[cfg(test)]
mod tests;
