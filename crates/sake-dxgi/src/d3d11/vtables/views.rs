//! 仮想関数の表: 見え方。
use sake_d3d11_core::object::unknown::{AddRef, GetDevice, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use super::*;

/// ID3D11ShaderResourceView。
pub static ID3D11SHADERRESOURCEVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11ShaderResourceView1。
pub static ID3D11SHADERRESOURCEVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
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
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11RenderTargetView1。
pub static ID3D11RENDERTARGETVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RenderTargetView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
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
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11UnorderedAccessView。
pub static ID3D11UNORDEREDACCESSVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDesc", narrow pure(described) view_desc)),
    ],
};

/// ID3D11UnorderedAccessView1。
pub static ID3D11UNORDEREDACCESSVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetResource", narrow step(creating) GetResource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc", narrow pure(described) view_desc)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc1", narrow pure(described) view_desc1)),
    ],
};
