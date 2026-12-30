//! 仮想関数の表: バッファとテクスチャ。
use super::*;

/// ID3D11Buffer。
pub static ID3D11BUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Buffer::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture1D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture2D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture3D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc", narrow pure(described) resource_desc)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc1", narrow pure(described) resource_desc1)),
    ],
};
