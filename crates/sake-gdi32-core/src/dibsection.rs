//! CreateDIBSection の引数の分け方。

#[cfg(kani)]
mod proofs;

pub mod calls;

/// DIB_RGB_COLORS。
const DIB_RGB_COLORS: u32 = 0;
/// DIB_PAL_COLORS。
const DIB_PAL_COLORS: u32 = 1;

/// CreateDIBSection の使い方 (iUsage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DibUsage {
    /// DIB_RGB_COLORS: 色表は RGBQUAD。
    Rgb,
    /// DIB_PAL_COLORS: 色表は DC のパレットの番号。
    Palette,
    /// 範囲の外 (2 以上): ppvBits へ NULL を書き、ERROR_INVALID_PARAMETER で失敗する。
    Invalid,
}

/// CreateDIBSection の使い方を分ける (Windows 実機 guest/dibpal.golden)。
///
/// # 契約
/// - 後: 0 は `Rgb`、1 は `Palette`、他は `Invalid` @kani(gdi_dib_usage)
#[must_use]
pub const fn dib_usage(usage: u32) -> DibUsage {
    match usage {
        DIB_RGB_COLORS => DibUsage::Rgb,
        DIB_PAL_COLORS => DibUsage::Palette,
        _ => DibUsage::Invalid,
    }
}
