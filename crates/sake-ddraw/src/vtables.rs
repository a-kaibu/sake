//! 仮想関数の表の並びが、SDK の宣言を写したゲストのヘッダの順と同じこと。

use sake::win::ole32::com::Interface;

#[test]
fn com_vtables() {
    let tables = [
        &crate::ddraw::vtables::IDIRECTDRAW7,
        &crate::ddraw::vtables::IDIRECT3D7,
        &crate::ddraw::vtables::IDIRECT3DDEVICE7,
        &crate::ddraw::vtables::IDIRECT3DVERTEXBUFFER7,
        &crate::ddraw::vtables::IDIRECT3DVERTEXBUFFER,
        &crate::ddraw::vtables::IDIRECTDRAW,
        &crate::ddraw::vtables::IDIRECTDRAW4,
        &crate::ddraw::vtables::IDIRECTDRAW2,
        &crate::ddraw::vtables::IDIRECTDRAWSURFACE1,
        &crate::ddraw::vtables::IDIRECTDRAWSURFACE2,
        &crate::ddraw::vtables::IDIRECTDRAWSURFACE3,
        &crate::ddraw::vtables::IDIRECTDRAWSURFACE4,
        &crate::ddraw::vtables::IDIRECTDRAWSURFACE7,
        &crate::ddraw::vtables::IDIRECTDRAWPALETTE,
        &crate::ddraw::vtables::IDIRECTDRAWCLIPPER,
        &crate::ddraw::vtables::IDIRECT3D,
        &crate::ddraw::vtables::IDIRECT3D2,
        &crate::ddraw::vtables::IDIRECT3D3,
        &crate::ddraw::vtables::IDIRECT3DTEXTURE,
        &crate::ddraw::vtables::IDIRECT3DTEXTURE2,
        &crate::ddraw::vtables::IDIRECTDRAWGAMMACONTROL,
    ]
    .map(Interface::methods);
    sake_testkit::vtable::same_order(include_str!("../../../guest/ddraw.h"), &tables);
}
