//! 仮想関数の表: 見え方。
use super::*;

/// ID3D11ShaderResourceView。
pub static ID3D11SHADERRESOURCEVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11ShaderResourceView1。
pub static ID3D11SHADERRESOURCEVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDesc", narrow pure(described) view_desc)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDesc1", narrow pure(described) view_desc1)),
    ],
};

/// ID3D11RenderTargetView。
pub static ID3D11RENDERTARGETVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RenderTargetView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11RenderTargetView1。
pub static ID3D11RENDERTARGETVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RenderTargetView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDesc", narrow pure(described) view_desc)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDesc1", narrow pure(described) view_desc1)),
    ],
};

/// ID3D11DepthStencilView。
pub static ID3D11DEPTHSTENCILVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11UnorderedAccessView。
pub static ID3D11UNORDEREDACCESSVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11UnorderedAccessView1。
pub static ID3D11UNORDEREDACCESSVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc", narrow pure(described) view_desc)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc1", narrow pure(described) view_desc1)),
    ],
};
