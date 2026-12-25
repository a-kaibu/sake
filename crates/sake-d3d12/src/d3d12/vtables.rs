//! Direct3D 12 のインターフェイスの仮想関数の表。並びは Agility SDK の d3d12.h と d3d12sdklayers.h の宣言の順。
//!
//! IUnknown の三つの方法はどのオブジェクトも同じ処理 ([`super::object`]) で、台帳の名前は ID3D12Object を使う。実装していない方法は、
//! 呼ばれたら実装していない import として止まる。

use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

use super::api::{get_root_signature_desc, get_root_signature_desc_at_version, get_unconverted_root_signature_desc};
use super::device::{get_adapter_luid, get_descriptor_handle_increment_size, get_device_removed_reason, get_node_count};
use super::object::{add_ref, query_interface, release};

/// ID3D12Debug6 (と古い版の ID3D12Debug・3・4・5)。
pub static ID3D12DEBUG: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12Debug6",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12Debug6::EnableDebugLayer"),
        Slot::Missing("ID3D12Debug6::SetEnableGPUBasedValidation"),
        Slot::Missing("ID3D12Debug6::SetEnableSynchronizedCommandQueueValidation"),
        Slot::Missing("ID3D12Debug6::SetGPUBasedValidationFlags"),
        Slot::Missing("ID3D12Debug6::DisableDebugLayer"),
        Slot::Missing("ID3D12Debug6::SetEnableAutoName"),
        Slot::Missing("ID3D12Debug6::SetForceLegacyBarrierValidation"),
    ],
};

/// ID3D12Debug1。
pub static ID3D12DEBUG1: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12Debug1",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12Debug1::EnableDebugLayer"),
        Slot::Missing("ID3D12Debug1::SetEnableGPUBasedValidation"),
        Slot::Missing("ID3D12Debug1::SetEnableSynchronizedCommandQueueValidation"),
    ],
};

/// ID3D12Debug2。
pub static ID3D12DEBUG2: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12Debug2",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12Debug2::SetGPUBasedValidationFlags"),
    ],
};

/// ID3D12Tools。
pub static ID3D12TOOLS: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12Tools",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12Tools::EnableShaderInstrumentation"),
        Slot::Missing("ID3D12Tools::ShaderInstrumentationEnabled"),
    ],
};

/// ID3D12DeviceRemovedExtendedDataSettings2 (と古い版)。
pub static ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12DeviceRemovedExtendedDataSettings2",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetAutoBreadcrumbsEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetPageFaultEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetWatsonDumpEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetBreadcrumbContextEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::UseMarkersOnlyAutoBreadcrumbs"),
    ],
};

/// ID3D12SDKConfiguration1 (と ID3D12SDKConfiguration)。
pub static ID3D12SDKCONFIGURATION: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12SDKConfiguration1",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12SDKConfiguration1::SetSDKVersion"),
        Slot::Missing("ID3D12SDKConfiguration1::CreateDeviceFactory"),
        Slot::Missing("ID3D12SDKConfiguration1::FreeUnusedSDKs"),
    ],
};

/// ID3D12DeviceFactory。
pub static ID3D12DEVICEFACTORY: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12DeviceFactory",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12DeviceFactory::InitializeFromGlobalState"),
        Slot::Missing("ID3D12DeviceFactory::ApplyToGlobalState"),
        Slot::Missing("ID3D12DeviceFactory::SetFlags"),
        Slot::Missing("ID3D12DeviceFactory::GetFlags"),
        Slot::Missing("ID3D12DeviceFactory::GetConfigurationInterface"),
        Slot::Missing("ID3D12DeviceFactory::EnableExperimentalFeatures"),
        Slot::Missing("ID3D12DeviceFactory::CreateDevice"),
    ],
};

/// ID3D12DeviceConfiguration (工場の IUnknown も)。
pub static ID3D12DEVICECONFIGURATION: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12DeviceConfiguration",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12DeviceConfiguration::GetDesc"),
        Slot::Missing("ID3D12DeviceConfiguration::GetEnabledExperimentalFeatures"),
        Slot::Missing("ID3D12DeviceConfiguration::SerializeVersionedRootSignature"),
        Slot::Missing("ID3D12DeviceConfiguration::CreateVersionedRootSignatureDeserializer"),
    ],
};

/// 装置の IUnknown。
pub static ID3D12DEVICE_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12DeviceUnknown",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
    ],
};

/// ID3D12Device14 (と古い版の全て)。
pub static ID3D12DEVICE: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12Device",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Missing("ID3D12Device::GetPrivateData"),
        Slot::Missing("ID3D12Device::SetPrivateData"),
        Slot::Missing("ID3D12Device::SetPrivateDataInterface"),
        Slot::Missing("ID3D12Device::SetName"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetNodeCount", get_node_count)),
        Slot::Missing("ID3D12Device::CreateCommandQueue"),
        Slot::Missing("ID3D12Device::CreateCommandAllocator"),
        Slot::Missing("ID3D12Device::CreateGraphicsPipelineState"),
        Slot::Missing("ID3D12Device::CreateComputePipelineState"),
        Slot::Missing("ID3D12Device::CreateCommandList"),
        Slot::Missing("ID3D12Device::CheckFeatureSupport"),
        Slot::Missing("ID3D12Device::CreateDescriptorHeap"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetDescriptorHandleIncrementSize", get_descriptor_handle_increment_size)),
        Slot::Missing("ID3D12Device::CreateRootSignature"),
        Slot::Missing("ID3D12Device::CreateConstantBufferView"),
        Slot::Missing("ID3D12Device::CreateShaderResourceView"),
        Slot::Missing("ID3D12Device::CreateUnorderedAccessView"),
        Slot::Missing("ID3D12Device::CreateRenderTargetView"),
        Slot::Missing("ID3D12Device::CreateDepthStencilView"),
        Slot::Missing("ID3D12Device::CreateSampler"),
        Slot::Missing("ID3D12Device::CopyDescriptors"),
        Slot::Missing("ID3D12Device::CopyDescriptorsSimple"),
        Slot::Missing("ID3D12Device::GetResourceAllocationInfo"),
        Slot::Missing("ID3D12Device::GetCustomHeapProperties"),
        Slot::Missing("ID3D12Device::CreateCommittedResource"),
        Slot::Missing("ID3D12Device::CreateHeap"),
        Slot::Missing("ID3D12Device::CreatePlacedResource"),
        Slot::Missing("ID3D12Device::CreateReservedResource"),
        Slot::Missing("ID3D12Device::CreateSharedHandle"),
        Slot::Missing("ID3D12Device::OpenSharedHandle"),
        Slot::Missing("ID3D12Device::OpenSharedHandleByName"),
        Slot::Missing("ID3D12Device::MakeResident"),
        Slot::Missing("ID3D12Device::Evict"),
        Slot::Missing("ID3D12Device::CreateFence"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetDeviceRemovedReason", get_device_removed_reason)),
        Slot::Missing("ID3D12Device::GetCopyableFootprints"),
        Slot::Missing("ID3D12Device::CreateQueryHeap"),
        Slot::Missing("ID3D12Device::SetStablePowerState"),
        Slot::Missing("ID3D12Device::CreateCommandSignature"),
        Slot::Missing("ID3D12Device::GetResourceTiling"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetAdapterLuid", get_adapter_luid)),
        Slot::Missing("ID3D12Device::CreatePipelineLibrary"),
        Slot::Missing("ID3D12Device::SetEventOnMultipleFenceCompletion"),
        Slot::Missing("ID3D12Device::SetResidencyPriority"),
        Slot::Missing("ID3D12Device::CreatePipelineState"),
        Slot::Missing("ID3D12Device::OpenExistingHeapFromAddress"),
        Slot::Missing("ID3D12Device::OpenExistingHeapFromFileMapping"),
        Slot::Missing("ID3D12Device::EnqueueMakeResident"),
        Slot::Missing("ID3D12Device::CreateCommandList1"),
        Slot::Missing("ID3D12Device::CreateProtectedResourceSession"),
        Slot::Missing("ID3D12Device::CreateCommittedResource1"),
        Slot::Missing("ID3D12Device::CreateHeap1"),
        Slot::Missing("ID3D12Device::CreateReservedResource1"),
        Slot::Missing("ID3D12Device::GetResourceAllocationInfo1"),
        Slot::Missing("ID3D12Device::CreateLifetimeTracker"),
        Slot::Missing("ID3D12Device::RemoveDevice"),
        Slot::Missing("ID3D12Device::EnumerateMetaCommands"),
        Slot::Missing("ID3D12Device::EnumerateMetaCommandParameters"),
        Slot::Missing("ID3D12Device::CreateMetaCommand"),
        Slot::Missing("ID3D12Device::CreateStateObject"),
        Slot::Missing("ID3D12Device::GetRaytracingAccelerationStructurePrebuildInfo"),
        Slot::Missing("ID3D12Device::CheckDriverMatchingIdentifier"),
        Slot::Missing("ID3D12Device::SetBackgroundProcessingMode"),
        Slot::Missing("ID3D12Device::AddToStateObject"),
        Slot::Missing("ID3D12Device::CreateProtectedResourceSession1"),
        Slot::Missing("ID3D12Device::GetResourceAllocationInfo2"),
        Slot::Missing("ID3D12Device::CreateCommittedResource2"),
        Slot::Missing("ID3D12Device::CreatePlacedResource1"),
        Slot::Missing("ID3D12Device::CreateSamplerFeedbackUnorderedAccessView"),
        Slot::Missing("ID3D12Device::GetCopyableFootprints1"),
        Slot::Missing("ID3D12Device::CreateShaderCacheSession"),
        Slot::Missing("ID3D12Device::ShaderCacheControl"),
        Slot::Missing("ID3D12Device::CreateCommandQueue1"),
        Slot::Missing("ID3D12Device::CreateCommittedResource3"),
        Slot::Missing("ID3D12Device::CreatePlacedResource2"),
        Slot::Missing("ID3D12Device::CreateReservedResource2"),
        Slot::Missing("ID3D12Device::CreateSampler2"),
        Slot::Missing("ID3D12Device::GetResourceAllocationInfo3"),
        Slot::Missing("ID3D12Device::OpenExistingHeapFromAddress1"),
        Slot::Missing("ID3D12Device::CreateRootSignatureFromSubobjectInLibrary"),
    ],
};

/// ID3D12RootSignatureDeserializer。
pub static ID3D12ROOTSIGNATUREDESERIALIZER: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12RootSignatureDeserializer",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Api(api!(D3d12, "ID3D12RootSignatureDeserializer::GetRootSignatureDesc", get_root_signature_desc)),
    ],
};

/// ID3D12VersionedRootSignatureDeserializer。
pub static ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER: Interface = Interface {
    module: sake::win::api::Dll::D3d12,
    name: "ID3D12VersionedRootSignatureDeserializer",
    slots: &[
        Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", query_interface)),
        Slot::Api(api!(D3d12, "ID3D12Object::AddRef", add_ref)),
        Slot::Api(api!(D3d12, "ID3D12Object::Release", release)),
        Slot::Api(api!(D3d12, "ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion", get_root_signature_desc_at_version)),
        Slot::Api(api!(D3d12, "ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc", get_unconverted_root_signature_desc)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 12] = [
    &ID3D12DEBUG,
    &ID3D12DEBUG1,
    &ID3D12DEBUG2,
    &ID3D12TOOLS,
    &ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS,
    &ID3D12SDKCONFIGURATION,
    &ID3D12DEVICEFACTORY,
    &ID3D12DEVICECONFIGURATION,
    &ID3D12DEVICE_UNKNOWN,
    &ID3D12DEVICE,
    &ID3D12ROOTSIGNATUREDESERIALIZER,
    &ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER,
];
