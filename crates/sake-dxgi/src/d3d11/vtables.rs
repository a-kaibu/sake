//! Direct3D 11 のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の d3d11.h から d3d11_3.h までの宣言の順で、guest/d3d11.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod context;
mod device;
mod resources;
mod views;
mod states;
mod ten_objects;
mod ten_device;
pub use device::*;
pub use resources::*;
pub use views::*;
pub use states::*;
pub use ten_objects::*;
pub use ten_device::*;

use super::context_state::create_context_state;
use crate::d3d11::subres::{read_from_subresource, write_to_subresource};
use crate::d3d11::command::{create_deferred_context, get_list_flags};
use crate::d3d11::constants::{gs_set_constant_buffers, gs_set_samplers, ps_set_constant_buffers, ps_set_samplers, vs_set_constant_buffers, vs_set_samplers};
use crate::d3d11::bind::{clear_state, flush, gs_set_shader_resources, om_set_render_targets, ps_set_shader_resources, vs_set_shader_resources};
use crate::d3d11::draw::{draw_indexed, draw_indexed_instanced, draw_instanced, draw_vertices};
use crate::d3d11::shader::ia_set_input_layout;
use super::linkage::{create_class_instance, create_class_linkage, get_class_instance, instance_linkage};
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
use super::sharing::open_shared_resource;
use super::create::{create_buffer, create_texture1d, create_texture2d, create_texture2d1, create_texture3d, create_texture3d1};
use super::multithread;
use super::device::{check_counter, check_counter_info, create_counter, get_creation_flags, get_device_removed_reason, get_exception_mode, get_feature_level, get_feature_level_ten, get_immediate_context, set_exception_mode};
use super::features::check_feature_support;
use super::formats::{check_format_support, check_multisample_quality_levels, check_multisample_quality_levels1};
use super::query::{begin10, create_counter10, create_predicate10, create_query10, end10, get_data10, get_data_size10, create_predicate, create_query, create_query1};
use sake_d3d11_core::object::resources::{get_eviction_priority, resource_desc, resource_desc1, resource_desc10, resource_type, set_eviction_priority};
use super::shader::{create_geometry_shader10, create_input_layout10, create_pixel_shader10, create_vertex_shader10, create_compute_shader, create_domain_shader, create_geometry_shader, create_hull_shader, create_input_layout, create_pixel_shader, create_vertex_shader};
use crate::dxgi::views::{described, objects};
use sake_d3d11_core::object::asking::{get_data_size, instance_desc, instance_name, instance_type_name, query_desc, query_desc1, view_desc, view_desc1};
use super::states::{blend_desc, blend_desc1, blend_desc10, blend_desc101, create_blend_state, create_blend_state1, create_blend_state10, create_blend_state101, create_depth_stencil_state10, create_rasterizer_state10, create_sampler_state10, create_depth_stencil_state, create_rasterizer_state, create_rasterizer_state1, create_rasterizer_state2, create_sampler_state, depth_desc, raster_desc, raster_desc1, raster_desc2, sampler_desc};
use super::ten::{create_depth_stencil_view10, create_render_target_view10, create_shader_resource_view10, create_shader_resource_view101, view_desc10, view_resource10, create_buffer10, create_texture1d10, create_texture2d10, create_texture3d10, get_device10, map_buffer10, map_line10, map_plane10, map_volume10, unmap_buffer10, unmap_texture10};
use super::view::{create_depth_stencil_view, create_render_target_view, create_render_target_view1, create_shader_resource_view, create_shader_resource_view1, create_unordered_access_view, create_unordered_access_view1, get_resource};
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

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 48] = [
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
