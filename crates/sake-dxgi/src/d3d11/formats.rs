//! DXGI_FORMAT ごとの使い道 (CheckFormatSupport) と標本の数 (CheckMultisampleQualityLevels) を尋ねる方法。表は [`sake_d3d11_core::formats`]。
//!
//! 実機 (guest/d3d11device.golden): 「Microsoft Basic Render Driver」の装置の答え。

use sake_d3d11_core::formats::Sampled;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, DxgiFormat, Flags};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::put;
use crate::dxgi::{Dxgi, E_FAIL, E_INVALIDARG};
use sake::win::ole32::com::S_OK;
use sake_d3d11_core::formats::{NoLevels, entry, flagged_quality, quality, samples, support};

/// 形 `format` の使い道の旗。
///
/// # 契約
/// - 拒む: 表の外の番号は測っていないので `End`
/// - 後: 表の値 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn of(api: &'static str, format: u32) -> Result<u32, End> {
    entry(format).map(|(support, _)| support).ok_or(unsupported(api, D3d11Case::Format))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, Va)) -> Result<Reply, End>)]
pub(super) fn check_format_support(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, out): (ComObject, DxgiFormat, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CheckFormatSupport", this.0)?;
    write_support(ctx, support(format.0), out)
}

/// 使い道の旗 `support` を `out` へ書き、旗が無ければ E_FAIL を答える。
///
/// # 契約
/// - 後: 旗を書いて S_OK、旗が 0 なら 0 を書いて E_FAIL。書けない出力先は access violation @test(sake::guests d3d11formats::the_default_host_matches_windows) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と旗はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, u32, Va) -> Result<Reply, End>)]
pub(super) fn write_support(ctx: &mut Ctx<'_, '_, Dxgi>, support: u32, out: Va) -> Result<Reply, End> {
    let answer = if support == 0 { E_FAIL } else { S_OK };
    Ok(Reply::after(ctx.write_or_raise(out, &support.to_le_bytes())?, Reply::Return(answer)))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, out): (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckMultisampleQualityLevels";
    ctx.dll().device(API, this.0)?;
    let (levels, answer) = match quality(samples(format.0), count.0) {
        _ if out.get() == 0 => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Format) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Count) => (0, E_FAIL),
        Ok(levels) => (levels, S_OK),
    };
    put(ctx, API, out.get(), &levels.to_le_bytes())?;
    Ok(Reply::Return(answer))
}

/// ID3D11Device2::CheckMultisampleQualityLevels1。
///
/// # 契約
/// - 拒む: 装置でないポインタ、測っていない旗、書けない出力先なら `End`
/// - 後: 形が無いか出力先が NULL なら何も書かず E_INVALIDARG。他は [`flagged_quality`] の段の数を書いて S_OK で、段を答えない数なら 0 を書いて E_FAIL @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, DataLength, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, flags, out): (ComObject, DxgiFormat, DataLength, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device2::CheckMultisampleQualityLevels1";
    ctx.dll().device(API, this.0)?;
    let levels = flagged_quality(Sampled { format: format.0, count: count.0, flags: flags.0 }).ok_or(unsupported(API, D3d11Case::SampleFlags))?;
    let (levels, answer) = match levels {
        _ if out.get() == 0 => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Format) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(NoLevels::Count) => (0, E_FAIL),
        Ok(levels) => (levels, S_OK),
    };
    put(ctx, API, out.get(), &levels.to_le_bytes())?;
    Ok(Reply::Return(answer))
}
