//! SSSE3 の MMX の形 (接頭辞の無い 0x0F 0x38・0x0F 0x3A) の演算の種類。SSSE3 の命令だけを表すので、XMM だけの
//! SSE4.1 や AES の演算は MMX の命令にできない。

use crate::inst::sse::{Combine, Element, Extended, Pair};

/// SSSE3 の演算 (64 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ssse3 {
    /// PSHUFB: 二つ目の各バイトの下位 3 ビットで一つ目のバイトを選ぶ (最上位のビットが立てば 0)。
    ShuffleBytes,
    /// PHADDW・PHADDD・PHSUBW・PHSUBD: 隣り合う欄を足し引きする (下半分は一つ目、上半分は二つ目から)。
    Horizontal(Combine, Pair),
    /// PHADDSW・PHSUBSW。
    HorizontalSaturating(Combine),
    /// PMADDUBSW。
    MulAddBytes,
    /// PSIGNB・PSIGNW・PSIGND。
    Sign(Element),
    /// PMULHRSW。
    MulHighRounded,
    /// PABSB・PABSW・PABSD。
    Absolute(Element),
    /// PALIGNR: 一つ目を上、二つ目を下に並べた 128 ビットを、即値のバイト数だけ下へずらした下位 64 ビット。
    AlignRight(u8),
}

impl Ssse3 {
    /// 同じ演算の XMM の形。
    ///
    /// # 契約
    /// - 後: 同じ名前の [`Extended`] @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn xmm(self) -> Extended {
        match self {
            Ssse3::ShuffleBytes => Extended::ShuffleBytes,
            Ssse3::Horizontal(combine, pair) => Extended::Horizontal(combine, pair),
            Ssse3::HorizontalSaturating(combine) => Extended::HorizontalSaturating(combine),
            Ssse3::MulAddBytes => Extended::MulAddBytes,
            Ssse3::Sign(element) => Extended::Sign(element),
            Ssse3::MulHighRounded => Extended::MulHighRounded,
            Ssse3::Absolute(element) => Extended::Absolute(element),
            Ssse3::AlignRight(bytes) => Extended::AlignRight(bytes),
        }
    }
}
