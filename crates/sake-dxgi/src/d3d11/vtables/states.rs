//! 仮想関数の表: 状態・問い合わせ・入力の並び・シェーダ。
use super::*;

/// ID3D11BlendState1。
pub static ID3D11BLENDSTATE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11BlendState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11BlendState1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc", blend_desc)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc1", blend_desc1)),
    ],
};

/// ID3D11RasterizerState1。版 2 の面ができる前の保存が指す表。
pub static ID3D11RASTERIZERSTATE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RasterizerState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc", raster_desc)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc1", raster_desc1)),
    ],
};

/// ID3D11RasterizerState2。
pub static ID3D11RASTERIZERSTATE2: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RasterizerState2",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc", raster_desc)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc1", raster_desc1)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc2", raster_desc2)),
    ],
};

/// ID3D11DepthStencilState。
pub static ID3D11DEPTHSTENCILSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDesc", depth_desc)),
    ],
};

/// ID3D11SamplerState。
pub static ID3D11SAMPLERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11SamplerState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDesc", sampler_desc)),
    ],
};

/// ID3D11Query。
pub static ID3D11QUERY: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Query::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDataSize", get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDesc", query_desc)),
    ],
};

/// ID3D11Query1。
pub static ID3D11QUERY1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Query1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Query1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDataSize", get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDesc", query_desc)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDesc1", query_desc1)),
    ],
};

/// ID3D11InputLayout。
pub static ID3D11INPUTLAYOUT: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11InputLayout::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D11VertexShader。
pub static ID3D11VERTEXSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11VertexShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D11PixelShader。
pub static ID3D11PIXELSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11PixelShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateDataInterface", set_private_data_interface)),
    ],
};
