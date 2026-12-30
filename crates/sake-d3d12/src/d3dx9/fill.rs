//! D3DXFillTexture の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake_d3dx9_core::calls::FillTexture;

use super::shader::memory;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [api!(D3dx9, "D3DXFillTexture", narrow step(memory) FillTexture)];
