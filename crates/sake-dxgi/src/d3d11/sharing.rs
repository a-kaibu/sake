//! 共有の資源の面の表。

pub(crate) use sake_d3d11_core::object::parts::Opened;
use sake::win::ole32::com::Interface;
use sake_d3d11_core::resource::Shape as Dimensions;

use super::vtables;

/// 主な面の仮想関数の表。
///
/// # 契約
/// - 後: 次元の表 @test(sake::guests d3d11handle::the_default_host_matches_windows)
pub(crate) const fn opened_interface(opened: Opened) -> &'static Interface {
    match opened.dimensions {
        Dimensions::Buffer => &vtables::ID3D11BUFFER,
        Dimensions::Line => &vtables::ID3D11TEXTURE1D,
        Dimensions::Plane => &vtables::ID3D11TEXTURE2D1,
        Dimensions::Volume => &vtables::ID3D11TEXTURE3D1,
    }
}
