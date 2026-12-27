//! Direct3D 11 のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の d3d11.h から d3d11_3.h までの宣言の順で、guest/d3d11.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod context;

use super::context_state::create_context_state;
use crate::d3d11::subres::{read_from_subresource, write_to_subresource};
use crate::d3d11::command::{create_deferred_context, get_list_flags};
use crate::d3d11::constants::{gs_set_constant_buffers, gs_set_samplers, ps_set_constant_buffers, ps_set_samplers, vs_set_constant_buffers, vs_set_samplers};
use crate::d3d11::bind::{clear_state, flush, gs_set_shader_resources, om_set_render_targets, ps_set_shader_resources, vs_set_shader_resources};
use crate::d3d11::draw::{draw_indexed, draw_indexed_instanced, draw_instanced, draw_vertices};
use crate::d3d11::shader::ia_set_input_layout;
use super::linkage::{create_class_instance, create_class_linkage, get_class_instance, instance_desc, instance_linkage, instance_name, instance_type_name};
use crate::d3d11::input::{ia_get_primitive_topology, ia_set_index_buffer, ia_set_primitive_topology, so_set_targets};
use crate::d3d11::query::set_predication;
use crate::d3d11::raster::{om_set_blend_state, om_set_depth_stencil_state, rs_get_scissor_rects, rs_set_scissor_rects, rs_set_state};
use crate::d3d11::copy::{copy_resource, copy_subresource_region, update_subresource};
use crate::d3d11::clear::{clear_depth_stencil_view, clear_render_target_view};
use crate::d3d11::shrink::generate_mips;
use crate::d3d11::resolve::resolve_subresource;
use crate::d3d11::device10::{check_format_support10, check_multisample_quality_levels10, get_predication10, get_text_filter_size10, gs_get_constant_buffers10, gs_get_samplers10, gs_get_shader10, gs_get_shader_resources10, gs_set_shader10, ia_get_index_buffer10, ia_get_input_layout10, ia_get_vertex_buffers10, ia_set_vertex_buffers10, om_get_blend_state10, om_get_depth_stencil_state10, om_get_render_targets10, ps_get_constant_buffers10, ps_get_samplers10, ps_get_shader10, ps_get_shader_resources10, ps_set_shader10, rs_get_state10, rs_get_viewports10, rs_set_viewports10, set_text_filter_size10, so_get_targets10, vs_get_constant_buffers10, vs_get_samplers10, vs_get_shader10, vs_get_shader_resources10, vs_set_shader10};
pub use self::context::ID3D11DEVICECONTEXT2;
use super::context::{annotation_begin, annotation_end, annotation_mark, annotation_status, get_device};
use super::create::{create_buffer, create_texture1d, create_texture2d, create_texture2d1, create_texture3d, create_texture3d1};
use super::multithread;
use super::device::{check_counter, check_counter_info, create_counter, get_creation_flags, get_device_removed_reason, get_exception_mode, get_feature_level, get_feature_level_ten, get_immediate_context, set_exception_mode};
use super::features::check_feature_support;
use super::formats::{check_format_support, check_multisample_quality_levels, check_multisample_quality_levels1};
use super::query::{begin10, create_counter10, create_predicate10, create_query10, end10, get_data10, get_data_size10, create_predicate, create_query, create_query1, get_data_size, query_desc, query_desc1};
use super::resource::{get_eviction_priority, resource_desc, resource_desc1, resource_type, set_eviction_priority};
use super::shader::{create_geometry_shader10, create_input_layout10, create_pixel_shader10, create_vertex_shader10, create_compute_shader, create_domain_shader, create_geometry_shader, create_hull_shader, create_input_layout, create_pixel_shader, create_vertex_shader};
use super::states::{blend_desc, blend_desc1, blend_desc10, blend_desc101, create_blend_state, create_blend_state1, create_blend_state10, create_blend_state101, create_depth_stencil_state10, create_rasterizer_state10, create_sampler_state10, create_depth_stencil_state, create_rasterizer_state, create_rasterizer_state1, create_rasterizer_state2, create_sampler_state, depth_desc, raster_desc, raster_desc1, raster_desc2, sampler_desc};
use super::ten::{create_depth_stencil_view10, create_render_target_view10, create_shader_resource_view10, create_shader_resource_view101, view_desc10, view_resource10, create_buffer10, create_texture1d10, create_texture2d10, create_texture3d10, get_device10, map_buffer10, map_line10, map_plane10, map_volume10, resource_desc10, unmap_buffer10, unmap_texture10};
use super::view::{create_depth_stencil_view, create_render_target_view, create_render_target_view1, create_shader_resource_view, create_shader_resource_view1, create_unordered_access_view, create_unordered_access_view1, get_resource, view_desc, view_desc1};
use crate::dxgi::object::{add_ref, drop_reference, query_interface};
use crate::dxgi::private::{get_private_data, set_private_data, set_private_data_interface};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(D3d11, "IUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "IUnknown::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "IUnknown::Release", drop_reference)),
    ],
};

/// ID3D11Device3。
pub static ID3D11DEVICE3: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Device3",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Device3::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Device3::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBuffer", create_buffer)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture1D", create_texture1d)),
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
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateClassLinkage", create_class_linkage)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState", create_blend_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilState", create_depth_stencil_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState", create_rasterizer_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateSamplerState", create_sampler_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery", create_query)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePredicate", create_predicate)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateCounter", create_counter)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext", create_deferred_context)),
        Slot::Missing("ID3D11Device3::OpenSharedResource"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFormatSupport", check_format_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels", check_multisample_quality_levels)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounterInfo", check_counter_info)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounter", check_counter)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFeatureSupport", check_feature_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetFeatureLevel", get_feature_level)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetCreationFlags", get_creation_flags)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetDeviceRemovedReason", get_device_removed_reason)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext", get_immediate_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetExceptionMode", set_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetExceptionMode", get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext1", get_immediate_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext1", create_deferred_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState1", create_blend_state1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState1", create_rasterizer_state1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeviceContextState", create_context_state)),
        Slot::Missing("ID3D11Device3::OpenSharedResource1"),
        Slot::Missing("ID3D11Device3::OpenSharedResourceByName"),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext2", get_immediate_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext2", create_deferred_context)),
        Slot::Missing("ID3D11Device3::GetResourceTiling"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels1", check_multisample_quality_levels1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture2D1", create_texture2d1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture3D1", create_texture3d1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState2", create_rasterizer_state2)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateShaderResourceView1", create_shader_resource_view1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateUnorderedAccessView1", create_unordered_access_view1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRenderTargetView1", create_render_target_view1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery1", create_query1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext3", get_immediate_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext3", create_deferred_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::WriteToSubresource", write_to_subresource)),
        Slot::Api(api!(D3d11, "ID3D11Device3::ReadFromSubresource", read_from_subresource)),
    ],
};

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
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDesc", resource_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDesc", resource_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDesc", resource_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDesc", resource_desc)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D1::GetDesc1", resource_desc1)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDesc", resource_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc", resource_desc)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D1::GetDesc1", resource_desc1)),
    ],
};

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
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDesc", view_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDesc", view_desc)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView1::GetDesc1", view_desc1)),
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
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDesc", view_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDesc", view_desc)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView1::GetDesc1", view_desc1)),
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
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDesc", view_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDesc", view_desc)),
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
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetResource", get_resource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc", view_desc)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView1::GetDesc1", view_desc1)),
    ],
};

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

/// ID3DDeviceContextState の表 (ID3D11DeviceChild の並び)。
pub static ID3DDEVICECONTEXTSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3DDeviceContextState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::SetPrivateDataInterface", set_private_data_interface)),
    ],
};

/// ID3D11ClassLinkage。
pub static ID3D11CLASSLINKAGE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ClassLinkage",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetClassInstance", get_class_instance)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::CreateClassInstance", create_class_instance)),
    ],
};

/// ID3D11ClassInstance。
pub static ID3D11CLASSINSTANCE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ClassInstance",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetClassLinkage", instance_linkage)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetDesc", instance_desc)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetInstanceName", instance_name)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetTypeName", instance_type_name)),
    ],
};

/// ID3D11CommandList。
pub static ID3D11COMMANDLIST: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11CommandList",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11CommandList::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetDevice", get_device)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetContextFlags", get_list_flags)),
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

/// ID3DUserDefinedAnnotation。
pub static ID3DUSERDEFINEDANNOTATION: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3DUserDefinedAnnotation",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::BeginEvent", annotation_begin)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::EndEvent", annotation_end)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::SetMarker", annotation_mark)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::GetStatus", annotation_status)),
    ],
};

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
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Map", map_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Unmap", unmap_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetDesc", resource_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Map", map_line10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture1D::GetDesc", resource_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Map", map_plane10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture2D::GetDesc", resource_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetType", resource_type)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::SetEvictionPriority", set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetEvictionPriority", get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Map", map_volume10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::Unmap", unmap_texture10)),
        Slot::Api(api!(D3d11, "ID3D10Texture3D::GetDesc", resource_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetResource", view_resource10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDesc", view_desc10)),
        Slot::Api(api!(D3d11, "ID3D10ShaderResourceView1::GetDesc1", view_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc", blend_desc10)),
        Slot::Api(api!(D3d11, "ID3D10BlendState1::GetDesc1", blend_desc101)),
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
        Slot::Api(api!(D3d11, "ID3D10DepthStencilState::GetDesc", depth_desc)),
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
        Slot::Api(api!(D3d11, "ID3D10RasterizerState::GetDesc", raster_desc)),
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
        Slot::Api(api!(D3d11, "ID3D10SamplerState::GetDesc", sampler_desc)),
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
        Slot::Api(api!(D3d11, "ID3D10Query::GetDataSize", get_data_size10)),
        Slot::Api(api!(D3d11, "ID3D10Query::GetDesc", query_desc)),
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
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetResource", view_resource10)),
        Slot::Api(api!(D3d11, "ID3D10RenderTargetView::GetDesc", view_desc10)),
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
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetResource", view_resource10)),
        Slot::Api(api!(D3d11, "ID3D10DepthStencilView::GetDesc", view_desc10)),
    ],
};

/// ID3D10Device1。
pub static ID3D10DEVICE1: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Device1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Device1::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Device1::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetConstantBuffers", vs_set_constant_buffers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetShaderResources", ps_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetShader", ps_set_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetSamplers", ps_set_samplers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetShader", vs_set_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawIndexed", draw_indexed)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Draw", draw_vertices)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSSetConstantBuffers", ps_set_constant_buffers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetInputLayout", ia_set_input_layout)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetVertexBuffers", ia_set_vertex_buffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetIndexBuffer", ia_set_index_buffer)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawIndexedInstanced", draw_indexed_instanced)),
        Slot::Api(api!(D3d11, "ID3D10Device1::DrawInstanced", draw_instanced)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetConstantBuffers", gs_set_constant_buffers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetShader", gs_set_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IASetPrimitiveTopology", ia_set_primitive_topology)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetShaderResources", vs_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSSetSamplers", vs_set_samplers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPredication", set_predication)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetShaderResources", gs_set_shader_resources)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSSetSamplers", gs_set_samplers)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetRenderTargets", om_set_render_targets)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetBlendState", om_set_blend_state)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMSetDepthStencilState", om_set_depth_stencil_state)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SOSetTargets", so_set_targets)),
        Slot::Missing("ID3D10Device1::DrawAuto"),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetState", rs_set_state)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetViewports", rs_set_viewports10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSSetScissorRects", rs_set_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CopySubresourceRegion", copy_subresource_region)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CopyResource", copy_resource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::UpdateSubresource", update_subresource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearRenderTargetView", clear_render_target_view)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearDepthStencilView", clear_depth_stencil_view)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GenerateMips", generate_mips)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ResolveSubresource", resolve_subresource)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetConstantBuffers", vs_get_constant_buffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetShaderResources", ps_get_shader_resources10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetShader", ps_get_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetSamplers", ps_get_samplers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetShader", vs_get_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::PSGetConstantBuffers", ps_get_constant_buffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetInputLayout", ia_get_input_layout10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetVertexBuffers", ia_get_vertex_buffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetIndexBuffer", ia_get_index_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetConstantBuffers", gs_get_constant_buffers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetShader", gs_get_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::IAGetPrimitiveTopology", ia_get_primitive_topology)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetShaderResources", vs_get_shader_resources10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::VSGetSamplers", vs_get_samplers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetPredication", get_predication10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetShaderResources", gs_get_shader_resources10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GSGetSamplers", gs_get_samplers10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetRenderTargets", om_get_render_targets10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetBlendState", om_get_blend_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::OMGetDepthStencilState", om_get_depth_stencil_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SOGetTargets", so_get_targets10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetState", rs_get_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetViewports", rs_get_viewports10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::RSGetScissorRects", rs_get_scissor_rects)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetDeviceRemovedReason", get_device_removed_reason)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetExceptionMode", set_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetExceptionMode", get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetPrivateDataInterface", set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D10Device1::ClearState", clear_state)),
        Slot::Api(api!(D3d11, "ID3D10Device1::Flush", flush)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBuffer", create_buffer10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture1D", create_texture1d10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture2D", create_texture2d10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateTexture3D", create_texture3d10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateShaderResourceView", create_shader_resource_view10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateRenderTargetView", create_render_target_view10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateDepthStencilView", create_depth_stencil_view10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateInputLayout", create_input_layout10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateVertexShader", create_vertex_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateGeometryShader", create_geometry_shader10)),
        Slot::Missing("ID3D10Device1::CreateGeometryShaderWithStreamOutput"),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreatePixelShader", create_pixel_shader10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBlendState", create_blend_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateDepthStencilState", create_depth_stencil_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateRasterizerState", create_rasterizer_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateSamplerState", create_sampler_state10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateQuery", create_query10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreatePredicate", create_predicate10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateCounter", create_counter10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckFormatSupport", check_format_support10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckMultisampleQualityLevels", check_multisample_quality_levels10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckCounterInfo", check_counter_info)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CheckCounter", check_counter)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetCreationFlags", get_creation_flags)),
        Slot::Missing("ID3D10Device1::OpenSharedResource"),
        Slot::Api(api!(D3d11, "ID3D10Device1::SetTextFilterSize", set_text_filter_size10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetTextFilterSize", get_text_filter_size10)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateShaderResourceView1", create_shader_resource_view101)),
        Slot::Api(api!(D3d11, "ID3D10Device1::CreateBlendState1", create_blend_state101)),
        Slot::Api(api!(D3d11, "ID3D10Device1::GetFeatureLevel", get_feature_level_ten)),
    ],
};

/// ID3D10Multithread。
pub static ID3D10MULTITHREAD: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D10Multithread",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Multithread::QueryInterface", query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::AddRef", add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Release", drop_reference)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Enter", multithread::enter_lock)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::Leave", multithread::leave_lock)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::SetMultithreadProtected", multithread::set_protected)),
        Slot::Api(api!(D3d11, "ID3D10Multithread::GetMultithreadProtected", multithread::get_protected)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 49] = [
    &IUNKNOWN,
    &ID3D11DEVICE3,
    &ID3D11BUFFER,
    &ID3D11TEXTURE1D,
    &ID3D11TEXTURE2D,
    &ID3D11TEXTURE2D1,
    &ID3D11TEXTURE3D,
    &ID3D11TEXTURE3D1,
    &ID3D11SHADERRESOURCEVIEW,
    &ID3D11SHADERRESOURCEVIEW1,
    &ID3D11RENDERTARGETVIEW,
    &ID3D11RENDERTARGETVIEW1,
    &ID3D11DEPTHSTENCILVIEW,
    &ID3D11UNORDEREDACCESSVIEW,
    &ID3D11UNORDEREDACCESSVIEW1,
    &ID3D11BLENDSTATE1,
    &ID3D11RASTERIZERSTATE1,
    &ID3D11RASTERIZERSTATE2,
    &ID3D11DEPTHSTENCILSTATE,
    &ID3D11SAMPLERSTATE,
    &ID3D11QUERY,
    &ID3D11QUERY1,
    &ID3D11INPUTLAYOUT,
    &ID3D11COMMANDLIST,
    &ID3D11CLASSLINKAGE,
    &ID3DDEVICECONTEXTSTATE,
    &ID3D11CLASSINSTANCE,
    &ID3D11VERTEXSHADER,
    &ID3D11PIXELSHADER,
    &ID3DUSERDEFINEDANNOTATION,
    &ID3D10BUFFER, &ID3D10TEXTURE1D, &ID3D10TEXTURE2D, &ID3D10TEXTURE3D, &ID3D10SHADERRESOURCEVIEW1, &ID3D10RENDERTARGETVIEW, &ID3D10DEPTHSTENCILVIEW,
    &ID3D10BLENDSTATE1,
    &ID3D10DEPTHSTENCILSTATE,
    &ID3D10RASTERIZERSTATE,
    &ID3D10SAMPLERSTATE,
    &ID3D10VERTEXSHADER,
    &ID3D10GEOMETRYSHADER,
    &ID3D10PIXELSHADER,
    &ID3D10INPUTLAYOUT,
    &ID3D10QUERY,
    &ID3D10DEVICE1,
    &ID3D10MULTITHREAD,
    &context::ID3D11DEVICECONTEXT2,
];
