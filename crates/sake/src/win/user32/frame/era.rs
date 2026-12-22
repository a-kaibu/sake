//! 実行ファイルの求める Windows の版で変わる枠の太さ。
//!
//! Windows 実機 (guest/framever400.golden と guest/frame.golden、CI の Windows Server 2025): サブシステムの版が 6.0 より古い
//! 実行ファイルでは、題名の欄があり太い枠の無いウィンドウの枠が SM_CXFIXEDFRAME の 3 (6.0 からは太い枠と同じ 8)。
//! GetSystemMetrics の SM_CXFRAME・SM_CYFRAME と SPI_GETNONCLIENTMETRICS の iBorderWidth は、SM_CXPADDEDBORDER の 4 を含んだ値になり、
//! SM_CXPADDEDBORDER と iPaddedBorderWidth は 0 になる。太い枠と、WS_BORDER・WS_DLGFRAME だけの枠は同じ。4.0・4.10・5.0・5.01・5.02・5.10 は
//! どれも同じ、6.0・6.1・6.2 もどれも同じで、コンソールと GUI のサブシステムの違いも無い。
//!
//! 枠の太さの値はここだけが読み、他は [`FrameEra`] を渡さないと枠の幅を得られない (sake-lint の `frame-era`)。

use super::{SM_CXFIXEDFRAME, SM_CXFRAME, SM_CXPADDEDBORDER};
use crate::pe::SubsystemVersion;
use crate::win::cases::User32Case;

/// SM_CXFRAME・SM_CYFRAME・SM_CXPADDEDBORDER の番号。
const CXFRAME_INDEX: i32 = 32;
const CYFRAME_INDEX: i32 = 33;
const PADDED_BORDER_INDEX: i32 = 92;

/// 枠の太さの決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEra {
    /// 版 4.0 から 6.0 より前: 題名の欄のウィンドウの枠は細い。
    Thin,
    /// 版 6.0 から: 題名の欄のウィンドウの枠は、太い枠と同じ。
    Padded,
}

impl FrameEra {
    /// 実行ファイルの求める Windows の版 `version` での決まり方。
    ///
    /// # 契約
    /// - 拒む: 4.0 より古い版 (枠も寸法もまた別の値になる) なら `SubsystemBeforeFour`
    /// - 後: 6.0 より古ければ `Thin`、6.0 からは `Padded` @test(sake::guests framever400::the_default_host_matches_windows) @kani(user_frame_era_versions)
    ///
    /// 篩型で絞らない: 版はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(SubsystemVersion) -> Result<FrameEra, User32Case>)]
    pub const fn of(version: SubsystemVersion) -> Result<Self, User32Case> {
        match version.major {
            0..=3 => Err(User32Case::SubsystemBeforeFour),
            4 | 5 => Ok(Self::Thin),
            6.. => Ok(Self::Padded),
        }
    }

    /// 太い枠 (WS_THICKFRAME) の幅。
    ///
    /// # 契約
    /// - 後: SM_CXFRAME と SM_CXPADDEDBORDER の和 @test(sake::guests framever400::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (足すだけ)
    #[flux_rs::spec(fn() -> i32)]
    #[must_use]
    pub const fn sizing() -> i32 {
        SM_CXFRAME.saturating_add(SM_CXPADDEDBORDER)
    }

    /// 太い枠の無い、題名の欄のあるウィンドウの枠の幅。
    ///
    /// # 契約
    /// - 後: `Thin` は [`Self::dialog`]、`Padded` は [`Self::sizing`] @test(sake::guests framever400::the_default_host_matches_windows) @test(the_frame_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(FrameEra) -> i32)]
    #[must_use]
    pub const fn captioned(self) -> i32 {
        match self {
            Self::Thin => Self::dialog(),
            Self::Padded => Self::sizing(),
        }
    }

    /// WS_DLGFRAME だけの枠の幅。
    ///
    /// # 契約
    /// - 後: SM_CXFIXEDFRAME @test(sake::guests framever400::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (写すだけ)
    #[flux_rs::spec(fn() -> i32)]
    #[must_use]
    pub const fn dialog() -> i32 {
        SM_CXFIXEDFRAME
    }

    /// 版 6.0 で測った GetSystemMetrics の番号 `index` の値 `value` の、この決まり方での値。
    ///
    /// # 契約
    /// - 後: `Thin` では SM_CXFRAME・SM_CYFRAME に SM_CXPADDEDBORDER を足し、SM_CXPADDEDBORDER は 0。他の番号と `Padded` は `value` のまま @test(sake::guests framever400::the_default_host_matches_windows) @kani(user_frame_era_metrics)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (足すだけ)
    #[flux_rs::spec(fn(FrameEra, i32, i32) -> i32)]
    #[must_use]
    pub const fn metric(self, index: i32, value: i32) -> i32 {
        match (self, index) {
            (Self::Thin, CXFRAME_INDEX | CYFRAME_INDEX) => value.saturating_add(SM_CXPADDEDBORDER),
            (Self::Thin, PADDED_BORDER_INDEX) => 0,
            (Self::Thin | Self::Padded, _) => value,
        }
    }

    /// 版 6.0 で測った NONCLIENTMETRICSA の iBorderWidth と iPaddedBorderWidth `[border, padded]` の、この決まり方での値。
    ///
    /// # 契約
    /// - 後: `Thin` は iBorderWidth に iPaddedBorderWidth を足して iPaddedBorderWidth を 0 にし、`Padded` は変えない @test(sake::guests spi400::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (足すだけ)
    #[flux_rs::spec(fn(FrameEra, [u32; 2]) -> [u32; 2])]
    #[must_use]
    pub const fn nonclient(self, [border, padded]: [u32; 2]) -> [u32; 2] {
        match self {
            Self::Thin => [border.saturating_add(padded), 0],
            Self::Padded => [border, padded],
        }
    }
}
