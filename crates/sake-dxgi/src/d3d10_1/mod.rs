//! Direct3D 10.1: d3d10_1.dll の `D3D10CreateDevice1`。装置は Direct3D 11 の装置の別の面 ([`crate::d3d11`])。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::api;
use sake::win::args::{ComObject, Flags, Hinstance, Revision, ValueType};
use sake::win::ctx::Ctx;
use crate::d3d11::device::{Ten, open_ten};
use crate::dxgi::Dxgi;

/// D3D10_1_SDK_VERSION。
const SDK_VERSION: u32 = 32;

/// D3D10CreateDevice1 が受ける能力の段 (D3D10_FEATURE_LEVEL1: 10_0・10_1・9_1・9_2・9_3)。
const LEVELS: [u32; 5] = [0xA000, 0xA100, 0x9100, 0x9200, 0x9300];

sake::win::leaf::leaf!(D3d101);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// 実装している d3d10_1 の関数。
static APIS: [sake::win::api::Api; 2] = [api!(D3d101, "D3D10CreateDevice1", create_device), api!(D3d101, "D3D10CreateDeviceAndSwapChain1", create_device_and_swap_chain)];

/// D3D10CreateDevice1。
///
/// # 契約
/// - 拒む: [`open_ten`] の拒むもの
/// - 後: [`open_ten`] の答え。版は D3D10_1_SDK_VERSION で、段は受ける段だけ @test(sake::guests d3d10make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va)) -> Result<Reply, End>)]
fn create_device(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, level, sdk, device): (ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va)) -> Result<Reply, End> {
    let level = Some(level.0).filter(|level| sdk.0 == SDK_VERSION && LEVELS.contains(level));
    open_ten(ctx, "D3D10CreateDevice1", Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), desc: 0, chain: 0 })
}

/// D3D10CreateDeviceAndSwapChain1。
///
/// # 契約
/// - 拒む: [`open_ten`] の拒むもの
/// - 後: [`open_ten`] の答え @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va, Va, Va)) -> Result<Reply, End>)]
fn create_device_and_swap_chain(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, level, sdk, desc, chain, device): (ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va, Va, Va)) -> Result<Reply, End> {
    let level = Some(level.0).filter(|level| sdk.0 == SDK_VERSION && LEVELS.contains(level));
    open_ten(ctx, "D3D10CreateDeviceAndSwapChain1", Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), desc: desc.get(), chain: chain.get() })
}
