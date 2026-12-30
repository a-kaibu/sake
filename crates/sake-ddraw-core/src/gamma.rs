//! IDirectDrawGammaControl の状態と、明るさを変えない表。

use sake_save::Save;

use crate::palette;

/// 面の IDirectDrawGammaControl と、それで決めた表。
#[derive(Debug, Default, Save)]
pub struct Gamma {
    /// インターフェイス。
    pub face: Option<u32>,
    /// この主面に SetGammaRamp で決めた表 (赤・緑・青の 256 語ずつ)。
    pub ramp: Option<Vec<u8>>,
}

impl Gamma {
    /// まだ問い合わせも表も無い。
    pub const NONE: Gamma = Gamma { face: None, ramp: None };
}

/// 表の大きさ: 赤・緑・青の 256 語ずつ。
pub const RAMP_LEN: u32 = 0x600;

/// 明るさを変えない表。
///
/// # 契約
/// - 後: 番目 `at` が [`palette::identity_level`] の [`RAMP_LEN`] バイト @test(sake::guests ddgamma::the_default_host_matches_windows) @test(ddraw_identity_ramps_hold_three_tables)
#[must_use]
pub fn identity() -> Vec<u8> {
    (0..RAMP_LEN).map(palette::identity_level).collect()
}

pub mod calls;
#[cfg(test)]
mod tests;
