//! 仮想関数の表の並びが、SDK の宣言を写したゲストのヘッダの順と同じこと。

use sake::win::ole32::com::Interface;

#[test]
fn com_vtables() {
    let tables = [
        &crate::d3d8::vtables::IDIRECT3D8,
        &crate::d3d8::vtables::IDIRECT3DDEVICE8,
        &crate::d3d8::vtables::IDIRECT3DSWAPCHAIN8,
        &crate::d3d8::vtables::IDIRECT3DTEXTURE8,
        &crate::d3d8::vtables::IDIRECT3DVOLUMETEXTURE8,
        &crate::d3d8::vtables::IDIRECT3DCUBETEXTURE8,
        &crate::d3d8::vtables::IDIRECT3DVERTEXBUFFER8,
        &crate::d3d8::vtables::IDIRECT3DINDEXBUFFER8,
        &crate::d3d8::vtables::IDIRECT3DSURFACE8,
        &crate::d3d8::vtables::IDIRECT3DVOLUME8,
        &crate::d3d9::vtables::IDIRECT3D9,
        &crate::d3d9::vtables::IDIRECT3DDEVICE9,
        &crate::d3d9::vtables::IDIRECT3DTEXTURE9,
        &crate::d3d9::vtables::IDIRECT3DCUBETEXTURE9,
        &crate::d3d9::vtables::IDIRECT3DVOLUMETEXTURE9,
        &crate::d3d9::vtables::IDIRECT3DVOLUME9,
        &crate::d3d9::vtables::IDIRECT3DSURFACE9,
        &crate::d3d9::vtables::IDIRECT3DVERTEXBUFFER9,
        &crate::d3d9::vtables::IDIRECT3DINDEXBUFFER9,
        &crate::d3d9::vtables::IDIRECT3DVERTEXDECLARATION9,
        &crate::d3d9::vtables::IDIRECT3DPIXELSHADER9,
        &crate::d3d9::vtables::IDIRECT3DVERTEXSHADER9,
        &crate::d3d9::vtables::IDIRECT3DSTATEBLOCK9,
        &crate::d3d9::vtables::IDIRECT3DSWAPCHAIN9,
        &crate::d3d9::vtables::IDIRECT3DQUERY9,
        &crate::d3d9::vtables::IDIRECT3DSHADERVALIDATOR9,
    ]
    .map(Interface::methods);
    for header in [include_str!("../../../guest/d3d8.h"), include_str!("../../../guest/d3d9.h")] {
        sake_testkit::vtable::same_order(header, &tables);
    }
}
