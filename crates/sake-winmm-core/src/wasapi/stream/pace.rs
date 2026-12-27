//! 装置が流れから取る速さ。

use sake_save::Save;

use crate::wasapi::convert::{self, Quality};

/// 混ぜる形式の周波数のままの流れから、装置が一度に取るフレームの数。
pub(super) const PERIOD_FRAMES: u32 = 480;

/// 装置が流れから取る速さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pace {
    /// 混ぜる形式の周波数のまま、境ごとに 480 フレーム。
    Device,
    /// 変換する流れ ([`convert::consumed`])。
    Converting {
        /// 流れの周波数。
        rate: u32,
        /// 変換の質。
        quality: Quality,
        /// これまでに取った周期の数。
        periods: u64,
    },
}

impl Pace {
    /// 格子の境を `passed` 回過ぎる間に、装置が取ろうとするフレームの数。
    ///
    /// # 契約
    /// - 後: 混ぜる周波数のままなら境ごとに 480、変換するなら [`convert::consumed`] の差 @test(a_converting_stream_is_primed_once)
    pub(super) fn wanted(self, passed: u64) -> u64 {
        match self {
            Pace::Device => passed.saturating_mul(u64::from(PERIOD_FRAMES)),
            Pace::Converting { rate, quality, periods } => convert::consumed(rate, quality, periods.saturating_add(passed)).saturating_sub(convert::consumed(rate, quality, periods)),
        }
    }
}

/// 溜まりが `queued` フレームの流れから、装置が `wanted` フレームを取ろうとするときに取る数。
///
/// # 契約
/// - 後: `wanted` と溜まりの少ない方 @kani(wasapi_taken) @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::sig(fn(queued: u32, u64) -> u32{v: v <= queued})]
pub(super) fn taken(queued: u32, wanted: u64) -> u32 {
    match u32::try_from(wanted) {
        Ok(wanted) if wanted < queued => wanted,
        _ => queued,
    }
}
