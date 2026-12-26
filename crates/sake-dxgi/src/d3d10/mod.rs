//! Direct3D 10: d3d10.dll の `D3D10CreateDevice`。装置は Direct3D 11 の装置の別の面 ([`crate::d3d11`])。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::api;
use sake::win::args::{ComObject, Flags, Hinstance, Revision, ValueType};
use sake::win::ctx::Ctx;
use crate::d3d11::device::{Ten, open_ten};
use crate::dxgi::Dxgi;

/// D3D10_SDK_VERSION。
const SDK_VERSION: u32 = 29;

/// D3D10CreateDevice で作る装置の能力の段 (D3D_FEATURE_LEVEL_10_0)。
const LEVEL: u32 = 0xA000;

sake::win::leaf::leaf!(D3d10);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// 実装している d3d10 の関数。
static APIS: [sake::win::api::Api; 2] = [api!(D3d10, "D3D10CreateDevice", create_device), api!(D3d10, "D3D10CreateDeviceAndSwapChain", create_device_and_swap_chain)];

/// D3D10CreateDevice。
///
/// # 契約
/// - 拒む: [`open_ten`] の拒むもの
/// - 後: [`open_ten`] の答え。版は D3D10_SDK_VERSION、装置の段は 10_0 @test(sake::guests d3d10make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Revision, Va)) -> Result<Reply, End>)]
fn create_device(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, sdk, device): (ComObject, ValueType, Hinstance, Flags, Revision, Va)) -> Result<Reply, End> {
    let level = (sdk.0 == SDK_VERSION).then_some(LEVEL);
    open_ten(ctx, "D3D10CreateDevice", Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), desc: 0, chain: 0 })
}

/// D3D10CreateDeviceAndSwapChain。
///
/// # 契約
/// - 拒む: [`open_ten`] の拒むもの
/// - 後: [`open_ten`] の答え @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Revision, Va, Va, Va)) -> Result<Reply, End>)]
fn create_device_and_swap_chain(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, sdk, desc, chain, device): (ComObject, ValueType, Hinstance, Flags, Revision, Va, Va, Va)) -> Result<Reply, End> {
    let level = (sdk.0 == SDK_VERSION).then_some(LEVEL);
    open_ten(ctx, "D3D10CreateDeviceAndSwapChain", Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), desc: desc.get(), chain: chain.get() })
}
