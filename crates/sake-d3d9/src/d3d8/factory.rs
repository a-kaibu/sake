//! d3d8.dll の関数 (Direct3DCreate8) と、IDirect3D8 のアダプターへの問いの方法。答えは [`super::adapter`] の表。

use sake::win::args::{Bool32, ComObject, D3dFormat, Flags, Index, Revision, ValueType};
use super::screen::display_mode;
use super::adapter::{IDENTIFIER, IDENTIFIERS, adapter_caps, depth_match, device_format, device_type, mode, mode_count, samples};
use super::image::put_words;
use super::object::{Kind, new_object};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::{Answer, identified};
use sake::win::error::WinError;
use sake_user32::monitors::PRIMARY;

/// 実装している d3d8 の関数。
pub static APIS: [Api; 1] = [
    api!(D3d8, "Direct3DCreate8", direct3d_create8),
];

/// Direct3DCreate8 が受ける版か。
///
/// # 契約
/// - 後: 120・220・221 なら真 @test(sake::guests d3d8caps::the_default_host_matches_windows) @kani(d3d8_versions)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn accepts(version: u32) -> bool {
    matches!(version, 120 | 220 | 221)
}

/// Direct3DCreate8。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 受ける版なら参照 1 の新しい IDirect3D8、他は NULL。最後のエラーはプロセスの初めの呼び出しで 0 になり、後は変わらない @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (Revision,)) -> Result<Reply, End>)]
fn direct3d_create8(ctx: &mut Ctx<'_, '_, D3d8>, (version,): (Revision,)) -> Result<Reply, End> {
    if !std::mem::replace(&mut ctx.dll_mut().created, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if !accepts(version.0) {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(new_object(ctx, 1, None, Kind::Factory)?))
}

/// IDirect3D8 `this` の、アダプター 0 への問いの答え。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない問いなら `api` の `End`
/// - 後: 無いアダプターは INVALIDCALL、他は `answer` の番号 @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn answered(ctx: &Ctx<'_, '_, D3d8>, api: &'static str, this: u32, adapter: u32, answer: Option<Answer>) -> Result<Reply, End> {
    ctx.dll().factory(api, this)?;
    if adapter != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    answer.map(|answer| Reply::Return(answer.code())).ok_or(unsupported(api, D3d8Case::UnmeasuredCheck))
}

/// IDirect3D8::RegisterSoftwareDevice — 登録できるソフトウェアの装置は無い。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ `End`
/// - 後: INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn register_software_device(ctx: &mut Ctx<'_, '_, D3d8>, (this, _routine): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::RegisterSoftwareDevice";
    ctx.dll().factory(API, this.0)?;
    Ok(Reply::Return(INVALIDCALL))
}

/// IDirect3D8::GetAdapterCount — 画面は一つ。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ `End`
/// - 後: 1 @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_adapter_count(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetAdapterCount";
    ctx.dll().factory(API, this.0)?;
    Ok(Reply::Return(1))
}

/// IDirect3D8::GetAdapterIdentifier。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら `End`
/// - 後: 旗 0 と D3DENUM_NO_WHQL_LEVEL (2) なら D3DADAPTER_IDENTIFIER8 を書いて D3D_OK、他の旗は全て 0 を書いて INVALIDCALL、無いアダプターは何も書かず INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_identifier(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, flags, out): (ComObject, Index, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetAdapterIdentifier";
    ctx.dll().factory(API, this.0)?;
    let known = if adapter.0 == 0 { identified(&IDENTIFIERS, flags.0) } else { None };
    let (bytes, answer) = match known {
        Some(bytes) => (bytes, D3D_OK),
        None => ([0; IDENTIFIER], INVALIDCALL),
    };
    abi::write_bytes(ctx.process(), ctx.env(), out, &bytes).or_unsupported(API, D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(answer))
}

/// IDirect3D8::GetAdapterModeCount。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ `End`
/// - 後: 表示モードの数。無いアダプターは 0 @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn get_adapter_mode_count(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetAdapterModeCount";
    ctx.dll().factory(API, this.0)?;
    Ok(Reply::Return(if adapter.0 == 0 { mode_count() } else { 0 }))
}

/// IDirect3D8::EnumAdapterModes。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら `End`
/// - 後: 在る番号なら D3DDISPLAYMODE を書いて D3D_OK、無いアダプターか番号なら INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Index, Va)) -> Result<Reply, End>)]
pub(super) fn enum_adapter_modes(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, index, out): (ComObject, Index, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::EnumAdapterModes";
    ctx.dll().factory(API, this.0)?;
    let Some(words) = mode(index.0).filter(|_| adapter.0 == 0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3D8::GetAdapterDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら `End`
/// - 後: 今の表示モードを書いて D3D_OK。無いアダプターは INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_display_mode(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetAdapterDisplayMode";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shown = display_mode(ctx);
    put_words(ctx, API, out.get(), &shown)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3D8::CheckDeviceType。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Reply, End>)]
pub(super) fn check_device_type(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, display, back, windowed): (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::CheckDeviceType";
    answered(ctx, API, this.0, adapter.0, device_type(kind.0, display.0, back.0, windowed.0 != 0))
}

/// IDirect3D8::CheckDeviceFormat。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn check_device_format(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, display, usage, resource, format): (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::CheckDeviceFormat";
    answered(ctx, API, this.0, adapter.0, device_format(kind.0, display.0, (usage.0, resource.0), format.0))
}

/// IDirect3D8::CheckDeviceMultiSampleType。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType)) -> Result<Reply, End>)]
pub(super) fn check_device_multi_sample_type(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, format, windowed, count): (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::CheckDeviceMultiSampleType";
    answered(ctx, API, this.0, adapter.0, samples(kind.0, format.0, windowed.0 != 0, count.0))
}

/// IDirect3D8::CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら `End`
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Reply, End>)]
pub(super) fn check_depth_stencil_match(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, display, target, depth): (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::CheckDepthStencilMatch";
    answered(ctx, API, this.0, adapter.0, depth_match(kind.0, display.0, target.0, depth.0))
}

/// IDirect3D8::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3D8 でない、測っていない装置の種類、書けない出力先なら `End`
/// - 後: 装置の種類の D3DCAPS8 (拒む種類なら全て 0) と答え。無いアダプターは INVALIDCALL で何も書かない @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_caps(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetDeviceCaps";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let caps = adapter_caps(kind.0).ok_or(unsupported(API, D3d8Case::UnmeasuredCheck))?;
    put_words(ctx, API, out.get(), &caps.words)?;
    Ok(Reply::Return(caps.answer.code()))
}

/// IDirect3D8::GetAdapterMonitor。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ `End`
/// - 後: ただ一つの画面。無いアダプターは NULL @test(sake::guests d3d8caps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn get_adapter_monitor(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::GetAdapterMonitor";
    ctx.dll().factory(API, this.0)?;
    Ok(Reply::Return(if adapter.0 == 0 { PRIMARY } else { 0 }))
}
