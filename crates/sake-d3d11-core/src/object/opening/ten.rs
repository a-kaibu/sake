//! D3D10CreateDevice(1) と D3D10CreateDeviceAndSwapChain(1)。

use sake_winapi::args::{ComObject, Flags, Hinstance, Revision, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation};

use super::{Born, Opened, Outs, Plan, planned, refused, resumed};
use crate::cases::D3d11CoreCase;
use crate::object::chain::{E_INVALIDARG, Screen, Seen};
use crate::object::watching::Watching;

/// D3D10_SDK_VERSION。
pub(super) const SDK_TEN: u32 = 29;
/// D3D10_1_SDK_VERSION。
pub(super) const SDK_TEN_ONE: u32 = 32;
/// D3D10CreateDevice で作る装置の能力の段 (D3D_FEATURE_LEVEL_10_0)。
const LEVEL_TEN: u32 = 0xA000;
/// D3D10CreateDevice1 が受ける能力の段 (D3D10_FEATURE_LEVEL1: 10_0・10_1・9_1・9_2・9_3)。
const LEVELS_TEN_ONE: [u32; 5] = [0xA000, 0xA100, 0x9100, 0x9200, 0x9300];

/// Direct3D 10 の装置を作る引数。
#[derive(Clone, Copy)]
struct Ten {
    adapter: u32,
    kind: u32,
    software: u32,
    flags: u32,
    /// 能力の段。版が合わないなら `None`。
    level: Option<u32>,
    device: u32,
    /// 鎖の出力先。装置だけを作る関数は 0。
    chain: u32,
}

/// D3D10 の装置を作る。装置の出力先が無いか段が分からなければ E_INVALIDARG。
fn open_ten(state: Watching<'_>, asked: Ten, desc: Va) -> Opened {
    let fits = match (asked.adapter, asked.kind) {
        (0, 0..=2 | 5) | (1.., 0) if asked.software == 0 => true,
        (0, 3) if asked.software == 0 => false,
        (0, 4 | 6..) | (1.., 5) => false,
        _ => return Err(Halt::Refused(D3d11CoreCase::DriverType.into())),
    };
    let outs = Outs { device: asked.device, level: 0, context: 0, chain: asked.chain };
    let Some(level) = asked.level.filter(|_| fits && asked.device != 0) else {
        return refused(state, outs, Answer::fail(WinError::FILE_NOT_FOUND, E_INVALIDARG));
    };
    planned(state, Plan { adapter: asked.adapter, level, flags: asked.flags, ten: Some(asked.kind), outs }, desc)
}

/// 装置を作る操作。
macro_rules! opening {
    ($($(#[$doc:meta])* $name:ident($args:ty) = |$state:ident, $pattern:pat_param| $body:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Watching<'a>;
            type Ask = Screen;
            type Next = Born;

            fn start($state: Watching<'_>, $pattern: Self::Args) -> Opened {
                $body
            }

            fn resume(state: Watching<'_>, next: Born, seen: Seen) -> Opened {
                resumed(state, next, seen)
            }
        }
    )*};
}

opening! {
    /// D3D10CreateDevice。版は D3D10_SDK_VERSION、装置の段は 10_0。
    ///
    /// # 契約
    /// - 拒む: 測っていないドライバの種類の組、書けない出力先
    /// - 後: 受ける装置は参照 1 で S_OK、最後のエラーは 0。出力先が無いか版が違えば E_INVALIDARG @test(sake_d3d11_core::object::opening::tests::an_older_device_needs_its_version) @test(sake::guests d3d10make::the_default_host_matches_windows)
    CreateDeviceTen((ComObject, ValueType, Hinstance, Flags, Revision, Va)) = |state, (adapter, kind, software, flags, sdk, device)| {
        let level = (sdk.0 == SDK_TEN).then_some(LEVEL_TEN);
        open_ten(state, Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), chain: 0 }, Va::new(0))
    };
    /// D3D10CreateDeviceAndSwapChain。
    ///
    /// # 契約
    /// - 拒む: [`CreateDeviceTen`] の拒むものと、全画面の、測っていない鎖の説明か窓
    /// - 後: [`CreateDeviceTen`] の答えに加えて鎖を書く (装置の参照は 2) @test(sake_d3d11_core::object::opening::tests::an_older_device_needs_its_version) @test(sake::guests d3d10chain::the_default_host_matches_windows)
    CreateDeviceAndSwapChainTen((ComObject, ValueType, Hinstance, Flags, Revision, Va, Va, Va)) = |state, (adapter, kind, software, flags, sdk, desc, chain, device)| {
        let level = (sdk.0 == SDK_TEN).then_some(LEVEL_TEN);
        open_ten(state, Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), chain: chain.get() }, desc)
    };
    /// D3D10CreateDevice1。版は D3D10_1_SDK_VERSION で、段は受ける段だけ。
    ///
    /// # 契約
    /// - 拒む: [`CreateDeviceTen`] の拒むもの
    /// - 後: [`CreateDeviceTen`] の答え @test(sake_d3d11_core::object::opening::tests::an_older_device_needs_its_version) @test(sake::guests d3d10make::the_default_host_matches_windows)
    CreateDeviceTenOne((ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va)) = |state, (adapter, kind, software, flags, level, sdk, device)| {
        let level = Some(level.0).filter(|level| sdk.0 == SDK_TEN_ONE && LEVELS_TEN_ONE.contains(level));
        open_ten(state, Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), chain: 0 }, Va::new(0))
    };
    /// D3D10CreateDeviceAndSwapChain1。
    ///
    /// # 契約
    /// - 拒む: [`CreateDeviceAndSwapChainTen`] の拒むもの
    /// - 後: [`CreateDeviceAndSwapChainTen`] の答え @test(sake_d3d11_core::object::opening::tests::an_older_device_needs_its_version) @test(sake::guests d3d10chain::the_default_host_matches_windows)
    CreateDeviceAndSwapChainTenOne((ComObject, ValueType, Hinstance, Flags, ValueType, Revision, Va, Va, Va)) = |state, (adapter, kind, software, flags, level, sdk, desc, chain, device)| {
        let level = Some(level.0).filter(|level| sdk.0 == SDK_TEN_ONE && LEVELS_TEN_ONE.contains(level));
        open_ten(state, Ten { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, level, device: device.get(), chain: chain.get() }, desc)
    };
}
