//! 旗の合うバッファの引き当て。

use sake_d3d11_core::resource::Shape;
use sake_d3d11_core::lives::Id;
use sake::end::End;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::Dxgi;

/// ポインタ `this` の、旗 `bind` を持つバッファ (NULL は空)。
pub(super) fn buffer(dxgi: &Dxgi, api: &'static str, this: u32, bind: u32) -> Result<Option<Id>, End> {
    if this == 0 {
        return Ok(None);
    }
    let (id, resource) = dxgi.resource(api, this)?;
    if resource.shape != Shape::Buffer {
        return Err(unsupported(api, D3d11Case::NotResource));
    }
    if resource.bind & bind == 0 { Err(unsupported(api, D3d11Case::BufferBind)) } else { Ok(Some(id)) }
}
