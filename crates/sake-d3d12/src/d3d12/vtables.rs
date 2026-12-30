//! Direct3D 12 のインターフェイスの仮想関数の表。並びは Agility SDK の d3d12.h と d3d12sdklayers.h の宣言の順。
//!
//! IUnknown の三つの方法はどのオブジェクトも同じ処理 ([`sake_d3d12_core::calls::unknown`]) で、台帳の名前は ID3D12Object を使う。実装していない方法は、
//! 呼ばれたら実装していない import として止まる。

use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

use super::views::{calls, runtime};
use sake_d3d12_core::calls::device::{get_adapter_luid, get_descriptor_handle_increment_size, get_device_removed_reason, get_node_count};
use sake_d3d12_core::calls::reader::{get_root_signature_desc, get_root_signature_desc_at_version, get_unconverted_root_signature_desc};
use sake_d3d12_core::calls::unknown::{Release, add_ref, query_interface};
use sake_d3d12_core::object::Face;

/// IUnknown の三つの方法で始まる仮想関数の表。
macro_rules! interface {
    ($(#[$doc:meta])* $id:ident = $name:literal { $($slot:expr,)* }) => {
        $(#[$doc])*
        pub static $id: Interface = Interface {
            module: sake::win::api::Dll::D3d12,
            name: $name,
            slots: &[
                Slot::Api(api!(D3d12, "ID3D12Object::QueryInterface", narrow pure(calls) query_interface)),
                Slot::Api(api!(D3d12, "ID3D12Object::AddRef", narrow pure(runtime) add_ref)),
                Slot::Api(api!(D3d12, "ID3D12Object::Release", narrow step(runtime) Release)),
                $($slot,)*
            ],
        };
    };
}

interface! {
    /// ID3D12Debug6 (と古い版の ID3D12Debug・3・4・5)。
    ID3D12DEBUG = "ID3D12Debug6" {
        Slot::Missing("ID3D12Debug6::EnableDebugLayer"),
        Slot::Missing("ID3D12Debug6::SetEnableGPUBasedValidation"),
        Slot::Missing("ID3D12Debug6::SetEnableSynchronizedCommandQueueValidation"),
        Slot::Missing("ID3D12Debug6::SetGPUBasedValidationFlags"),
        Slot::Missing("ID3D12Debug6::DisableDebugLayer"),
        Slot::Missing("ID3D12Debug6::SetEnableAutoName"),
        Slot::Missing("ID3D12Debug6::SetForceLegacyBarrierValidation"),
    }
}

interface! {
    /// ID3D12Debug1。
    ID3D12DEBUG1 = "ID3D12Debug1" {
        Slot::Missing("ID3D12Debug1::EnableDebugLayer"),
        Slot::Missing("ID3D12Debug1::SetEnableGPUBasedValidation"),
        Slot::Missing("ID3D12Debug1::SetEnableSynchronizedCommandQueueValidation"),
    }
}

interface! {
    /// ID3D12Debug2。
    ID3D12DEBUG2 = "ID3D12Debug2" {
        Slot::Missing("ID3D12Debug2::SetGPUBasedValidationFlags"),
    }
}

interface! {
    /// ID3D12Tools。
    ID3D12TOOLS = "ID3D12Tools" {
        Slot::Missing("ID3D12Tools::EnableShaderInstrumentation"),
        Slot::Missing("ID3D12Tools::ShaderInstrumentationEnabled"),
    }
}

interface! {
    /// ID3D12DeviceRemovedExtendedDataSettings2 (と古い版)。
    ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS = "ID3D12DeviceRemovedExtendedDataSettings2" {
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetAutoBreadcrumbsEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetPageFaultEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetWatsonDumpEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::SetBreadcrumbContextEnablement"),
        Slot::Missing("ID3D12DeviceRemovedExtendedDataSettings2::UseMarkersOnlyAutoBreadcrumbs"),
    }
}

interface! {
    /// ID3D12SDKConfiguration1 (と ID3D12SDKConfiguration)。
    ID3D12SDKCONFIGURATION = "ID3D12SDKConfiguration1" {
        Slot::Missing("ID3D12SDKConfiguration1::SetSDKVersion"),
        Slot::Missing("ID3D12SDKConfiguration1::CreateDeviceFactory"),
        Slot::Missing("ID3D12SDKConfiguration1::FreeUnusedSDKs"),
    }
}

interface! {
    /// ID3D12DeviceFactory。
    ID3D12DEVICEFACTORY = "ID3D12DeviceFactory" {
        Slot::Missing("ID3D12DeviceFactory::InitializeFromGlobalState"),
        Slot::Missing("ID3D12DeviceFactory::ApplyToGlobalState"),
        Slot::Missing("ID3D12DeviceFactory::SetFlags"),
        Slot::Missing("ID3D12DeviceFactory::GetFlags"),
        Slot::Missing("ID3D12DeviceFactory::GetConfigurationInterface"),
        Slot::Missing("ID3D12DeviceFactory::EnableExperimentalFeatures"),
        Slot::Missing("ID3D12DeviceFactory::CreateDevice"),
    }
}

interface! {
    /// ID3D12DeviceConfiguration (工場の IUnknown も)。
    ID3D12DEVICECONFIGURATION = "ID3D12DeviceConfiguration" {
        Slot::Missing("ID3D12DeviceConfiguration::GetDesc"),
        Slot::Missing("ID3D12DeviceConfiguration::GetEnabledExperimentalFeatures"),
        Slot::Missing("ID3D12DeviceConfiguration::SerializeVersionedRootSignature"),
        Slot::Missing("ID3D12DeviceConfiguration::CreateVersionedRootSignatureDeserializer"),
    }
}

interface! {
    /// 装置の IUnknown。
    ID3D12DEVICE_UNKNOWN = "ID3D12DeviceUnknown" {
    }
}

interface! {
    /// ID3D12Device14 (と古い版の全て)。
    ID3D12DEVICE = "ID3D12Device" {
        Slot::Missing("ID3D12Device::GetPrivateData"),
        Slot::Missing("ID3D12Device::SetPrivateData"),
        Slot::Missing("ID3D12Device::SetPrivateDataInterface"),
        Slot::Missing("ID3D12Device::SetName"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetNodeCount", narrow pure(runtime) get_node_count)),
        Slot::Missing("ID3D12Device::CreateCommandQueue"),
        Slot::Missing("ID3D12Device::CreateCommandAllocator"),
        Slot::Missing("ID3D12Device::CreateGraphicsPipelineState"),
        Slot::Missing("ID3D12Device::CreateComputePipelineState"),
        Slot::Missing("ID3D12Device::CreateCommandList"),
        Slot::Missing("ID3D12Device::CheckFeatureSupport"),
        Slot::Missing("ID3D12Device::CreateDescriptorHeap"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetDescriptorHandleIncrementSize", narrow pure(runtime) get_descriptor_handle_increment_size)),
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
        Slot::Api(api!(D3d12, "ID3D12Device::GetDeviceRemovedReason", narrow pure(runtime) get_device_removed_reason)),
        Slot::Missing("ID3D12Device::GetCopyableFootprints"),
        Slot::Missing("ID3D12Device::CreateQueryHeap"),
        Slot::Missing("ID3D12Device::SetStablePowerState"),
        Slot::Missing("ID3D12Device::CreateCommandSignature"),
        Slot::Missing("ID3D12Device::GetResourceTiling"),
        Slot::Api(api!(D3d12, "ID3D12Device::GetAdapterLuid", narrow pure(calls) get_adapter_luid)),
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
    }
}

interface! {
    /// ID3D12RootSignatureDeserializer。
    ID3D12ROOTSIGNATUREDESERIALIZER = "ID3D12RootSignatureDeserializer" {
        Slot::Api(api!(D3d12, "ID3D12RootSignatureDeserializer::GetRootSignatureDesc", narrow pure(runtime) get_root_signature_desc)),
    }
}

interface! {
    /// ID3D12VersionedRootSignatureDeserializer。
    ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER = "ID3D12VersionedRootSignatureDeserializer" {
        Slot::Api(api!(D3d12, "ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion", narrow pure(calls) get_root_signature_desc_at_version)),
        Slot::Api(api!(D3d12, "ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc", narrow pure(runtime) get_unconverted_root_signature_desc)),
    }
}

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

/// ポインタ `face` の仮想関数の表。
pub(super) const fn interface_of(face: Face) -> &'static Interface {
    match face {
        Face::Debug => &ID3D12DEBUG,
        Face::Debug1 => &ID3D12DEBUG1,
        Face::Debug2 => &ID3D12DEBUG2,
        Face::Tools => &ID3D12TOOLS,
        Face::Removed => &ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS,
        Face::Sdk => &ID3D12SDKCONFIGURATION,
        Face::Factory => &ID3D12DEVICEFACTORY,
        Face::Configuration => &ID3D12DEVICECONFIGURATION,
        Face::DeviceUnknown => &ID3D12DEVICE_UNKNOWN,
        Face::Device => &ID3D12DEVICE,
        Face::Reader => &ID3D12ROOTSIGNATUREDESERIALIZER,
        Face::VersionedReader => &ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER,
    }
}
