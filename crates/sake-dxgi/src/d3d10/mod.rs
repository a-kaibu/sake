//! Direct3D 10: d3d10.dll の `D3D10CreateDevice`。装置は Direct3D 11 の装置の別の面 ([`crate::d3d11`])。

use sake::win::api::api;
use sake_d3d11_core::object::opening::{CreateDeviceTen, CreateDeviceAndSwapChainTen};
use crate::dxgi::views::watching;

sake::win::leaf::leaf!(D3d10);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// 実装している d3d10 の関数。
static APIS: [sake::win::api::Api; 2] = [api!(D3d10, "D3D10CreateDevice", narrow step(watching) CreateDeviceTen), api!(D3d10, "D3D10CreateDeviceAndSwapChain", narrow step(watching) CreateDeviceAndSwapChainTen)];
