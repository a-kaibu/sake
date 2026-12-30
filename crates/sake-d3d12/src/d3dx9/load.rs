//! 面への読み込みの関数の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake_d3dx9_core::calls::*;

use super::math::api::math;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 7] = [
    api!(D3dx9, "D3DXLoadSurfaceFromFileA", narrow step(math) LoadFromFile<Ansi>),
    api!(D3dx9, "D3DXLoadSurfaceFromFileInMemory", narrow step(math) LoadFromFileInMemory),
    api!(D3dx9, "D3DXLoadSurfaceFromFileW", narrow step(math) LoadFromFile<Wide>),
    api!(D3dx9, "D3DXLoadSurfaceFromMemory", narrow step(math) LoadFromMemory),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceA", narrow step(math) LoadFromResource<Ansi>),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceW", narrow step(math) LoadFromResource<Wide>),
    api!(D3dx9, "D3DXLoadSurfaceFromSurface", narrow step(math) LoadFromSurface),
];
