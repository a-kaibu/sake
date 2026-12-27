//! AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM の流れ: 混ぜる形式と違う周波数の区画の大きさと、装置が取るフレームの数。
//!
//! Windows 実機 (guest/wasapiconvert.golden) で測った。装置は変換のフィルタのために、初めに取るときだけ 3 周期と余分を取り、
//! 後は 10 ミリ秒の分ずつ取る。余分は流れで一度だけで、Stop や Reset でも戻らない。

use sake_save::Save;

use super::format::RATE;

/// 変換の質 (AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY を付けたか)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Quality {
    /// 付けない。
    Fast,
    /// 付けた。
    Default,
}

/// 測った周波数と、区画の最も少ないフレームの数 (速い変換、質の良い変換)。
const LEAST: [(u32, u32, u32); 13] = [
    (8_000, 190, 242),
    (11_025, 258, 310),
    (12_000, 278, 330),
    (16_000, 366, 418),
    (22_050, 500, 552),
    (24_000, 542, 594),
    (32_000, 718, 770),
    (44_100, 984, 1036),
    (48_000, 1056, 1056),
    (88_200, 1962, 2056),
    (96_000, 2136, 2238),
    (176_400, 3918, 4106),
    (192_000, 4266, 4470),
];
/// 装置が初めに取る周期の数。
const PRIMED: u64 = 3;
/// 区画の長さの、測った最も長い値 (100 ナノ秒の数。10 秒)。
const LONGEST: u64 = 100_000_000;

/// 周波数 `rate` の流れの、区画の最も少ないフレームの数。
///
/// # 契約
/// - 拒む: 測っていない周波数は `None`
/// - 後: 測った表の値 @test(the_least_buffer_follows_the_measured_table)
#[must_use]
pub fn least(rate: u32, quality: Quality) -> Option<u32> {
    LEAST.iter().find(|(measured, _, _)| *measured == rate).map(|(_, fast, fine)| match quality {
        Quality::Fast => *fast,
        Quality::Default => *fine,
    })
}

/// 長さ `length` (100 ナノ秒の数) を頼まれた、周波数 `rate` の区画のフレームの数。
///
/// # 契約
/// - 拒む: 測っていない周波数と、10 秒より長い長さは `None`
/// - 後: 長さの間のフレームの数を四捨五入した数で、少なくとも [`least`] @test(the_least_buffer_follows_the_measured_table) @test(sake::guests wasapiconvert::the_default_host_matches_windows)
#[must_use]
pub fn frames(length: u64, rate: u32, quality: Quality) -> Option<u32> {
    let least = least(rate, quality).filter(|_| length <= LONGEST)?;
    let asked = length.saturating_mul(u64::from(rate)).saturating_add(5_000_000).div_euclid(10_000_000);
    u32::try_from(asked).ok().map(|asked| asked.max(least))
}

/// 流れが始まってから、装置が取ろうとした周期を `periods` 回重ねた後の、取るフレームの数の合計。
///
/// # 契約
/// - 後: 周期が 0 なら 0。他は `periods + 2` 周期の分に、混ぜる周波数より低ければ 7 (質が良ければ 33) フレームを足して切り上げた数、高ければ
///   3 + 4.5 (質が良ければ 30) × 周波数 / 48000 を足して切り捨てた数。同じ周波数なら足さない @test(the_first_take_carries_the_filter) @test(sake::guests wasapiconvert::the_default_host_matches_windows)
#[must_use]
pub fn consumed(rate: u32, quality: Quality, periods: u64) -> u64 {
    if periods == 0 {
        return 0;
    }
    // 100 倍の周期の数のフレーム。
    let hundredths = periods.saturating_add(PRIMED - 1).saturating_mul(u64::from(rate));
    let extra = match quality {
        Quality::Fast => 7,
        Quality::Default => 33,
    };
    match rate.cmp(&RATE) {
        core::cmp::Ordering::Less => hundredths.div_ceil(100).saturating_add(extra),
        core::cmp::Ordering::Equal => hundredths.div_euclid(100),
        core::cmp::Ordering::Greater => {
            let per_96000 = match quality {
                Quality::Fast => 9,
                Quality::Default => 60,
            };
            hundredths.saturating_mul(960).saturating_add(288_000).saturating_add(u64::from(rate).saturating_mul(per_96000)).div_euclid(96_000)
        }
    }
}

#[cfg(test)]
mod tests;
