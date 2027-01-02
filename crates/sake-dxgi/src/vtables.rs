//! 仮想関数の表の並びが、SDK の宣言を写したゲストのヘッダの順と同じこと。

use sake::win::ole32::com::Interface;

#[test]
fn com_vtables() {
    let tables = [
        &crate::dxgi::vtables::IDXGIFACTORY6,
        &crate::dxgi::vtables::IDXGIADAPTER4,
        &crate::dxgi::vtables::IDXGIOUTPUT,
        &crate::dxgi::vtables::IDXGISWAPCHAIN3,
        &crate::dxgi::vtables::IDXGIDEVICE3,
        &crate::dxgi::vtables::IDXGIRESOURCE1,
        &crate::dxgi::vtables::IDXGISURFACE2,
        &crate::d3d11::vtables::ID3D11DEVICECONTEXT2,
        &crate::d3d11::vtables::IUNKNOWN,
        &crate::d3d11::vtables::ID3D11DEVICE3,
        &crate::d3d11::vtables::ID3D11BUFFER,
        &crate::d3d11::vtables::ID3D11TEXTURE1D,
        &crate::d3d11::vtables::ID3D11TEXTURE2D,
        &crate::d3d11::vtables::ID3D11TEXTURE3D,
        &crate::d3d11::vtables::ID3D11SHADERRESOURCEVIEW,
        &crate::d3d11::vtables::ID3D11RENDERTARGETVIEW,
        &crate::d3d11::vtables::ID3D11DEPTHSTENCILVIEW,
        &crate::d3d11::vtables::ID3D11UNORDEREDACCESSVIEW,
        &crate::d3d11::vtables::ID3D11BLENDSTATE1,
        &crate::d3d11::vtables::ID3D11RASTERIZERSTATE2,
        &crate::d3d11::vtables::ID3D11DEPTHSTENCILSTATE,
        &crate::d3d11::vtables::ID3D11SAMPLERSTATE,
        &crate::d3d11::vtables::ID3D11QUERY,
        &crate::d3d11::vtables::ID3D11QUERY1,
        &crate::d3d11::vtables::ID3D11INPUTLAYOUT,
        &crate::d3d11::vtables::ID3D11CLASSLINKAGE,
        &crate::d3d11::vtables::ID3DDEVICECONTEXTSTATE,
        &crate::d3d11::vtables::ID3D11CLASSINSTANCE,
        &crate::d3d11::vtables::ID3D11VERTEXSHADER,
        &crate::d3d11::vtables::ID3D11PIXELSHADER,
        &crate::d3d11::vtables::ID3DUSERDEFINEDANNOTATION,
        &crate::d3d11::vtables::ID3D10BUFFER,
        &crate::d2d1::vtables::ID2D1FACTORY2,
        &crate::d2d1::vtables::ID2D1MULTITHREAD,
        &crate::d2d1::vtables::ID2D1RECTANGLEGEOMETRY,
        &crate::d2d1::vtables::ID2D1ROUNDEDRECTANGLEGEOMETRY,
        &crate::d2d1::vtables::ID2D1ELLIPSEGEOMETRY,
        &crate::d2d1::vtables::ID2D1GEOMETRYGROUP,
        &crate::d2d1::vtables::ID2D1TRANSFORMEDGEOMETRY,
        &crate::d2d1::vtables::ID2D1PATHGEOMETRY1,
        &crate::d2d1::vtables::ID2D1GEOMETRYSINK,
        &crate::d2d1::vtables::ID2D1STROKESTYLE1,
        &crate::d2d1::vtables::ID2D1DRAWINGSTATEBLOCK1,
        &crate::d2d1::vtables::ID2D1HWNDRENDERTARGET,
        &crate::d2d1::vtables::ID2D1BITMAPRENDERTARGET,
        &crate::d2d1::vtables::ID2D1BITMAP,
        &crate::d2d1::vtables::ID2D1SOLIDCOLORBRUSH,
        &crate::d2d1::vtables::ID2D1LINEARGRADIENTBRUSH,
        &crate::d2d1::vtables::ID2D1RADIALGRADIENTBRUSH,
        &crate::d2d1::vtables::ID2D1BITMAPBRUSH,
        &crate::d2d1::vtables::ID2D1GRADIENTSTOPCOLLECTION,
        &crate::d2d1::vtables::ID2D1DEVICECONTEXT,
        &crate::d2d1::vtables::ID2D1GDIINTEROPRENDERTARGET,
        &crate::d2d1::vtables::ID2D1DEVICE,
        &crate::d2d1::vtables::IDWRITETEXTRENDERER,
        &crate::d2d1::vtables::ID2D1LAYER,
        &crate::d2d1::vtables::ID2D1COMMANDLIST,
        &crate::d2d1::vtables::ID2D1EFFECT,
        &crate::d2d1::vtables::ID2D1IMAGE,
    ]
    .map(Interface::methods);
    // 版 2 の表は版 1 の表の後ろに足したものなので、ヘッダの版 1 の並びも版 2 の表と比べる。
    let (_, newest) = crate::d3d11::vtables::ID3D11RASTERIZERSTATE2.methods();
    let (_, factory) = crate::dxgi::vtables::IDXGIFACTORY6.methods();
    let (_, adapter) = crate::dxgi::vtables::IDXGIADAPTER4.methods();
    let older = [("ID3D11RasterizerState1", newest), ("IDXGIFactory2", factory), ("IDXGIAdapter2", adapter)];
    let tables: Vec<_> = tables.into_iter().chain(older).collect();
    for header in [include_str!("../../../guest/dxgi.h"), include_str!("../../../guest/d3d11.h"), include_str!("../../../guest/d2d.h")] {
        sake_testkit::vtable::same_order(header, &tables);
    }
}
