//! テクスチャを作る関数の表。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake_d3dx9_core::calls::*;

use super::math::api::math;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 36] = [
    api!(D3dx9, "D3DXCheckCubeTextureRequirements", narrow step(math) CheckCubeTextureRequirements),
    api!(D3dx9, "D3DXCheckTextureRequirements", narrow step(math) CheckTextureRequirements),
    api!(D3dx9, "D3DXCheckVolumeTextureRequirements", narrow step(math) CheckVolumeTextureRequirements),
    api!(D3dx9, "D3DXCreateCubeTexture", narrow step(math) CreateCubeTexture),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileA", narrow step(math) CubeTextureFromFile<Ansi>),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExA", narrow step(math) CubeTextureFromFileEx<Ansi>),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExW", narrow step(math) CubeTextureFromFileEx<Wide>),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemory", narrow step(math) CubeTextureFromFileInMemory),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemoryEx", narrow step(math) CubeTextureFromFileInMemoryEx),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileW", narrow step(math) CubeTextureFromFile<Wide>),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceA", narrow step(math) CubeTextureFromResource<Ansi>),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExA", narrow step(math) CubeTextureFromResourceEx<Ansi>),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExW", narrow step(math) CubeTextureFromResourceEx<Wide>),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceW", narrow step(math) CubeTextureFromResource<Wide>),
    api!(D3dx9, "D3DXCreateTexture", narrow step(math) CreateTexture),
    api!(D3dx9, "D3DXCreateTextureFromFileA", narrow step(math) TextureFromFile<Ansi>),
    api!(D3dx9, "D3DXCreateTextureFromFileExA", narrow step(math) TextureFromFileEx<Ansi>),
    api!(D3dx9, "D3DXCreateTextureFromFileExW", narrow step(math) TextureFromFileEx<Wide>),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemory", narrow step(math) TextureFromFileInMemory),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemoryEx", narrow step(math) TextureFromFileInMemoryEx),
    api!(D3dx9, "D3DXCreateTextureFromFileW", narrow step(math) TextureFromFile<Wide>),
    api!(D3dx9, "D3DXCreateTextureFromResourceA", narrow step(math) TextureFromResource<Ansi>),
    api!(D3dx9, "D3DXCreateTextureFromResourceExA", narrow step(math) TextureFromResourceEx<Ansi>),
    api!(D3dx9, "D3DXCreateTextureFromResourceExW", narrow step(math) TextureFromResourceEx<Wide>),
    api!(D3dx9, "D3DXCreateTextureFromResourceW", narrow step(math) TextureFromResource<Wide>),
    api!(D3dx9, "D3DXCreateVolumeTexture", narrow step(math) CreateVolumeTexture),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileA", narrow step(math) VolumeTextureFromFile<Ansi>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExA", narrow step(math) VolumeTextureFromFileEx<Ansi>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExW", narrow step(math) VolumeTextureFromFileEx<Wide>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemory", narrow step(math) VolumeTextureFromFileInMemory),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemoryEx", narrow step(math) VolumeTextureFromFileInMemoryEx),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileW", narrow step(math) VolumeTextureFromFile<Wide>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceA", narrow step(math) VolumeTextureFromResource<Ansi>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExA", narrow step(math) VolumeTextureFromResourceEx<Ansi>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExW", narrow step(math) VolumeTextureFromResourceEx<Wide>),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceW", narrow step(math) VolumeTextureFromResource<Wide>),
];
