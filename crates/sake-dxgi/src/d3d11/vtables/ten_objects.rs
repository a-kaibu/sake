//! 仮想関数の表: Direct3D 10 の資源・見え方・状態・シェーダ。
use super::*;

/// ID3D10Buffer。
pub static ID3D10BUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Buffer::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Map", map_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Unmap", unmap_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture1D。
pub static ID3D10TEXTURE1D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture1D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture1D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Map", map_line10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture2D。
pub static ID3D10TEXTURE2D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture2D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture2D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Map", map_plane10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10Texture3D。
pub static ID3D10TEXTURE3D: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Texture3D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Texture3D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetType", narrow pure(described) resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetEvictionPriority", narrow pure(described) get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Map", map_volume10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetDesc", narrow pure(described) resource_desc10)),
    ],
};

/// ID3D10ShaderResourceView1。
pub static ID3D10SHADERRESOURCEVIEW1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10ShaderResourceView1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::SetPrivateDataInterface", set_private_data_interface)),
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
        Slot::Api(api!(D3d11, "ID3D10BlendState1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc", narrow pure(described) blend_desc10)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc1", narrow pure(described) blend_desc101)),
    ],
};

/// ID3D10DepthStencilState。
pub static ID3D10DEPTHSTENCILSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetDesc", narrow pure(described) depth_desc)),
    ],
};

/// ID3D10RasterizerState。
pub static ID3D10RASTERIZERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10RasterizerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetDesc", narrow pure(described) raster_desc)),
    ],
};

/// ID3D10SamplerState。
pub static ID3D10SAMPLERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10SamplerState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetDesc", narrow pure(described) sampler_desc)),
    ],
};

/// ID3D10VertexShader。
pub static ID3D10VERTEXSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10VertexShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10VertexShader::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D10GeometryShader。
pub static ID3D10GEOMETRYSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10GeometryShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10GeometryShader::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D10PixelShader。
pub static ID3D10PIXELSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10PixelShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10PixelShader::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D10InputLayout。
pub static ID3D10INPUTLAYOUT: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10InputLayout::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10InputLayout::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D10Query。
pub static ID3D10QUERY: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Query::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Query::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Query::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Query::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Query::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Query::Begin", begin10)),
        Slot::Api(api!(D3d11, "ID3D10Query::End", end10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetData", get_data10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDataSize", narrow pure(described) get_data_size10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDesc", narrow pure(described) query_desc)),
    ],
};

/// ID3D10RenderTargetView。
pub static ID3D10RENDERTARGETVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10RenderTargetView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetResource", narrow step(creating) GetResource10)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetDesc", narrow pure(described) view_desc10)),
    ],
};

/// ID3D10DepthStencilView。
pub static ID3D10DEPTHSTENCILVIEW: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10DepthStencilView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetDevice", get_device10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetResource", narrow step(creating) GetResource10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetDesc", narrow pure(described) view_desc10)),
    ],
};
