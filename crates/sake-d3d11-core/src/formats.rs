//! DXGI_FORMAT ごとの使い道の旗と標本の数。
//!
//! 実機 (guest/d3d11device.golden): 「Microsoft Basic Render Driver」の装置の答え。

/// DXGI_FORMAT_R8G8B8A8_UNORM。
pub const RGBA8_UNORM: u32 = 0x1C;

/// 標本の数の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Samples {
    /// 形が無い: どの数も拒む。
    Unknown,
    /// 1 つだけ。
    One,
    /// 16 まで。
    All,
}

use sake_num::{Absent, OrAbsent as _};
use Samples::{All, One, Unknown};

/// 段の数を答える標本の数の終わり (D3D11_MAX_MULTISAMPLE_SAMPLE_COUNT)。
const MOST_ASKED: u32 = 32;

/// DXGI_FORMAT の番号の順の、使い道の旗 (D3D11_FORMAT_SUPPORT) と標本の数。
static FORMATS: [(u32, Samples); 0x86] = [
    (0x0002_0001, One), (0x0012_10F0, All), (0x02F6_F3FB, All), (0x0272_51FB, All),
    (0x0272_51FB, All), (0x0012_10F0, All), (0x00F6_F3FB, All), (0x0072_51FB, All),
    (0x0072_51FB, All), (0x0012_10F0, All), (0x02FE_F3F3, All), (0x02F6_F3F3, All),
    (0x0272_51F3, All), (0x02F6_F3F3, All), (0x0272_51F3, All), (0x0012_10F0, All),
    (0x02F6_F3FB, All), (0x0272_51FB, All), (0x0272_51FB, All), (0x0012_10B0, All),
    (0x0033_10B0, All), (0x04D2_17B0, One), (0x0052_11B0, One), (0x0012_10F0, All),
    (0x03FE_F3F3, All), (0x0272_51F3, All), (0x02E6_F3F3, All), (0x0012_10F0, All),
    (0x03FE_F3F3, All), (0x01FE_F3F0, All), (0x0272_51F3, All), (0x02F6_F3F3, All),
    (0x0272_51F3, All), (0x0012_10F0, All), (0x02F6_F3F3, All), (0x02F6_F3F3, All),
    (0x0272_51F3, All), (0x02F6_F3F3, All), (0x0272_51F3, All), (0x0012_10F0, All),
    (0x0033_10B0, All), (0x06F6_F7FB, All), (0x0272_51FF, All), (0x0272_51FB, All),
    (0x0012_10B0, All), (0x0033_10B0, All), (0x04D2_17B0, One), (0x0052_11B0, One),
    (0x0012_10F0, All), (0x02F6_F3F3, All), (0x0272_51F3, All), (0x02F6_F3F3, All),
    (0x0272_51F3, All), (0x0012_10F0, All), (0x02F6_F3F3, All), (0x0033_10B0, All),
    (0x06F6_F7F3, All), (0x0272_51F7, All), (0x02F6_F3F3, All), (0x0272_51F3, All),
    (0x0012_10F0, All), (0x02F6_F3F3, All), (0x0272_51F3, All), (0x02F6_F3F3, All),
    (0x0272_51F3, All), (0x02E6_F3F0, All), (0x0000_0000, Unknown), (0x02E6_D3F1, All),
    (0x0082_13F0, One), (0x0082_13F0, One), (0x0012_10E0, One), (0x0092_13E0, One),
    (0x0092_13E0, One), (0x0012_10E0, One), (0x0092_13E0, One), (0x0092_13E0, One),
    (0x0012_10E0, One), (0x0092_13E0, One), (0x0092_13E0, One), (0x0012_10E0, One),
    (0x0092_13E0, One), (0x0092_13E0, One), (0x0012_10E0, One), (0x0092_13E0, One),
    (0x0092_13E0, One), (0x02E6_F3F3, All), (0x02E6_F3F3, All), (0x03FE_F3F3, All),
    (0x00F6_F3F3, All), (0x011A_0020, One), (0x0012_10F0, All), (0x01FE_F3F0, All),
    (0x0012_10F0, All), (0x00F6_F3F0, All), (0x0012_10E0, One), (0x0092_13E0, One),
    (0x0092_13E0, One), (0x0012_10E0, One), (0x0092_13E0, One), (0x0092_13E0, One),
    (0x0282_F320, One), (0x0282_0320, One), (0x0282_1320, One), (0xC282_C320, One),
    (0x0282_C320, One), (0x0282_C320, One), (0x0000_0020, One), (0x0282_0320, One),
    (0x0282_0320, One), (0x0282_0320, One), (0x0000_0000, One), (0x0000_0000, One),
    (0x0000_0000, One), (0x0002_0020, One), (0x0002_0020, One), (0x02E6_F3F3, All),
    (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown),
    (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown),
    (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown),
    (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown), (0x0000_0000, Unknown),
    (0x0000_0000, Unknown), (0x0000_0000, Unknown),
];

/// 形 `format` の使い道の旗と標本の数。
///
/// # 契約
/// - 拒む: 表の外の番号は測っていないので `None`
/// - 後: 表の値 @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn entry(format: u32) -> Option<(u32, Samples)> {
    FORMATS.get(usize::try_from(format).ok()?).copied()
}

/// 形 `format` の使い道の旗。
///
/// # 契約
/// - 後: 表の値、表の外は 0 @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn support(format: u32) -> u32 {
    entry(format).map(|(support, _)| support).absent(Absent::NotFound, 0)
}

/// 形 `format` の標本の数。
///
/// # 契約
/// - 後: 表の値、表の外は `Unknown` @test(sake::guests d3d11formats::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn samples(format: u32) -> Samples {
    entry(format).map(|(_, samples)| samples).absent(Absent::NotFound, Samples::Unknown)
}

/// 質の段を答えない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLevels {
    /// 形が無い: 何も書かず E_INVALIDARG。
    Format,
    /// 0 か 32 より多い標本: 0 を書いて E_FAIL。
    Count,
}

/// 標本 `count` 個の質の段の数。
///
/// # 契約
/// - 拒む: 形が無ければ `Format`、数が 0 か [`MOST_ASKED`] より多ければ `Count`
/// - 後: 受ける数 (16 までの 2 の冪、標本が 1 つだけの形なら 1) は 1、他は 0 @test(sake::guests d3d11formats::the_default_host_matches_windows) @kani(d3d11_sample_counts)
///
/// 篩型で絞らない: 数はどの値でも (全ての語で定まる)
pub const fn quality(samples: Samples, count: u32) -> Result<u32, NoLevels> {
    match (samples, count) {
        (Samples::Unknown, _) => Err(NoLevels::Format),
        (_, 0) => Err(NoLevels::Count),
        (Samples::One, 1) | (Samples::All, 1 | 2 | 4 | 8 | 16) => Ok(1),
        (_, count) if count > MOST_ASKED => Err(NoLevels::Count),
        _ => Ok(0),
    }
}

/// D3D11_CHECK_MULTISAMPLE_QUALITY_LEVELS_TILED_RESOURCE。
const TILED: u32 = 1;

/// 旗の付いた多標本の問い。
#[derive(Clone, Copy, Debug)]
pub struct Sampled {
    /// DXGI_FORMAT の番号。
    pub format: u32,
    /// 標本の数。
    pub count: u32,
    /// D3D11_CHECK_MULTISAMPLE_QUALITY_LEVELS_FLAG。
    pub flags: u32,
}

/// 版 1 の問い (ID3D11Device2::CheckMultisampleQualityLevels1) の、問い `asked` の質の段の数。
///
/// # 契約
/// - 拒む: 測っていない旗なら外側が `None`。内側は [`quality`] の拒むもの
/// - 後: 旗が 0 なら [`quality`] と同じ。旗があれば標本が 1 か 4 のときだけ [`quality`] の数で他は 0、タイルの旗はタイルにできない形も 0 @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub fn flagged_quality(asked: Sampled) -> Option<Result<u32, NoLevels>> {
    let Sampled { format, count, flags } = asked;
    if flags > 3 {
        return None;
    }
    let tiles = !matches!(format, 0 | 5..=8 | 0x13..=0x16 | 0x2c..=0x2f | 0x44 | 0x45 | 0x64..=0x72);
    Some(quality(samples(format), count).map(|levels| {
        let kept = flags == 0 || (matches!(count, 1 | 4) && (flags & TILED == 0 || tiles));
        if kept { levels } else { 0 }
    }))
}

#[cfg(test)]
mod tests;
