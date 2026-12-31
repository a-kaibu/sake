//! 型のある数の型。

use super::*;

/// 数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Scalar {
    /// VT_I1。
    Signed8,
    /// VT_UI1。
    Unsigned8,
    /// VT_I2。
    Signed16,
    /// VT_UI2。
    Unsigned16,
    /// VT_I4。
    Signed32,
    /// VT_UI4。
    Unsigned32,
    /// VT_R4。
    Float,
    /// VT_R8。
    Double,
    /// VT_UI8 (分子が下の 32 ビット、分母が上の 32 ビット)。
    Rational,
    /// VT_I8 (分子が下の 32 ビット、分母が上の 32 ビット)。
    SignedRational,
}

impl Scalar {
    /// PROPVARIANT の種類の番号。
    ///
    /// # 契約
    /// - 後: Windows の番号 (guest/wicexif.golden) @test(blocks_match_windows)
    #[must_use]
    pub const fn kind(self) -> u8 {
        match self {
            Self::Signed8 => 16,
            Self::Unsigned8 => 17,
            Self::Signed16 => 2,
            Self::Unsigned16 => 18,
            Self::Signed32 => 3,
            Self::Unsigned32 => 19,
            Self::Float => 4,
            Self::Double => 5,
            Self::Rational => 21,
            Self::SignedRational => 20,
        }
    }

    /// 並びの一つのバイト数。
    ///
    /// # 契約
    /// - 後: 型の大きさ @test(blocks_match_windows)
    #[must_use]
    pub const fn width(self) -> u32 {
        match self {
            Self::Signed8 | Self::Unsigned8 => 1,
            Self::Signed16 | Self::Unsigned16 => 2,
            Self::Signed32 | Self::Unsigned32 | Self::Float => 4,
            Self::Double | Self::Rational | Self::SignedRational => 8,
        }
    }
}
