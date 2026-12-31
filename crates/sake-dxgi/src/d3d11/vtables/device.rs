//! 仮想関数の表: デバイスと、それに並ぶインターフェイス (クラスの連結・コマンドリスト・文脈の状態・注釈)。
use sake_d3d11_core::object::sharing::{OpenSharedResource};
use sake_d3d11_core::object::sharing::nt::{OpenSharedResource1, OpenSharedResourceByName};
use sake_d3d11_core::object::swapping::{CreateDeviceContextState};
use crate::dxgi::views::sharing;
use crate::dxgi::views::swapping;
use sake_d3d11_core::object::creating::{CreateBuffer, CreateTexture1D, CreateTexture2D, CreateTexture2D1, CreateTexture3D, CreateTexture3D1};
use sake_d3d11_core::object::polling::{CreateDeferredContext};
use crate::dxgi::views::creating;
use sake_d3d11_core::object::storing::{read_from_subresource, write_to_subresource};
use crate::dxgi::views::storing;
use sake_d3d11_core::object::capabilities::{check_feature_support, check_format_support, check_multisample_quality_levels, check_multisample_quality_levels1};
use sake_d3d11_core::object::settings::{check_counter_info, get_creation_flags, get_exception_mode, get_feature_level, get_list_flags, set_exception_mode, succeed_on_device};
use sake_d3d11_core::object::unknown::{GetClassLinkage};
use crate::dxgi::views::described;
use crate::dxgi::views::objects;
use sake_d3d11_core::object::unknown::{AddRef, GetDevice, GetImmediateContext, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use sake_d3d11_core::object::context::{annotation_end, annotation_begin, annotation_mark, annotation_status};
use crate::dxgi::views::contexts;
use super::*;

/// ID3D11Device3。
pub static ID3D11DEVICE3: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11Device3",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11Device3::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11Device3::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBuffer", narrow step(creating) CreateBuffer)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture1D", narrow step(creating) CreateTexture1D)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture2D", narrow step(creating) CreateTexture2D)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture3D", narrow step(creating) CreateTexture3D)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateShaderResourceView", narrow step(creating) CreateShaderResourceView)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateUnorderedAccessView", narrow step(creating) CreateUnorderedAccessView)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRenderTargetView", narrow step(creating) CreateRenderTargetView)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilView", narrow step(creating) CreateDepthStencilView)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateInputLayout", narrow step(creating) CreateInputLayout)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateVertexShader", narrow step(creating) CreateVertexShader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateGeometryShader", narrow step(creating) CreateGeometryShader)),
        Slot::Missing("ID3D11Device3::CreateGeometryShaderWithStreamOutput"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePixelShader", narrow step(creating) CreatePixelShader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateHullShader", narrow step(creating) CreateHullShader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDomainShader", narrow step(creating) CreateDomainShader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateComputeShader", narrow step(creating) CreateComputeShader)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateClassLinkage", narrow step(creating) CreateClassLinkage)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState", narrow step(creating) CreateBlendState)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDepthStencilState", narrow step(creating) CreateDepthStencilState)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState", narrow step(creating) CreateRasterizerState)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateSamplerState", narrow step(creating) CreateSamplerState)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery", narrow step(creating) CreateQuery)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreatePredicate", narrow step(creating) CreatePredicate)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateCounter", narrow pure(described) create_counter)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext", narrow step(creating) CreateDeferredContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::OpenSharedResource", narrow step(sharing) OpenSharedResource)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFormatSupport", narrow pure(described) check_format_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels", narrow pure(described) check_multisample_quality_levels)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounterInfo", narrow pure(described) check_counter_info)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckCounter", narrow pure(described) check_counter)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckFeatureSupport", narrow pure(described) check_feature_support)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetFeatureLevel", narrow pure(described) get_feature_level)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetCreationFlags", narrow pure(described) get_creation_flags)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetDeviceRemovedReason", narrow pure(described) succeed_on_device)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext", narrow step(unknown) GetImmediateContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::SetExceptionMode", narrow pure(objects) set_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetExceptionMode", narrow pure(described) get_exception_mode)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext1", narrow step(unknown) GetImmediateContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext1", narrow step(creating) CreateDeferredContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateBlendState1", narrow step(creating) CreateBlendState1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState1", narrow step(creating) CreateRasterizerState1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeviceContextState", narrow step(swapping) CreateDeviceContextState)),
        Slot::Api(api!(D3d11, "ID3D11Device3::OpenSharedResource1", narrow step(sharing) OpenSharedResource1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::OpenSharedResourceByName", narrow step(sharing) OpenSharedResourceByName)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext2", narrow step(unknown) GetImmediateContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext2", narrow step(creating) CreateDeferredContext)),
        Slot::Missing("ID3D11Device3::GetResourceTiling"),
        Slot::Api(api!(D3d11, "ID3D11Device3::CheckMultisampleQualityLevels1", narrow pure(described) check_multisample_quality_levels1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture2D1", narrow step(creating) CreateTexture2D1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateTexture3D1", narrow step(creating) CreateTexture3D1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRasterizerState2", narrow step(creating) CreateRasterizerState2)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateShaderResourceView1", narrow step(creating) CreateShaderResourceView1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateUnorderedAccessView1", narrow step(creating) CreateUnorderedAccessView1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateRenderTargetView1", narrow step(creating) CreateRenderTargetView1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateQuery1", narrow step(creating) CreateQuery1)),
        Slot::Api(api!(D3d11, "ID3D11Device3::GetImmediateContext3", narrow step(unknown) GetImmediateContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::CreateDeferredContext3", narrow step(creating) CreateDeferredContext)),
        Slot::Api(api!(D3d11, "ID3D11Device3::WriteToSubresource", narrow pure(storing) write_to_subresource)),
        Slot::Api(api!(D3d11, "ID3D11Device3::ReadFromSubresource", narrow pure(storing) read_from_subresource)),
    ],
};

/// ID3DDeviceContextState の表 (ID3D11DeviceChild の並び)。
pub static ID3DDEVICECONTEXTSTATE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3DDeviceContextState",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3DDeviceContextState::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
    ],
};

/// ID3D11ClassLinkage。
pub static ID3D11CLASSLINKAGE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ClassLinkage",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::GetClassInstance", narrow step(linking) GetClassInstance)),
        Slot::Api(api!(D3d11, "ID3D11ClassLinkage::CreateClassInstance", narrow step(linking) CreateClassInstance)),
    ],
};

/// ID3D11ClassInstance。
pub static ID3D11CLASSINSTANCE: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11ClassInstance",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetClassLinkage", narrow step(unknown) GetClassLinkage)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetDesc", narrow pure(described) instance_desc)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetInstanceName", narrow pure(described) instance_name)),
        Slot::Api(api!(D3d11, "ID3D11ClassInstance::GetTypeName", narrow pure(described) instance_type_name)),
    ],
};

/// ID3D11CommandList。
pub static ID3D11COMMANDLIST: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3D11CommandList",
    slots: &[
        Slot::Api(api!(D3d11, "ID3D11CommandList::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetDevice", narrow step(unknown) GetDevice)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(D3d11, "ID3D11CommandList::GetContextFlags", narrow pure(described) get_list_flags)),
    ],
};

/// ID3DUserDefinedAnnotation。
pub static ID3DUSERDEFINEDANNOTATION: Interface = Interface {
    module: sake::win::api::Dll::D3d11,
    name: "ID3DUserDefinedAnnotation",
    slots: &[
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::Release", narrow step(unknown) Release)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::BeginEvent", narrow pure(contexts) annotation_begin)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::EndEvent", narrow pure(contexts) annotation_end)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::SetMarker", narrow pure(contexts) annotation_mark)),
        Slot::Api(api!(D3d11, "ID3DUserDefinedAnnotation::GetStatus", narrow pure(contexts) annotation_status)),
    ],
};
