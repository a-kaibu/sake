//! 画像ファイルにして返す関数の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake_d3dx9_core::calls::{SaveSurface, SaveTexture};

use super::math::api::math;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 2] = [
    api!(D3dx9, "D3DXSaveSurfaceToFileInMemory", narrow step(math) SaveSurface),
    api!(D3dx9, "D3DXSaveTextureToFileInMemory", narrow step(math) SaveTexture),
];
