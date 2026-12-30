//! 物の種類の COM のインターフェイス。

use sake::win::ole32::com::Interface;
use sake_d3d9_core::d3d9::object::ComKind;

use super::super::vtables;

/// 種類 `kind` の関数の表。作る所は表を選ばない。
///
/// # 契約
/// - 後: インターフェイスの表 @test(sake::guests d3d9init::the_default_host_matches_windows)
pub(in crate::d3d9) const fn interface(kind: ComKind) -> &'static Interface {
    match kind {
        ComKind::Factory => &vtables::IDIRECT3D9,
        ComKind::Device => &vtables::IDIRECT3DDEVICE9,
        ComKind::Surface => &vtables::IDIRECT3DSURFACE9,
        ComKind::Texture => &vtables::IDIRECT3DTEXTURE9,
        ComKind::CubeTexture => &vtables::IDIRECT3DCUBETEXTURE9,
        ComKind::VertexBuffer => &vtables::IDIRECT3DVERTEXBUFFER9,
        ComKind::IndexBuffer => &vtables::IDIRECT3DINDEXBUFFER9,
        ComKind::Declaration => &vtables::IDIRECT3DVERTEXDECLARATION9,
        ComKind::VertexShader => &vtables::IDIRECT3DVERTEXSHADER9,
        ComKind::PixelShader => &vtables::IDIRECT3DPIXELSHADER9,
        ComKind::Validator => &vtables::IDIRECT3DSHADERVALIDATOR9,
        ComKind::StateBlock => &vtables::IDIRECT3DSTATEBLOCK9,
        ComKind::SwapChain => &vtables::IDIRECT3DSWAPCHAIN9,
        ComKind::Query => &vtables::IDIRECT3DQUERY9,
        ComKind::VolumeTexture => &vtables::IDIRECT3DVOLUMETEXTURE9,
        ComKind::Volume => &vtables::IDIRECT3DVOLUME9,
    }
}
