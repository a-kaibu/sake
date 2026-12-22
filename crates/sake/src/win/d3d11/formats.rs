//! DXGI_FORMAT ごとの使い道 (CheckFormatSupport) と標本の数 (CheckMultisampleQualityLevels)。
//!
//! 実機 (guest/d3d11device.golden): 「Microsoft Basic Render Driver」の装置の答え。

use crate::end::End;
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

/// 標本 `count` 個の質の段の数。
///
/// # 契約
/// - 拒む: 測っていない数 (1・2・4・8・16 の他) は `None`
/// - 後: 形があれば段の数 (受けない数は 0)、無ければ E_INVALIDARG @test(sake::guests d3d11device::the_default_host_matches_windows) @kani(d3d11_sample_counts)
///
/// 篩型で絞らない: 数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Samples, u32) -> Option<Result<u32, u32>>)]
pub(super) const fn quality(samples: Samples, count: u32) -> Option<Result<u32, u32>> {
    match (samples, count) {
        (Samples::Unknown, 1 | 2 | 4 | 8 | 16) => Some(Err(E_INVALIDARG)),
        (Samples::One, 1) | (Samples::All, 1 | 2 | 4 | 8 | 16) => Some(Ok(1)),
        (Samples::One, 2 | 4 | 8 | 16) => Some(Ok(0)),
        _ => None,
    }
}

/// ID3D11Device::CheckFormatSupport。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号の形、書けない出力先なら `End`
/// - 後: 使い道の旗を書いて S_OK。使い道の無い形は 0 を書いて E_FAIL @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn check_format_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckFormatSupport";
    ctx.dll().device(API, this)?;
    let (support, _) = of(API, format)?;
    put(ctx, API, out, &support.to_le_bytes())?;
    Ok(Reply::Return(if support == 0 { E_FAIL } else { S_OK }))
}

/// ID3D11Device::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号の形か標本の数、書けない出力先なら `End`
/// - 後: 段の数を書いて S_OK、形が無ければ 0 を書いて E_INVALIDARG @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckMultisampleQualityLevels";
    ctx.dll().device(API, this)?;
    let (_, samples) = of(API, format)?;
    let answer = quality(samples, count).ok_or(unsupported(API, D3d11Case::SampleCount))?;
    put(ctx, API, out, &answer.unwrap_or(0).to_le_bytes())?;
    Ok(Reply::Return(answer.err().unwrap_or(S_OK)))
}
