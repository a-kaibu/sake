//! D3DXGetImageInfoFrom… の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake_d3dx9_core::calls::*;

use super::shader::memory;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 5] = [
    api!(D3dx9, "D3DXGetImageInfoFromFileA", narrow step(memory) FileInfo<Ansi>),
    api!(D3dx9, "D3DXGetImageInfoFromFileInMemory", narrow pure(memory) image_info_in_memory),
    api!(D3dx9, "D3DXGetImageInfoFromFileW", narrow step(memory) FileInfo<Wide>),
    api!(D3dx9, "D3DXGetImageInfoFromResourceA", narrow step(memory) ResourceInfo<Ansi>),
    api!(D3dx9, "D3DXGetImageInfoFromResourceW", narrow step(memory) ResourceInfo<Wide>),
];
