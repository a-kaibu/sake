//! Direct3D 11 のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の d3d11.h から d3d11_3.h までの宣言の順で、guest/d3d11.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod context;

pub use self::context::ID3D11DEVICECONTEXT2;
use super::context::{annotation_begin, annotation_end, annotation_mark, annotation_status, get_device};
use super::create::{create_buffer, create_texture1d, create_texture2d, create_texture3d};
use super::device::{check_counter, check_counter_info, create_counter, get_creation_flags, get_device_removed_reason, get_exception_mode, get_feature_level, get_immediate_context, set_exception_mode};
use super::features::check_feature_support;
use super::formats::{check_format_support, check_multisample_quality_levels};
use super::query::{create_predicate, create_query, get_data_size, query_desc};
use super::resource::{get_eviction_priority, resource_desc, resource_type, set_eviction_priority};
use super::shader::{create_compute_shader, create_domain_shader, create_geometry_shader, create_hull_shader, create_input_layout, create_pixel_shader, create_vertex_shader};
use super::states::{blend_desc, blend_desc1, create_blend_state, create_blend_state1, create_depth_stencil_state, create_rasterizer_state, create_rasterizer_state1, create_sampler_state, depth_desc, raster_desc, raster_desc1, sampler_desc};
use super::view::{create_depth_stencil_view, create_render_target_view, create_shader_resource_view, create_unordered_access_view, get_resource, view_desc};
use crate::win::dxgi::object::{add_ref, drop_reference, query_interface};
use crate::win::dxgi::private::{get_private_data, set_private_data, set_private_data_interface};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IUnknown。
pub static IUNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "IUnknown",
    slots: &[
        Slot::Api(api!(D3d11, "IUnknown::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "IUnknown::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "IUnknown::Release", typed drop_reference)),
    ],
};

/// ID3D11Device3。
pub static ID3D11DEVICE3: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Device3",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Device3::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Device3::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBuffer", typed create_buffer)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture1D", typed create_texture1d)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture2D", typed create_texture2d)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture3D", typed create_texture3d)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateShaderResourceView", typed create_shader_resource_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateUnorderedAccessView", typed create_unordered_access_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRenderTargetView", typed create_render_target_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilView", typed create_depth_stencil_view)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateInputLayout", typed create_input_layout)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateVertexShader", typed create_vertex_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateGeometryShader", typed create_geometry_shader)),
        Slot::Missing("ID3D11Device3::CreateGeometryShaderWithStreamOutput"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePixelShader", typed create_pixel_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateHullShader", typed create_hull_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDomainShader", typed create_domain_shader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateComputeShader", typed create_compute_shader)),
        Slot::Missing("ID3D11Device3::CreateClassLinkage"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState", typed create_blend_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilState", typed create_depth_stencil_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState", typed create_rasterizer_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateSamplerState", typed create_sampler_state)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery", typed create_query)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePredicate", typed create_predicate)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateCounter", typed create_counter)),
        Slot::Missing("ID3D11Device3::CreateDeferredContext"),
        Slot::Missing("ID3D11Device3::OpenSharedResource"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFormatSupport", typed check_format_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels", typed check_multisample_quality_levels)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounterInfo", typed check_counter_info)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounter", typed check_counter)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFeatureSupport", typed check_feature_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetFeatureLevel", typed get_feature_level)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetCreationFlags", typed get_creation_flags)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetDeviceRemovedReason", typed get_device_removed_reason)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext", typed get_immediate_context)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetExceptionMode", typed set_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetExceptionMode", typed get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext1", typed get_immediate_context)),
        Slot::Missing("ID3D11Device3::CreateDeferredContext1"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState1", typed create_blend_state1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState1", typed create_rasterizer_state1)),
        Slot::Missing("ID3D11Device3::CreateDeviceContextState"),
        Slot::Missing("ID3D11Device3::OpenSharedResource1"),
        Slot::Missing("ID3D11Device3::OpenSharedResourceByName"),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext2", typed get_immediate_context)),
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

/// ID3D11Buffer。
pub static ID3D11BUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Buffer::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetType", typed resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::SetEvictionPriority", typed set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetEvictionPriority", typed get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Buffer::GetDesc", typed resource_desc)),
    ],
};

/// ID3D11Texture1D。
pub static ID3D11TEXTURE1D: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Texture1D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture1D::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetType", typed resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::SetEvictionPriority", typed set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetEvictionPriority", typed get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture1D::GetDesc", typed resource_desc)),
    ],
};

/// ID3D11Texture2D。
pub static ID3D11TEXTURE2D: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Texture2D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture2D::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetType", typed resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::SetEvictionPriority", typed set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetEvictionPriority", typed get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture2D::GetDesc", typed resource_desc)),
    ],
};

/// ID3D11Texture3D。
pub static ID3D11TEXTURE3D: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Texture3D",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Texture3D::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetType", typed resource_type)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::SetEvictionPriority", typed set_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetEvictionPriority", typed get_eviction_priority)),
        Slot::Api(api!(D3d11, "ID3D11Texture3D::GetDesc", typed resource_desc)),
    ],
};

/// ID3D11ShaderResourceView。
pub static ID3D11SHADERRESOURCEVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11ShaderResourceView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetResource", typed get_resource)),
        Slot::Api(api!(D3d11, "ID3D11ShaderResourceView::GetDesc", typed view_desc)),
    ],
};

/// ID3D11RenderTargetView。
pub static ID3D11RENDERTARGETVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11RenderTargetView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetResource", typed get_resource)),
        Slot::Api(api!(D3d11, "ID3D11RenderTargetView::GetDesc", typed view_desc)),
    ],
};

/// ID3D11DepthStencilView。
pub static ID3D11DEPTHSTENCILVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetResource", typed get_resource)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilView::GetDesc", typed view_desc)),
    ],
};

/// ID3D11UnorderedAccessView。
pub static ID3D11UNORDEREDACCESSVIEW: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11UnorderedAccessView",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetResource", typed get_resource)),
        Slot::Api(api!(D3d11, "ID3D11UnorderedAccessView::GetDesc", typed view_desc)),
    ],
};

/// ID3D11BlendState1。
pub static ID3D11BLENDSTATE1: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11BlendState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11BlendState1::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc", typed blend_desc)),
        Slot::Api(api!(D3d11, "ID3D11BlendState1::GetDesc1", typed blend_desc1)),
    ],
};

/// ID3D11RasterizerState1。
pub static ID3D11RASTERIZERSTATE1: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11RasterizerState1",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc", typed raster_desc)),
        Slot::Api(api!(D3d11, "ID3D11RasterizerState1::GetDesc1", typed raster_desc1)),
    ],
};

/// ID3D11DepthStencilState。
pub static ID3D11DEPTHSTENCILSTATE: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11DepthStencilState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11DepthStencilState::GetDesc", typed depth_desc)),
    ],
};

/// ID3D11SamplerState。
pub static ID3D11SAMPLERSTATE: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11SamplerState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11SamplerState::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11SamplerState::GetDesc", typed sampler_desc)),
    ],
};

/// ID3D11Query。
pub static ID3D11QUERY: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11Query",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Query::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11Query::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11Query::SetPrivateDataInterface", typed set_private_data_interface)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDataSize", typed get_data_size)),
        Slot::Api(api!(D3d11, "ID3D11Query::GetDesc", typed query_desc)),
    ],
};

/// ID3D11InputLayout。
pub static ID3D11INPUTLAYOUT: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11InputLayout",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11InputLayout::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11InputLayout::SetPrivateDataInterface", typed set_private_data_interface)),
    ],
};

/// ID3D11VertexShader。
pub static ID3D11VERTEXSHADER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11VertexShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11VertexShader::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11VertexShader::SetPrivateDataInterface", typed set_private_data_interface)),
    ],
};

/// ID3D11PixelShader。
pub static ID3D11PIXELSHADER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D11PixelShader",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11PixelShader::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetDevice", typed get_device)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d11, "ID3D11PixelShader::SetPrivateDataInterface", typed set_private_data_interface)),
    ],
};

/// ID3DUserDefinedAnnotation。
pub static ID3DUSERDEFINEDANNOTATION: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3DUserDefinedAnnotation",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::Release", typed drop_reference)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::BeginEvent", typed annotation_begin)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::EndEvent", typed annotation_end)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::SetMarker", typed annotation_mark)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::GetStatus", typed annotation_status)),
    ],
};

/// ID3D10Buffer。
pub static ID3D10BUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3d11,
    name: "ID3D10Buffer",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D10Buffer::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::AddRef", typed add_ref)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::Release", typed drop_reference)),
        Slot::Missing("ID3D10Buffer::GetDevice"),
        Slot::Api(api!(D3d11, "ID3D10Buffer::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d11, "ID3D10Buffer::SetPrivateData", typed set_private_data)),
        Slot::Missing("ID3D10Buffer::SetPrivateDataInterface"),
        Slot::Missing("ID3D10Buffer::GetType"),
        Slot::Missing("ID3D10Buffer::SetEvictionPriority"),
        Slot::Missing("ID3D10Buffer::GetEvictionPriority"),
        Slot::Missing("ID3D10Buffer::Map"),
        Slot::Missing("ID3D10Buffer::Unmap"),
        Slot::Missing("ID3D10Buffer::GetDesc"),
    ],
};
