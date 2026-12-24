//! d3d9.dll の関数 (Direct3DCreate9) と、IDirect3D9 のアダプターへの問いの方法。答えは [`super::adapter`] の表。

use crate::win::args::{Bool32, ComObject, D3dFormat, Flags, Index, Revision, ValueType};
use super::adapter::{Answer, DISPLAY_MODE, IDENTIFIER, IDENTIFIERS, adapter_caps, conversion, depth_match, device_format, device_type, mode, mode_count, samples};
use super::image::put_words;
use super::object::{Kind, new_object};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::identified;
use crate::win::error::WinError;
use crate::win::user32::monitors::PRIMARY;

/// 実装している d3d9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DCreate9", typed direct3d_create9),
];

/// Direct3DCreate9 が受ける版か。
///
/// 実機 (guest/d3d9caps.golden): 最も高いビット (デバッグの版の印) を除いた 31 と 32 と、220 を受ける。
///
/// # 契約
/// - 後: 31・32・0x8000001f・0x80000020・220 なら真 @test(sake::guests d3d9caps::the_default_host_matches_windows) @kani(d3d9_versions)
///
/// 篩型で絞らない: 版はどの値でも (全ての語で定まる)
pub(super) const fn known_version(version: u32) -> bool {
    matches!(version & 0x7FFF_FFFF, 31 | 32) || version == 220
}

/// Direct3DCreate9。
///
/// 実機 (guest/d3d9caps.golden): 初めて拒んだときと初めて受けたときだけ、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けないか、尽きた資源なら `End`
/// - 後: 受ける版なら参照 1 の新しい IDirect3D9、他は NULL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (Revision,)) -> Result<Reply, End>)]
fn direct3d_create9(ctx: &mut Ctx<'_, '_, D3d9>, (version,): (Revision,)) -> Result<Reply, End> {
    let known = known_version(version.0);
    let d3d = ctx.dll_mut();
    let seen = if known { &mut d3d.accepted } else { &mut d3d.refused };
    if !std::mem::replace(seen, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if !known {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(new_object(ctx, 1, Kind::Factory)?))
}

/// 表の答えを返す。
fn answered(api: &'static str, answer: Option<Answer>) -> Result<Reply, End> {
    answer.map(|answer| Reply::Return(answer.code())).ok_or(unsupported(api, D3d9Case::UnmeasuredCheck))
}

/// IDirect3D9::GetAdapterCount — 画面は一つ。
///
/// # 契約
/// - 拒む: IDirect3D9 でなければ `End`
/// - 後: 1 @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_adapter_count(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().factory("IDirect3D9::GetAdapterCount", this.0)?;
    Ok(Reply::Return(1))
}

/// IDirect3D9::GetAdapterIdentifier。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない旗、書けない出力先なら `End`
/// - 後: 旗 0 と D3DENUM_WHQL_LEVEL なら D3DADAPTER_IDENTIFIER9 を書いて D3D_OK、旗 1 と無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_identifier(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, flags, out): (ComObject, Index, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::GetAdapterIdentifier";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 || flags.0 == 1 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let bytes: [u8; IDENTIFIER] = identified(&IDENTIFIERS, flags.0).ok_or(unsupported(API, D3d9Case::IdentifierFlags))?;
    abi::write_bytes(ctx.process(), ctx.env(), out, &bytes).or_unsupported(API, D3d9Case::UnwritableOut)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3D9::GetAdapterModeCount。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない形式なら `End`
/// - 後: 形式の表示モードの数。無いアダプターは 0 @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn get_adapter_mode_count(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, format): (ComObject, Index, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::GetAdapterModeCount";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(mode_count(format.0).ok_or(unsupported(API, D3d9Case::UnmeasuredCheck))?))
}

/// IDirect3D9::EnumAdapterModes。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない形式、書けない出力先なら `End`
/// - 後: 在る番号なら D3DDISPLAYMODE を書いて D3D_OK、無いアダプターか番号なら INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, D3dFormat, Index, Va)) -> Result<Reply, End>)]
pub(super) fn enum_adapter_modes(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, format, index, out): (ComObject, Index, D3dFormat, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::EnumAdapterModes";
    ctx.dll().factory(API, this.0)?;
    mode_count(format.0).ok_or(unsupported(API, D3d9Case::UnmeasuredCheck))?;
    let Some(words) = mode(format.0, index.0).filter(|_| adapter.0 == 0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, API, out.get(), words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3D9::GetAdapterDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、書けない出力先なら `End`
/// - 後: 今の表示モードを書いて D3D_OK。無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_display_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::GetAdapterDisplayMode";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    put_words(ctx, API, out.get(), &DISPLAY_MODE)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3D9::CheckDeviceType。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Reply, End>)]
pub(super) fn check_device_type(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, display, back, windowed): (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CheckDeviceType";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    answered(API, device_type(kind.0, display.0, back.0, windowed.0 != 0))
}

/// IDirect3D9::CheckDeviceFormat。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn check_device_format(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, display, usage, resource, format): (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CheckDeviceFormat";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    answered(API, device_format(kind.0, display.0, (usage.0, resource.0), format.0))
}

/// IDirect3D9::CheckDeviceMultiSampleType。質の数の出力先は NULL でも良い。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない組、書けない出力先なら `End`
/// - 後: 実機の答えと質の数。無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn check_device_multi_sample_type(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, format, windowed, count, out): (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CheckDeviceMultiSampleType";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (answer, quality) = samples(kind.0, format.0, windowed.0 != 0, count.0).ok_or(unsupported(API, D3d9Case::UnmeasuredCheck))?;
    if out.get() != 0 {
        put_words(ctx, API, out.get(), &[quality])?;
    }
    Ok(Reply::Return(answer.code()))
}

/// IDirect3D9::CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn check_depth_stencil_match(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, display, target, depth): (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CheckDepthStencilMatch";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    answered(API, depth_match(kind.0, display.0, target.0, depth.0))
}

/// IDirect3D9::CheckDeviceFormatConversion。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、0 番でないアダプター、測っていない組なら `End`
/// - 後: 実機の答え @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, D3dFormat, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn check_device_format_conversion(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, source, target): (ComObject, Index, ValueType, D3dFormat, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CheckDeviceFormatConversion";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Err(unsupported(API, D3d9Case::UnmeasuredCheck));
    }
    answered(API, conversion(kind.0, source.0, target.0))
}

/// IDirect3D9::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない装置の種類、書けない出力先なら `End`
/// - 後: 装置の種類の D3DCAPS9 (拒む種類なら全て 0) と答え。無いアダプターは INVALIDCALL で何も書かない @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_caps(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::GetDeviceCaps";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let caps = adapter_caps(kind.0).ok_or(unsupported(API, D3d9Case::UnmeasuredCheck))?;
    put_words(ctx, API, out.get(), &caps.words)?;
    Ok(Reply::Return(caps.answer.code()))
}

/// IDirect3D9::GetAdapterMonitor。
///
/// # 契約
/// - 拒む: IDirect3D9 でなければ `End`
/// - 後: ただ一つの画面。無いアダプターは NULL @test(sake::guests d3d9caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn get_adapter_monitor(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter): (ComObject, Index)) -> Result<Reply, End> {
    ctx.dll().factory("IDirect3D9::GetAdapterMonitor", this.0)?;
    Ok(Reply::Return(if adapter.0 == 0 { PRIMARY } else { 0 }))
}
