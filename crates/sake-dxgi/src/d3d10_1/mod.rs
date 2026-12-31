//! Direct3D 10.1: d3d10_1.dll の `D3D10CreateDevice1`。装置は Direct3D 11 の装置の別の面 ([`crate::d3d11`])。

use sake::win::api::api;
use sake_d3d11_core::object::opening::{CreateDeviceTenOne, CreateDeviceAndSwapChainTenOne};
use crate::dxgi::views::watching;

sake::win::leaf::leaf!(D3d101);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// 実装している d3d10_1 の関数。
static APIS: [sake::win::api::Api; 2] = [api!(D3d101, "D3D10CreateDevice1", narrow step(watching) CreateDeviceTenOne), api!(D3d101, "D3D10CreateDeviceAndSwapChain1", narrow step(watching) CreateDeviceAndSwapChainTenOne)];
