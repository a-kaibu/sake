//! d3d11.dll の装置を作る関数。処理は [`sake_d3d11_core::object::opening`] にある。

use sake::win::api::{Api, api};
use sake_d3d11_core::object::opening::{CreateDevice, CreateDeviceAndSwapChain};

use crate::dxgi::views::watching;

/// 実装している d3d11 の関数。
pub static APIS: [Api; 2] = [
    api!(D3d11, "D3D11CreateDevice", narrow step(watching) CreateDevice),
    api!(D3d11, "D3D11CreateDeviceAndSwapChain", narrow step(watching) CreateDeviceAndSwapChain),
];
