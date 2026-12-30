//! 仮想関数の表: バッファとテクスチャ。
use sake_d3d11_core::object::unknown::{AddRef, GetDevice, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use super::*;

/// ID3D11Buffer。
pub static ID3D11BUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Buffer::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDesc", narrow pure(described) resource_desc)),
    ],
};

/// ID3D11Texture1D。
pub static ID3D11TEXTURE1D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Texture1D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture1D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDesc", narrow pure(described) resource_desc)),
    ],
};

/// ID3D11Texture2D。
pub static ID3D11TEXTURE2D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Texture2D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture2D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDesc", narrow pure(described) resource_desc)),
    ],
};

/// ID3D11Texture2D1。
pub static ID3D11TEXTURE2D1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Texture2D1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDesc", narrow pure(described) resource_desc)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDesc1", narrow pure(described) resource_desc1)),
    ],
};

/// ID3D11Texture3D。
pub static ID3D11TEXTURE3D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Texture3D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture3D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDesc", narrow pure(described) resource_desc)),
    ],
};

/// ID3D11Texture3D1。
pub static ID3D11TEXTURE3D1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Texture3D1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc", narrow pure(described) resource_desc)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc1", narrow pure(described) resource_desc1)),
    ],
};
