//! 入れ物ごとの、絵の設定の性質の表。

use crate::encoder::Container;

pub(super) const IMAGE_QUALITY: &str = "ImageQuality";
pub(super) const TRANSFORM: &str = "BitmapTransform";
pub(super) const SUPPRESS_APP0: &str = "SuppressApp0";
pub(super) const SUBSAMPLING: &str = "JpegYCrCbSubsampling";
pub(super) const INTERLACE: &str = "InterlaceOption";
pub(super) const FILTER: &str = "FilterOption";
pub(super) const V5_HEADER: &str = "EnableV5Header32bppBGRA";
/// 明るさの量子化の表、直流と交流のハフマン表。
pub(super) const LUMA: [&str; 3] = ["Luminance", "JpegLumaDcHuffmanTable", "JpegLumaAcHuffmanTable"];
/// 色差の同じ三つ。
pub(super) const CHROMA: [&str; 3] = ["Chrominance", "JpegChromaDcHuffmanTable", "JpegChromaAcHuffmanTable"];

/// 性質が持つ値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// VT_R4。書くまで種類を持たない。
    Fraction,
    /// VT_UI1。既定は 0。
    Byte,
    /// VT_BOOL。既定は偽。
    Flag,
    /// VT_ARRAY の VT_I4 (量子化の表)。
    Words,
    /// VT_ARRAY の VT_UI1 (ハフマン表)。
    Bytes,
}

impl Holds {
    /// VARIANT の種類。
    ///
    /// # 契約
    /// - 後: 形の VARTYPE @test(a_written_value_is_read_back)
    #[must_use]
    pub const fn kind(self) -> u16 {
        match self {
            Holds::Fraction => 4,
            Holds::Byte => 17,
            Holds::Flag => 11,
            Holds::Words => 0x2003,
            Holds::Bytes => 0x2011,
        }
    }

    /// 書いていない性質を読んだときの種類。
    pub(super) const fn unset_kind(self) -> u16 {
        match self {
            Holds::Byte | Holds::Flag => self.kind(),
            Holds::Fraction | Holds::Words | Holds::Bytes => 0,
        }
    }

    /// VARIANT の値の下の 32 ビット `value` のうち、覚える値。
    pub(super) const fn kept(self, value: u32) -> u32 {
        match self {
            Holds::Fraction | Holds::Words | Holds::Bytes => value,
            Holds::Byte => value & 0xFF,
            Holds::Flag => value & 0xFFFF,
        }
    }

    /// 配列の要素の大きさ。一つの値の性質は `None`。
    #[must_use]
    pub const fn element(self) -> Option<u32> {
        match self {
            Holds::Words => Some(4),
            Holds::Bytes => Some(1),
            Holds::Fraction | Holds::Byte | Holds::Flag => None,
        }
    }
}

/// 一つの性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Property {
    /// 名前。
    pub name: &'static str,
    /// 値の形。
    pub holds: Holds,
    /// PROPBAG2 の dwHint。
    pub hint: u32,
}

const fn property(name: &'static str, holds: Holds, hint: u32) -> Property {
    Property { name, holds, hint }
}

const JPEG: [Property; 10] = [
    property("Luminance", Holds::Words, 7),
    property("Chrominance", Holds::Words, 8),
    property(IMAGE_QUALITY, Holds::Fraction, 1),
    property(TRANSFORM, Holds::Byte, 4),
    property(SUPPRESS_APP0, Holds::Flag, 9),
    property(SUBSAMPLING, Holds::Byte, 10),
    property("JpegLumaAcHuffmanTable", Holds::Bytes, 13),
    property("JpegLumaDcHuffmanTable", Holds::Bytes, 14),
    property("JpegChromaAcHuffmanTable", Holds::Bytes, 15),
    property("JpegChromaDcHuffmanTable", Holds::Bytes, 16),
];

const PNG: [Property; 2] = [property(INTERLACE, Holds::Flag, 5), property(FILTER, Holds::Byte, 11)];

const BMP: [Property; 1] = [property(V5_HEADER, Holds::Flag, 12)];

/// 形式 `container` の性質の並び。
pub(super) const fn properties(container: Container) -> &'static [Property] {
    match container {
        Container::Jpeg => &JPEG,
        Container::Png => &PNG,
        Container::Bmp => &BMP,
        Container::Gif => &[],
    }
}
