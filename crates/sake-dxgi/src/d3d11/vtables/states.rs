//! 仮想関数の表: 状態・問い合わせ・入力の並び・シェーダ。
use sake_d3d11_core::object::unknown::{AddRef, GetDevice, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use super::*;

/// ID3D11BlendState1。
pub static ID3D11BLENDSTATE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11BlendState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11BlendState1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc", narrow pure(described) blend_desc)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc1", narrow pure(described) blend_desc1)),
    ],
};

/// ID3D11RasterizerState2。
pub static ID3D11RASTERIZERSTATE2: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11RasterizerState2",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc", narrow pure(described) raster_desc)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc1", narrow pure(described) raster_desc1)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState2::GetDesc2", narrow pure(described) raster_desc2)),
    ],
};

/// ID3D11DepthStencilState。
pub static ID3D11DEPTHSTENCILSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDesc", narrow pure(described) depth_desc)),
    ],
};

/// ID3D11SamplerState。
pub static ID3D11SAMPLERSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11SamplerState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDesc", narrow pure(described) sampler_desc)),
    ],
};

/// ID3D11Query。
pub static ID3D11QUERY: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Query::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Query::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDataSize", narrow pure(described) get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDesc", narrow pure(described) query_desc)),
    ],
};

/// ID3D11Query1。
pub static ID3D11QUERY1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Query1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Query1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Query1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Query1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Query1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDataSize", narrow pure(described) get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDesc", narrow pure(described) query_desc)),
        Slot::Api(api!(D3d11, "ID3D11Query1::GetDesc1", narrow pure(described) query_desc1)),
    ],
};

/// ID3D11InputLayout。
pub static ID3D11INPUTLAYOUT: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11InputLayout::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D11VertexShader。
pub static ID3D11VERTEXSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11VertexShader::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D11PixelShader。
pub static ID3D11PIXELSHADER: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11PixelShader::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};
