//! 装置: D3D11CreateDevice と、装置そのものを尋ねる ID3D11Device の方法。

use sake_d3d11_core::ten::Support;
use sake_d3d11_core::address::Table;
use kome::ThreadId;
use sake_d3d11_core::gate::Gate;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, DataLength, Flags, Hinstance, Number, Revision, ValueType, WorkOrder};
use super::Kind as Child;
use sake_d3d11_core::device::{Accepted, accepted, known_level};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::watches::Watches;
use crate::dxgi::object::{Kind, face, place, put};
use sake_d3d11_core::faces::{Face, Shape};
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, SDK_COMPONENT_MISSING, SOFTWARE_ADAPTER, S_FALSE, UNSUPPORTED};
use crate::dxgi::swap::spec::{ALPHA_IGNORE, Legacy, legacy};
use crate::dxgi::swap::{Flaw, Plan, chain_on, plan};
use sake::win::args::Hwnd;
use sake::win::ole32::com::S_OK;
mod creation;
mod opening;
mod queries;
mod pacing;
use creation::*;
pub(crate) use opening::*;
pub(super) use queries::*;
pub(crate) use pacing::*;

/// 実装している d3d11 の関数。
pub static APIS: [Api; 2] = [
    api!(D3d11, "D3D11CreateDevice", create_device),
    api!(D3d11, "D3D11CreateDeviceAndSwapChain", create_device_and_swap_chain),
];

/// D3D11_SDK_VERSION。
const SDK_VERSION: u32 = 7;

/// D3D_DRIVER_TYPE_UNKNOWN。
const UNKNOWN: u32 = 0;
/// D3D_DRIVER_TYPE_HARDWARE。
const HARDWARE: u32 = 1;
/// D3D_DRIVER_TYPE_WARP。
const WARP: u32 = 5;

/// 段の並びを渡さないときの能力の段。
const DEFAULT_LEVEL: u32 = 0xB000;

/// D3D11_CREATE_DEVICE_SINGLETHREADED と D3D10_CREATE_DEVICE_SINGLETHREADED。
const SINGLE_THREADED: u32 = 1;
/// D3D10_DRIVER_TYPE_NULL。
const NULL_TEN: u32 = 2;
/// D3D11_CREATE_DEVICE_BGRA_SUPPORT。
const BGRA_SUPPORT: u32 = 0x20;
/// 装置の状態。
#[derive(Debug, Save)]
pub(crate) struct Device {
    /// 能力の段 (D3D_FEATURE_LEVEL)。
    #[save(1)]
    level: u32,
    /// 作った旗 (D3D11_CREATE_DEVICE_FLAG)。
    #[save(2)]
    flags: u32,
    /// 描画器の中の誤りを例外にする旗 (D3D11_RAISE_FLAG)。
    #[save(3)]
    raise: u32,
    /// 描画器の仕事の順 (IDXGIDevice の GPUThreadPriority)。
    #[save(4, absent = 0)]
    urgency: i32,
    /// 出すのを待つ画面の数の上限 (IDXGIDevice1 の MaximumFrameLatency)。
    #[save(5, absent = LATENCY)]
    latency: u32,
    /// D3D10CreateDevice で作った装置の、ドライバの種類 (D3D10_DRIVER_TYPE)。D3D11 の装置は `None`。
    #[save(6, absent = None)]
    ten: Option<u32>,
    /// ID3D10Multithread::SetMultithreadProtected で決めた守りの旗。決めていなければ `None`。
    #[save(7, absent = None)]
    protected: Option<bool>,
    /// ID3D10Multithread::Enter の錠。
    #[save(8, absent = Gate::default())]
    pub(crate) gate: Gate<ThreadId>,
}

/// 作った装置の、出すのを待つ画面の数の上限。
const LATENCY: u32 = 3;

impl Device {
    /// D3D10 の装置としての、D3D11 の旗が `support` の形 `format` の旗。
    pub(crate) const fn ten_support(&self, format: u32, support: u32) -> u32 {
        sake_d3d11_core::ten::format_support(Support { format, level: self.level, uses: support })
    }

    /// D3D10 の装置としての頂点のバッファの口の数。
    pub(crate) const fn vertex_slots(&self) -> u32 {
        sake_d3d11_core::ten::vertex_slots(self.level)
    }

    /// 青が先の形式で描けるか (D3D11_CREATE_DEVICE_BGRA_SUPPORT)。
    pub(crate) const fn draws_bgra(&self) -> bool {
        self.flags & BGRA_SUPPORT != 0
    }

    /// 何も描かないドライバ (D3D10_DRIVER_TYPE_NULL) の装置か。
    pub(crate) const fn draws_nothing(&self) -> bool {
        matches!(self.ten, Some(NULL_TEN))
    }

    /// 能力の段 (D3D_FEATURE_LEVEL)。
    pub(crate) const fn level(&self) -> u32 {
        self.level
    }

    /// D3D10 の装置か。
    pub(crate) const fn is_ten(&self) -> bool {
        self.ten.is_some()
    }

    /// 守りの旗。初めは D3D10 の装置だけが立っている (guest/d3d10mt.golden)。
    ///
    /// # 契約
    /// - 後: 決めていなければ装置が D3D10 のものか @test(sake::guests d3d10mt::the_default_host_matches_windows)
    pub(crate) fn protected(&self) -> bool {
        self.protected.absent_with(Absent::Unset, || self.ten.is_some())
    }

    /// 守りの旗を決めて、前の旗を返す。
    ///
    /// # 契約
    /// - 後: 旗は `on` で、返すのは前の旗 @test(sake::guests d3d10mt::the_default_host_matches_windows)
    pub(crate) fn protect(&mut self, on: bool) -> bool {
        let before = self.protected();
        self.protected = Some(on);
        before
    }

    /// QueryInterface の形。
    ///
    /// # 契約
    /// - 後: D3D10 の装置は ten、SINGLETHREADED の旗が無ければ multithread @test(sake::guests d3d10make::the_default_host_matches_windows)
    pub(crate) const fn shape(&self) -> Shape {
        Shape::Device { ten: self.ten.is_some(), multithread: self.multithread() }
    }

    /// 直ちの文脈も含め、複数のスレッドの守りを持つか (SINGLETHREADED の旗が無い)。
    pub(crate) const fn multithread(&self) -> bool {
        self.flags & SINGLE_THREADED == 0
    }
}
