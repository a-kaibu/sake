//! 仮想関数の表: Direct3D 10 のデバイスと排他。
use sake_d3d11_core::object::sharing::OpenSharedResource;
use crate::dxgi::views::sharing;
use sake_d3d11_core::object::locking::{Enter, Leave};
use crate::dxgi::views::locking;
use sake_d3d11_core::object::creating::{CreateBuffer10, CreateTexture1D10, CreateTexture2D10, CreateTexture3D10};
use crate::dxgi::views::creating;
use sake_d3d11_core::object::binding::{ClearDepthStencilView, ClearRenderTargetView, CopyResource, CopySubresourceRegion, Draw, DrawIndexed, DrawIndexedInstanced, DrawInstanced, GenerateMips, ResolveSubresource, UpdateSubresource};
use sake_d3d11_core::object::binding::{GetPredication10, SetPredication};
use sake_d3d11_core::object::capabilities::{check_format_support10, check_multisample_quality_levels10};
use sake_d3d11_core::object::settings::{check_counter_info, get_creation_flags, get_exception_mode, get_feature_level, get_protected, get_text_filter_size10, set_exception_mode, set_protected, set_text_filter_size10, succeed_on_device};
use crate::dxgi::views::described;
use crate::dxgi::views::objects;
use sake_d3d11_core::object::unknown::{AddRef, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use sake_d3d11_core::object::binding::{ClearState, Flush, Geometry, GetBlendState10, GetConstantBuffers10, GetDepthStencilState10, GetIndexBuffer10, GetInputLayout10, GetRasterState10, GetRenderTargets10, GetSamplers10, GetShader10, GetShaderResources10, GetStreamTargets10, GetVertexBuffers10, Pixel, SetBlendState, SetConstantBuffers, SetDepthStencilState, SetIndexBuffer, SetInputLayout, SetRasterState, SetRenderTargets, SetSamplers, SetShader10, SetShaderResources, SetStreamTargets, SetVertexBuffers10, Vertex};
use crate::dxgi::views::binding;
use sake_d3d11_core::object::context::{ia_set_primitive_topology, ia_get_primitive_topology};
use sake_d3d11_core::object::viewports::{rs_set_viewports10, rs_get_viewports10, rs_set_scissor_rects, rs_get_scissor_rects};
use crate::dxgi::views::contexts;
use super::*;

/// ID3D10Device1。
pub static ID3D10DEVICE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Device1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Device1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Device1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetConstantBuffers", narrow step(binding) SetConstantBuffers<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetShaderResources", narrow step(binding) SetShaderResources<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetShader", narrow step(binding) SetShader10<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetSamplers", narrow step(binding) SetSamplers<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetShader", narrow step(binding) SetShader10<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawIndexed", narrow step(binding) DrawIndexed)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Draw", narrow step(binding) Draw)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetConstantBuffers", narrow step(binding) SetConstantBuffers<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetInputLayout", narrow step(binding) SetInputLayout)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetVertexBuffers", narrow step(binding) SetVertexBuffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetIndexBuffer", narrow step(binding) SetIndexBuffer)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawIndexedInstanced", narrow step(binding) DrawIndexedInstanced)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawInstanced", narrow step(binding) DrawInstanced)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetConstantBuffers", narrow step(binding) SetConstantBuffers<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetShader", narrow step(binding) SetShader10<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetPrimitiveTopology", narrow pure(contexts) ia_set_primitive_topology)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetShaderResources", narrow step(binding) SetShaderResources<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetSamplers", narrow step(binding) SetSamplers<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPredication", narrow step(binding) SetPredication)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetShaderResources", narrow step(binding) SetShaderResources<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetSamplers", narrow step(binding) SetSamplers<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetRenderTargets", narrow step(binding) SetRenderTargets)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetBlendState", narrow step(binding) SetBlendState)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetDepthStencilState", narrow step(binding) SetDepthStencilState)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SOSetTargets", narrow step(binding) SetStreamTargets)),
        Slot::Missing("ID3D10Device1::DrawAuto"),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetState", narrow step(binding) SetRasterState)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetViewports", narrow pure(contexts) rs_set_viewports10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetScissorRects", narrow pure(contexts) rs_set_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CopySubresourceRegion", narrow step(binding) CopySubresourceRegion)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CopyResource", narrow step(binding) CopyResource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::UpdateSubresource", narrow step(binding) UpdateSubresource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearRenderTargetView", narrow step(binding) ClearRenderTargetView)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearDepthStencilView", narrow step(binding) ClearDepthStencilView)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GenerateMips", narrow step(binding) GenerateMips)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ResolveSubresource", narrow step(binding) ResolveSubresource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetConstantBuffers", narrow step(binding) GetConstantBuffers10<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetShaderResources", narrow step(binding) GetShaderResources10<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetShader", narrow step(binding) GetShader10<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetSamplers", narrow step(binding) GetSamplers10<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetShader", narrow step(binding) GetShader10<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetConstantBuffers", narrow step(binding) GetConstantBuffers10<Pixel>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetInputLayout", narrow step(binding) GetInputLayout10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetVertexBuffers", narrow step(binding) GetVertexBuffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetIndexBuffer", narrow step(binding) GetIndexBuffer10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetConstantBuffers", narrow step(binding) GetConstantBuffers10<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetShader", narrow step(binding) GetShader10<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetPrimitiveTopology", narrow pure(contexts) ia_get_primitive_topology)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetShaderResources", narrow step(binding) GetShaderResources10<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetSamplers", narrow step(binding) GetSamplers10<Vertex>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetPredication", narrow step(binding) GetPredication10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetShaderResources", narrow step(binding) GetShaderResources10<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetSamplers", narrow step(binding) GetSamplers10<Geometry>)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetRenderTargets", narrow step(binding) GetRenderTargets10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetBlendState", narrow step(binding) GetBlendState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetDepthStencilState", narrow step(binding) GetDepthStencilState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SOGetTargets", narrow step(binding) GetStreamTargets10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetState", narrow step(binding) GetRasterState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetViewports", narrow pure(contexts) rs_get_viewports10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetScissorRects", narrow pure(contexts) rs_get_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetDeviceRemovedReason", narrow pure(described) succeed_on_device)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetExceptionMode", narrow pure(objects) set_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetExceptionMode", narrow pure(described) get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearState", narrow step(binding) ClearState)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Flush", narrow step(binding) Flush)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBuffer", narrow step(creating) CreateBuffer10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture1D", narrow step(creating) CreateTexture1D10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture2D", narrow step(creating) CreateTexture2D10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture3D", narrow step(creating) CreateTexture3D10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateShaderResourceView", narrow step(creating) CreateShaderResourceView10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateRenderTargetView", narrow step(creating) CreateRenderTargetView10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateDepthStencilView", narrow step(creating) CreateDepthStencilView10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateInputLayout", narrow step(creating) CreateInputLayout10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateVertexShader", narrow step(creating) CreateVertexShader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateGeometryShader", narrow step(creating) CreateGeometryShader10)),
        Slot::Missing("ID3D10Device1::CreateGeometryShaderWithStreamOutput"),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreatePixelShader", narrow step(creating) CreatePixelShader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBlendState", narrow step(creating) CreateBlendState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateDepthStencilState", narrow step(creating) CreateDepthStencilState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateRasterizerState", narrow step(creating) CreateRasterizerState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateSamplerState", narrow step(creating) CreateSamplerState10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateQuery", narrow step(creating) CreateQuery10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreatePredicate", narrow step(creating) CreatePredicate10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateCounter", narrow pure(described) create_counter10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckFormatSupport", narrow pure(described) check_format_support10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckMultisampleQualityLevels", narrow pure(described) check_multisample_quality_levels10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckCounterInfo", narrow pure(described) check_counter_info)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckCounter", narrow pure(described) check_counter)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetCreationFlags", narrow pure(described) get_creation_flags)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OpenSharedResource", narrow step(sharing) OpenSharedResource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetTextFilterSize", narrow pure(described) set_text_filter_size10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetTextFilterSize", narrow pure(described) get_text_filter_size10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateShaderResourceView1", narrow step(creating) CreateShaderResourceView101)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBlendState1", narrow step(creating) CreateBlendState101)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetFeatureLevel", narrow pure(described) get_feature_level)),
    ],
};

/// ID3D10Multithread。
pub static ID3D10MULTITHREAD: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Multithread",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Multithread::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Enter", narrow step(locking) Enter)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Leave", narrow step(locking) Leave)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::SetMultithreadProtected", narrow pure(objects) set_protected)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::GetMultithreadProtected", narrow pure(objects) get_protected)),
    ],
};
