//! dxgi.dll の関数 (CreateDXGIFactory・CreateDXGIFactory1)。処理は [`sake_d3d11_core::object::factory`] にある。

use sake::win::api::{Api, api};
use sake_d3d11_core::object::factory::{CreateDxgiFactory, CreateDxgiFactory1};

use super::views::described;

/// 実装している dxgi の関数。
pub static APIS: [Api; 2] = [
    api!(Dxgi, "CreateDXGIFactory", narrow step(described) CreateDxgiFactory),
    api!(Dxgi, "CreateDXGIFactory1", narrow step(described) CreateDxgiFactory1),
];
