//! 仮想関数の表: Direct3D 10 の資源・見え方・状態・シェーダ。
use sake_d3d11_core::object::binding::{MapBuffer10, MapLine10, MapPlane10, MapVolume10, UnmapBuffer10, UnmapTexture10};
use sake_d3d11_core::object::binding::{Begin10, End10};
use sake_d3d11_core::object::polling::{get_data10};
use crate::dxgi::views::binding;
use crate::dxgi::views::polling;
use sake_d3d11_core::object::unknown::{AddRef, GetDevice10, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use super::*;

/// ID3D10Buffer。
pub static ID3D10BUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Buffer::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Map", narrow step(binding) MapBuffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Unmap", narrow step(binding) UnmapBuffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture1D。
pub static ID3D10TEXTURE1D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture1D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture1D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Map", narrow step(binding) MapLine10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Unmap", narrow step(binding) UnmapTexture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture2D。
pub static ID3D10TEXTURE2D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture2D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture2D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Map", narrow step(binding) MapPlane10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Unmap", narrow step(binding) UnmapTexture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture3D。
pub static ID3D10TEXTURE3D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture3D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture3D::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Map", narrow step(binding) MapVolume10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Unmap", narrow step(binding) UnmapTexture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10ShaderResourceView1。
pub static ID3D10SHADERRESOURCEVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10ShaderResourceView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetResource", narrow step(creating) GetResource10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDesc", narrow pure(described) view_desc10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDesc1", narrow pure(described) view_desc10)),
    ],
};

/// ID3D10BlendState1。
pub static ID3D10BLENDSTATE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10BlendState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10BlendState1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc", narrow pure(described) blend_desc10)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc1", narrow pure(described) blend_desc101)),
    ],
};

/// ID3D10DepthStencilState。
pub static ID3D10DEPTHSTENCILSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetDesc", narrow pure(described) depth_desc)),
    ],
};

/// ID3D10RasterizerState。
pub static ID3D10RASTERIZERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10RasterizerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetDesc", narrow pure(described) raster_desc)),
    ],
};

/// ID3D10SamplerState。
pub static ID3D10SAMPLERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10SamplerState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetDesc", narrow pure(described) sampler_desc)),
    ],
};

/// ID3D10VertexShader。
pub static ID3D10VERTEXSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10VertexShader::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D10GeometryShader。
pub static ID3D10GEOMETRYSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10GeometryShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D10PixelShader。
pub static ID3D10PIXELSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10PixelShader::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D10InputLayout。
pub static ID3D10INPUTLAYOUT: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10InputLayout::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D10Query。
pub static ID3D10QUERY: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Query::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Query::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Query::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Query::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Query::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Query::Begin", narrow step(binding) Begin10)),
        Slot::Api(api!(D3d11, "ID3D10Query::End", narrow step(binding) End10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetData", narrow pure(polling) get_data10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDataSize", narrow pure(described) get_data_size10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDesc", narrow pure(described) query_desc)),
    ],
};

/// ID3D10RenderTargetView。
pub static ID3D10RENDERTARGETVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10RenderTargetView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetResource", narrow step(creating) GetResource10)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetDesc", narrow pure(described) view_desc10)),
    ],
};

/// ID3D10DepthStencilView。
pub static ID3D10DEPTHSTENCILVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10DepthStencilView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetDevice", narrow step(unknown) GetDevice10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetResource", narrow step(creating) GetResource10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetDesc", narrow pure(described) view_desc10)),
    ],
};
