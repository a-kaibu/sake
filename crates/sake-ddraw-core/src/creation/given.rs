//! CreateSurface を断る理由と、呼び出しが渡した値。

/// 検査で断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// DDERR_INVALIDCAPS。
    Caps,
    /// DDERR_INVALIDPARAMS。
    Params,
    /// DDERR_INVALIDPIXELFORMAT。
    PixelFormat,
    /// DDERR_NOCOLORKEYHW。
    NoColorKey,
    /// DDERR_NOEXCLUSIVEMODE。
    NoExclusive,
    /// DDERR_NOOVERLAYHW。
    NoOverlay,
    /// DDERR_DDSCAPSCOMPLEXREQUIRED。
    NeedsComplex,
    /// E_NOTIMPL。
    NotImplemented,
}

impl Refusal {
    /// API の返す HRESULT。
    ///
    /// # 契約
    /// - 後: 失敗の HRESULT (最上位のビットが立つ) @test(sake_ddraw_core::creation::tests::refusals_are_failures)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refusal::Caps => 0x8876_0064,
            Refusal::Params => 0x8007_0057,
            Refusal::PixelFormat => 0x8876_0091,
            Refusal::NoColorKey => 0x8876_00dc,
            Refusal::NoExclusive => 0x8876_00e1,
            Refusal::NoOverlay => 0x8876_0104,
            Refusal::NeedsComplex => 0x8876_021e,
            Refusal::NotImplemented => 0x8000_4001,
        }
    }
}

/// 記述の画素の形式のうち、検査の読む欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Given {
    /// dwFlags。
    pub flags: u32,
    /// dwRGBBitCount。
    pub bits: u32,
    /// dwFourCC。
    pub four_cc: u32,
}
