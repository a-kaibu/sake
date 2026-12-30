//! 装置: D3D11CreateDevice と、装置そのものを尋ねる ID3D11Device の方法。

pub(crate) use sake_d3d11_core::object::device::{Device, LATENCY};
use sake_d3d11_core::address::Table;
use sake_d3d11_core::gate::Gate;
use sake_num::{Absent, OrAbsent as _};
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
use sake_d3d11_core::faces::Face;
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
