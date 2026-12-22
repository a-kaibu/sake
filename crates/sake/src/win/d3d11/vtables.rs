//! Direct3D 11 のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の d3d11.h から d3d11_3.h までの宣言の順で、guest/d3d11.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::bind::{clear_state, ds_get_shader_resources, ds_set_shader_resources, flush, gs_get_shader_resources, gs_set_shader_resources, hs_get_shader_resources, hs_set_shader_resources, om_get_render_targets, om_set_render_targets, ps_get_shader_resources, ps_set_shader_resources, vs_get_shader_resources, vs_set_shader_resources};
use super::clear::{clear_depth_stencil_view, clear_render_target_view};
use super::context::{get_context_flags, get_device, get_type};
use super::copy::{copy_resource, copy_subresource_region, update_subresource};
use super::create::{create_buffer, create_texture2d, create_texture3d};
use super::device::{get_creation_flags, get_device_removed_reason, get_exception_mode, get_feature_level, get_immediate_context};
use super::features::check_feature_support;
use super::formats::{check_format_support, check_multisample_quality_levels};
use super::map::{map, unmap};
use super::query::{begin, create_query, end, get_data, get_data_size, query_desc};
use super::raster::{om_get_blend_state, om_get_depth_stencil_state, om_set_blend_state, om_set_depth_stencil_state, rs_get_scissor_rects, rs_get_viewports, rs_set_scissor_rects, rs_set_viewports};
use super::resource::{get_eviction_priority, resource_desc, resource_type};
use super::shader::{create_compute_shader, create_domain_shader, create_geometry_shader, create_hull_shader, create_input_layout, create_pixel_shader, create_vertex_shader, ds_set_shader, gs_set_shader, hs_set_shader, ia_get_input_layout, ia_set_input_layout, ps_get_shader, ps_set_shader, vs_get_shader, vs_set_shader};
use super::states::{blend_desc, blend_desc1, create_blend_state, create_blend_state1, create_depth_stencil_state, create_rasterizer_state, create_rasterizer_state1, create_sampler_state, depth_desc, raster_desc, raster_desc1, sampler_desc};
use super::view::{create_depth_stencil_view, create_render_target_view, create_shader_resource_view, create_unordered_access_view, get_resource, view_desc};
use crate::win::dxgi::object::{add_ref, drop_reference, query_interface};
use crate::win::dxgi::private::{get_private_data, set_private_data};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(D3d11, "IUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "IUnknown::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "IUnknown::Release", drop_reference)),
    ],
};

/// ID3D11Device3。
pub static ID3D11DEVICE3: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Device3",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Device3::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Device3::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBuffer", create_buffer)),
        Slot::Missing("ID3D11Device3::CreateTexture1D"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture2D", create_texture2d)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture3D", create_texture3d)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateShaderResourceView", create_shader_resource_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateUnorderedAccessView", create_unordered_access_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRenderTargetView", create_render_target_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilView", create_depth_stencil_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateInputLayout", create_input_layout)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateVertexShader", create_vertex_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateGeometryShader", create_geometry_shader)),
        Slot::Missing("ID3D11Device3::CreateGeometryShaderWithStreamOutput"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePixelShader", create_pixel_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateHullShader", create_hull_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDomainShader", create_domain_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateComputeShader", create_compute_shader)),
        Slot::Missing("ID3D11Device3::CreateClassLinkage"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState", create_blend_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilState", create_depth_stencil_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState", create_rasterizer_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateSamplerState", create_sampler_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery", create_query)),
        Slot::Missing("ID3D11Device3::CreatePredicate"),
        Slot::Missing("ID3D11Device3::CreateCounter"),
        Slot::Missing("ID3D11Device3::CreateDeferredContext"),
        Slot::Missing("ID3D11Device3::OpenSharedResource"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFormatSupport", check_format_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels", check_multisample_quality_levels)),
        Slot::Missing("ID3D11Device3::CheckCounterInfo"),
        Slot::Missing("ID3D11Device3::CheckCounter"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFeatureSupport", check_feature_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11Device3::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetFeatureLevel", get_feature_level)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetCreationFlags", get_creation_flags)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetDeviceRemovedReason", get_device_removed_reason)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext", get_immediate_context)),
        Slot::Missing("ID3D11Device3::SetExceptionMode"),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetExceptionMode", get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext1", get_immediate_context)),
        Slot::Missing("ID3D11Device3::CreateDeferredContext1"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState1", create_blend_state1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState1", create_rasterizer_state1)),
        Slot::Missing("ID3D11Device3::CreateDeviceContextState"),
        Slot::Missing("ID3D11Device3::OpenSharedResource1"),
        Slot::Missing("ID3D11Device3::OpenSharedResourceByName"),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext2", get_immediate_context)),
        Slot::Missing("ID3D11Device3::CreateDeferredContext2"),
        Slot::Missing("ID3D11Device3::GetResourceTiling"),
        Slot::Missing("ID3D11Device3::CheckMultisampleQualityLevels1"),
        Slot::Missing("ID3D11Device3::CreateTexture2D1"),
        Slot::Missing("ID3D11Device3::CreateTexture3D1"),
        Slot::Missing("ID3D11Device3::CreateRasterizerState2"),
        Slot::Missing("ID3D11Device3::CreateShaderResourceView1"),
        Slot::Missing("ID3D11Device3::CreateUnorderedAccessView1"),
        Slot::Missing("ID3D11Device3::CreateRenderTargetView1"),
        Slot::Missing("ID3D11Device3::CreateQuery1"),
        Slot::Missing("ID3D11Device3::GetImmediateContext3"),
        Slot::Missing("ID3D11Device3::CreateDeferredContext3"),
        Slot::Missing("ID3D11Device3::WriteToSubresource"),
        Slot::Missing("ID3D11Device3::ReadFromSubresource"),
    ],
};

/// ID3D11DeviceContext2。
pub static ID3D11DEVICECONTEXT2: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11DeviceContext2",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11DeviceContext2::SetPrivateDataInterface"),
        Slot::Missing("ID3D11DeviceContext2::VSSetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::PSSetShaderResources", ps_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::PSSetShader", ps_set_shader)),
        Slot::Missing("ID3D11DeviceContext2::PSSetSamplers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::VSSetShader", vs_set_shader)),
        Slot::Missing("ID3D11DeviceContext2::DrawIndexed"),
        Slot::Missing("ID3D11DeviceContext2::Draw"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::Map", map)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::Unmap", unmap)),
        Slot::Missing("ID3D11DeviceContext2::PSSetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::IASetInputLayout", ia_set_input_layout)),
        Slot::Missing("ID3D11DeviceContext2::IASetVertexBuffers"),
        Slot::Missing("ID3D11DeviceContext2::IASetIndexBuffer"),
        Slot::Missing("ID3D11DeviceContext2::DrawIndexedInstanced"),
        Slot::Missing("ID3D11DeviceContext2::DrawInstanced"),
        Slot::Missing("ID3D11DeviceContext2::GSSetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GSSetShader", gs_set_shader)),
        Slot::Missing("ID3D11DeviceContext2::IASetPrimitiveTopology"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::VSSetShaderResources", vs_set_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::VSSetSamplers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::Begin", begin)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::End", end)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GetData", get_data)),
        Slot::Missing("ID3D11DeviceContext2::SetPredication"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GSSetShaderResources", gs_set_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::GSSetSamplers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMSetRenderTargets", om_set_render_targets)),
        Slot::Missing("ID3D11DeviceContext2::OMSetRenderTargetsAndUnorderedAccessViews"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMSetBlendState", om_set_blend_state)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMSetDepthStencilState", om_set_depth_stencil_state)),
        Slot::Missing("ID3D11DeviceContext2::SOSetTargets"),
        Slot::Missing("ID3D11DeviceContext2::DrawAuto"),
        Slot::Missing("ID3D11DeviceContext2::DrawIndexedInstancedIndirect"),
        Slot::Missing("ID3D11DeviceContext2::DrawInstancedIndirect"),
        Slot::Missing("ID3D11DeviceContext2::Dispatch"),
        Slot::Missing("ID3D11DeviceContext2::DispatchIndirect"),
        Slot::Missing("ID3D11DeviceContext2::RSSetState"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::RSSetViewports", rs_set_viewports)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::RSSetScissorRects", rs_set_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::CopySubresourceRegion", copy_subresource_region)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::CopyResource", copy_resource)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::UpdateSubresource", update_subresource)),
        Slot::Missing("ID3D11DeviceContext2::CopyStructureCount"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::ClearRenderTargetView", clear_render_target_view)),
        Slot::Missing("ID3D11DeviceContext2::ClearUnorderedAccessViewUint"),
        Slot::Missing("ID3D11DeviceContext2::ClearUnorderedAccessViewFloat"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::ClearDepthStencilView", clear_depth_stencil_view)),
        Slot::Missing("ID3D11DeviceContext2::GenerateMips"),
        Slot::Missing("ID3D11DeviceContext2::SetResourceMinLOD"),
        Slot::Missing("ID3D11DeviceContext2::GetResourceMinLOD"),
        Slot::Missing("ID3D11DeviceContext2::ResolveSubresource"),
        Slot::Missing("ID3D11DeviceContext2::ExecuteCommandList"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::HSSetShaderResources", hs_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::HSSetShader", hs_set_shader)),
        Slot::Missing("ID3D11DeviceContext2::HSSetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::HSSetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::DSSetShaderResources", ds_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::DSSetShader", ds_set_shader)),
        Slot::Missing("ID3D11DeviceContext2::DSSetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::DSSetConstantBuffers"),
        Slot::Missing("ID3D11DeviceContext2::CSSetShaderResources"),
        Slot::Missing("ID3D11DeviceContext2::CSSetUnorderedAccessViews"),
        Slot::Missing("ID3D11DeviceContext2::CSSetShader"),
        Slot::Missing("ID3D11DeviceContext2::CSSetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::CSSetConstantBuffers"),
        Slot::Missing("ID3D11DeviceContext2::VSGetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::PSGetShaderResources", ps_get_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::PSGetShader", ps_get_shader)),
        Slot::Missing("ID3D11DeviceContext2::PSGetSamplers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::VSGetShader", vs_get_shader)),
        Slot::Missing("ID3D11DeviceContext2::PSGetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::IAGetInputLayout", ia_get_input_layout)),
        Slot::Missing("ID3D11DeviceContext2::IAGetVertexBuffers"),
        Slot::Missing("ID3D11DeviceContext2::IAGetIndexBuffer"),
        Slot::Missing("ID3D11DeviceContext2::GSGetConstantBuffers"),
        Slot::Missing("ID3D11DeviceContext2::GSGetShader"),
        Slot::Missing("ID3D11DeviceContext2::IAGetPrimitiveTopology"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::VSGetShaderResources", vs_get_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::VSGetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::GetPredication"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GSGetShaderResources", gs_get_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::GSGetSamplers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMGetRenderTargets", om_get_render_targets)),
        Slot::Missing("ID3D11DeviceContext2::OMGetRenderTargetsAndUnorderedAccessViews"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMGetBlendState", om_get_blend_state)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::OMGetDepthStencilState", om_get_depth_stencil_state)),
        Slot::Missing("ID3D11DeviceContext2::SOGetTargets"),
        Slot::Missing("ID3D11DeviceContext2::RSGetState"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::RSGetViewports", rs_get_viewports)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::RSGetScissorRects", rs_get_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::HSGetShaderResources", hs_get_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::HSGetShader"),
        Slot::Missing("ID3D11DeviceContext2::HSGetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::HSGetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::DSGetShaderResources", ds_get_shader_resources)),
        Slot::Missing("ID3D11DeviceContext2::DSGetShader"),
        Slot::Missing("ID3D11DeviceContext2::DSGetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::DSGetConstantBuffers"),
        Slot::Missing("ID3D11DeviceContext2::CSGetShaderResources"),
        Slot::Missing("ID3D11DeviceContext2::CSGetUnorderedAccessViews"),
        Slot::Missing("ID3D11DeviceContext2::CSGetShader"),
        Slot::Missing("ID3D11DeviceContext2::CSGetSamplers"),
        Slot::Missing("ID3D11DeviceContext2::CSGetConstantBuffers"),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::ClearState", clear_state)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::Flush", flush)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GetType", get_type)),
        Slot::Api(api!(D3d11, "ID3D11DeviceContext2::GetContextFlags", get_context_flags)),
        Slot::Missing("ID3D11DeviceContext2::FinishCommandList"),
        Slot::Missing("ID3D11DeviceContext2::CopySubresourceRegion1"),
        Slot::Missing("ID3D11DeviceContext2::UpdateSubresource1"),
        Slot::Missing("ID3D11DeviceContext2::DiscardResource"),
        Slot::Missing("ID3D11DeviceContext2::DiscardView"),
        Slot::Missing("ID3D11DeviceContext2::VSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::HSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::DSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::GSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::PSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::CSSetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::VSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::HSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::DSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::GSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::PSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::CSGetConstantBuffers1"),
        Slot::Missing("ID3D11DeviceContext2::SwapDeviceContextState"),
        Slot::Missing("ID3D11DeviceContext2::ClearView"),
        Slot::Missing("ID3D11DeviceContext2::DiscardView1"),
        Slot::Missing("ID3D11DeviceContext2::UpdateTileMappings"),
        Slot::Missing("ID3D11DeviceContext2::CopyTileMappings"),
        Slot::Missing("ID3D11DeviceContext2::CopyTiles"),
        Slot::Missing("ID3D11DeviceContext2::UpdateTiles"),
        Slot::Missing("ID3D11DeviceContext2::ResizeTilePool"),
        Slot::Missing("ID3D11DeviceContext2::TiledResourceBarrier"),
        Slot::Missing("ID3D11DeviceContext2::IsAnnotationEnabled"),
        Slot::Missing("ID3D11DeviceContext2::SetMarkerInt"),
        Slot::Missing("ID3D11DeviceContext2::BeginEventInt"),
        Slot::Missing("ID3D11DeviceContext2::EndEvent"),
    ],
};

/// ID3D11Buffer。
pub static ID3D11BUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Buffer::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11Buffer::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetType", resource_type)),
        Slot::Missing("ID3D11Buffer::SetEvictionPriority"),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDesc", resource_desc)),
    ],
};

/// ID3D11Texture2D。
pub static ID3D11TEXTURE2D: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Texture2D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture2D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11Texture2D::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetType", resource_type)),
        Slot::Missing("ID3D11Texture2D::SetEvictionPriority"),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDesc", resource_desc)),
    ],
};

/// ID3D11Texture3D。
pub static ID3D11TEXTURE3D: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Texture3D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture3D::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11Texture3D::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetType", resource_type)),
        Slot::Missing("ID3D11Texture3D::SetEvictionPriority"),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDesc", resource_desc)),
    ],
};

/// ID3D11ShaderResourceView。
pub static ID3D11SHADERRESOURCEVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11ShaderResourceView::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDesc", view_desc)),
    ],
};

/// ID3D11RenderTargetView。
pub static ID3D11RENDERTARGETVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11RenderTargetView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11RenderTargetView::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDesc", view_desc)),
    ],
};

/// ID3D11DepthStencilView。
pub static ID3D11DEPTHSTENCILVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11DepthStencilView::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDesc", view_desc)),
    ],
};

/// ID3D11UnorderedAccessView。
pub static ID3D11UNORDEREDACCESSVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11UnorderedAccessView::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDesc", view_desc)),
    ],
};

/// ID3D11BlendState1。
pub static ID3D11BLENDSTATE1: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11BlendState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11BlendState1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11BlendState1::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc", blend_desc)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc1", blend_desc1)),
    ],
};

/// ID3D11RasterizerState1。
pub static ID3D11RASTERIZERSTATE1: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11RasterizerState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11RasterizerState1::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc", raster_desc)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc1", raster_desc1)),
    ],
};

/// ID3D11DepthStencilState。
pub static ID3D11DEPTHSTENCILSTATE: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11DepthStencilState::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDesc", depth_desc)),
    ],
};

/// ID3D11SamplerState。
pub static ID3D11SAMPLERSTATE: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11SamplerState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11SamplerState::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDesc", sampler_desc)),
    ],
};

/// ID3D11Query。
pub static ID3D11QUERY: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Query::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11Query::SetPrivateDataInterface"),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDataSize", get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDesc", query_desc)),
    ],
};

/// ID3D11InputLayout。
pub static ID3D11INPUTLAYOUT: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11InputLayout::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11InputLayout::SetPrivateDataInterface"),
    ],
};

/// ID3D11VertexShader。
pub static ID3D11VERTEXSHADER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11VertexShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11VertexShader::SetPrivateDataInterface"),
    ],
};

/// ID3D11PixelShader。
pub static ID3D11PIXELSHADER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11PixelShader::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D11PixelShader::SetPrivateDataInterface"),
    ],
};

/// ID3DUserDefinedAnnotation。
pub static ID3DUSERDEFINEDANNOTATION: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3DUserDefinedAnnotation",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::Release", drop_reference)),
        Slot::Missing("ID3DUserDefinedAnnotation::BeginEvent"),
        Slot::Missing("ID3DUserDefinedAnnotation::EndEvent"),
        Slot::Missing("ID3DUserDefinedAnnotation::SetMarker"),
        Slot::Missing("ID3DUserDefinedAnnotation::GetStatus"),
    ],
};

/// ID3D10Buffer。
pub static ID3D10BUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D10Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Buffer::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Release", drop_reference)),
        Slot::Missing("ID3D10Buffer::GetDevice"),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateData", set_private_data)),
        Slot::Missing("ID3D10Buffer::SetPrivateDataInterface"),
        Slot::Missing("ID3D10Buffer::GetType"),
        Slot::Missing("ID3D10Buffer::SetEvictionPriority"),
        Slot::Missing("ID3D10Buffer::GetEvictionPriority"),
        Slot::Missing("ID3D10Buffer::Map"),
        Slot::Missing("ID3D10Buffer::Unmap"),
        Slot::Missing("ID3D10Buffer::GetDesc"),
    ],
};
