//! DXGI_FORMAT ごとの使い道 (CheckFormatSupport) と標本の数 (CheckMultisampleQualityLevels)。
//!
//! 実機 (guest/d3d11device.golden): 「Microsoft Basic Render Driver」の装置の答え。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::put;
use crate::win::dxgi::{Dxgi, E_FAIL, E_INVALIDARG};
use crate::win::ole32::com::S_OK;

/// DXGI_FORMAT_R8G8B8A8_UNORM。
pub(super) const RGBA8_UNORM: u32 = 0x1C;

/// 標本の数の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Samples {
    /// 形が無い: どの数も拒む。
    Unknown,
    /// 1 つだけ。
    One,
    /// 16 まで。
    All,
}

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
/// - 拒む: 表の外の番号は測っていないので `End`
/// - 後: 表の値 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<(u32, Samples), End>)]
pub(super) fn of(api: &'static str, format: u32) -> Result<(u32, Samples), End> {
    let entry = usize::try_from(format).ok().and_then(|format| FORMATS.get(format));
    entry.copied().ok_or(unsupported(api, D3d11Case::Format))
}

/// 形 `format` の使い道の旗。
///
/// # 契約
/// - 後: 表の値、表の外は 0 @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(in crate::win) fn support(format: u32) -> u32 {
    usize::try_from(format).ok().and_then(|format| FORMATS.get(format)).map_or(0, |(support, _)| *support)
}

/// 形 `format` の標本の数。
///
/// # 契約
/// - 後: 表の値、表の外は `Unknown` @test(sake::guests d3d11formats::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Samples)]
pub(super) fn samples(format: u32) -> Samples {
    usize::try_from(format).ok().and_then(|format| FORMATS.get(format)).map_or(Samples::Unknown, |(_, samples)| *samples)
}

/// 質の段を答えない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoLevels {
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
#[flux_rs::spec(fn(Samples, u32) -> Result<u32, NoLevels>)]
pub(super) const fn quality(samples: Samples, count: u32) -> Result<u32, NoLevels> {
    match (samples, count) {
        (Samples::Unknown, _) => Err(NoLevels::Format),
        (_, 0) => Err(NoLevels::Count),
        (Samples::One, 1) | (Samples::All, 1 | 2 | 4 | 8 | 16) => Ok(1),
        (_, count) if count > MOST_ASKED => Err(NoLevels::Count),
        _ => Ok(0),
    }
}

/// ID3D11Device::CheckFormatSupport。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けない出力先 (NULL も) は access violation
/// - 後: 使い道の旗を書いて S_OK。使い道の無い形と、名のある番号の外の形は 0 を書いて E_FAIL @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11formats::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn check_format_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, out): (u32, u32, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CheckFormatSupport", this)?;
    let support = support(format);
    let answer = if support == 0 { E_FAIL } else { S_OK };
    Ok(ctx.write_or_raise(out, &support.to_le_bytes())?.err().unwrap_or(Reply::Return(answer)))
}

/// ID3D11Device::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でないポインタ、書けない出力先なら `End`
/// - 後: 形が無いか出力先が NULL なら何も書かず E_INVALIDARG。他は [`quality`] の段の数を書いて S_OK で、段を答えない数なら 0 を書いて E_FAIL @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11formats::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckMultisampleQualityLevels";
    ctx.dll().device(API, this)?;
    let (levels, answer) = match quality(samples(format), count) {
        _ if out == 0 => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Format) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Count) => (0, E_FAIL),
        Ok(levels) => (levels, S_OK),
    };
    put(ctx, API, out, &levels.to_le_bytes())?;
    Ok(Reply::Return(answer))
}
