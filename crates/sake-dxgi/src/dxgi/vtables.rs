//! DXGI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の dxgi1_2.h・dxgi1_3.h の宣言の順で、guest/dxgi.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use sake_d3d11_core::object::locking::{AcquireSync, ReleaseSync};
use crate::dxgi::views::locking;
use sake_d3d11_core::object::sharing::{get_shared_handle};
use sake_d3d11_core::object::sharing::nt::CreateSharedHandle;
use crate::dxgi::views::sharing;
use sake_d3d11_core::object::presenting::{GetContainingOutput, chain_desc, chain_desc1, chain_full_desc, chain_window, get_frame_statistics, get_last_present_count};
use sake_d3d11_core::object::watching::{MakeWindowAssociation, RegisterOcclusionEvent, RegisterOcclusionWindow, RegisterStereoEvent, RegisterStereoWindow, unregister_occlusion, unregister_stereo, RegisterBudgetEvent, RegisterProtectionEvent, unregister_budget, unregister_protection};
use crate::dxgi::views::{presenting, watching};
use sake_d3d11_core::object::machine::{EnumAdapters, EnumOutputs, GetAdapter, check_interface_support, get_desc, get_desc1, get_desc2, get_display_mode_list, output_desc, EnumAdapterByGpuPreference, EnumAdapterByLuid, EnumWarpAdapter, get_desc3, query_video_memory, set_video_memory_reservation};
use crate::dxgi::views::machine;
use sake_d3d11_core::object::binding::{DescribeSurface, MapSurface, UnmapSurface};
use crate::dxgi::views::binding;
use sake_d3d11_core::object::creating::{CreateSurface};
use crate::dxgi::views::creating;
use sake_d3d11_core::object::factory::{create_software_adapter, get_window_association, is_current, is_windowed_stereo_enabled, shared_resource_adapter_luid, check_feature_support, creation_flags};
use sake_d3d11_core::object::offering::{offer_resources, query_residency, reclaim_resources};
use sake_d3d11_core::object::settings::{get_frame_latency, get_thread_priority, set_frame_latency, set_thread_priority, succeed_on_device};
use sake_d3d11_core::object::unknown::{GetOwner, GetParent};
use crate::dxgi::views::described;
use crate::dxgi::views::objects;
use crate::dxgi::views::offering;
use sake_d3d11_core::object::unknown::{AddRef, GetPrivateData, QueryInterface, Release, SetPrivateData, SetPrivateDataInterface};
use crate::dxgi::views::unknown;
use sake_d3d11_core::object::resources::{get_usage, set_eviction_priority, write_eviction_priority};
use sake_d3d11_core::object::unknown::GetSurfaceResource;
use sake_d3d11_core::object::watching::EnqueueSetEvent;
use sake_d3d11_core::object::chain::founding::{CreateSwapChain, CreateSwapChainForHwnd};
use sake_d3d11_core::object::chain::fullscreen::{GetFullscreenState, SetFullscreenState};
use sake_d3d11_core::object::chain::resizing::ResizeBuffers;
use sake_d3d11_core::object::chain::showing::{Present, ResizeTarget};
use sake_d3d11_core::object::unknown::GetSwapChainBuffer;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDXGIFactory6。
pub static IDXGIFACTORY6: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIFactory6",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIFactory6::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::EnumAdapters", narrow step(machine) EnumAdapters)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::MakeWindowAssociation", narrow step(watching) MakeWindowAssociation)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::GetWindowAssociation", narrow pure(described) get_window_association)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::CreateSwapChain", narrow step(watching) CreateSwapChain)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::CreateSoftwareAdapter", narrow pure(described) create_software_adapter)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::EnumAdapters1", narrow step(machine) EnumAdapters)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::IsCurrent", narrow pure(described) is_current)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::IsWindowedStereoEnabled", narrow pure(described) is_windowed_stereo_enabled)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::CreateSwapChainForHwnd", narrow step(watching) CreateSwapChainForHwnd)),
        Slot::Missing("IDXGIFactory6::CreateSwapChainForCoreWindow"),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::GetSharedResourceAdapterLuid", narrow pure(described) shared_resource_adapter_luid)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::RegisterStereoStatusWindow", narrow step(watching) RegisterStereoWindow)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::RegisterStereoStatusEvent", narrow step(watching) RegisterStereoEvent)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::UnregisterStereoStatus", narrow pure(watching) unregister_stereo)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::RegisterOcclusionStatusWindow", narrow step(watching) RegisterOcclusionWindow)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::RegisterOcclusionStatusEvent", narrow step(watching) RegisterOcclusionEvent)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::UnregisterOcclusionStatus", narrow pure(watching) unregister_occlusion)),
        Slot::Missing("IDXGIFactory6::CreateSwapChainForComposition"),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::GetCreationFlags", narrow pure(described) creation_flags)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::EnumAdapterByLuid", narrow step(machine) EnumAdapterByLuid)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::EnumWarpAdapter", narrow step(machine) EnumWarpAdapter)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::CheckFeatureSupport", narrow pure(described) check_feature_support)),
        Slot::Api(api!(Dxgi, "IDXGIFactory6::EnumAdapterByGpuPreference", narrow step(machine) EnumAdapterByGpuPreference)),
    ],
};

/// IDXGIAdapter4。
pub static IDXGIADAPTER4: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIAdapter4",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::EnumOutputs", narrow step(machine) EnumOutputs)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetDesc", narrow pure(machine) get_desc)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::CheckInterfaceSupport", narrow pure(machine) check_interface_support)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetDesc1", narrow pure(machine) get_desc1)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetDesc2", narrow pure(machine) get_desc2)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::RegisterHardwareContentProtectionTeardownStatusEvent", narrow step(watching) RegisterProtectionEvent)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::UnregisterHardwareContentProtectionTeardownStatus", narrow pure(watching) unregister_protection)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::QueryVideoMemoryInfo", narrow pure(machine) query_video_memory)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::SetVideoMemoryReservation", narrow pure(machine) set_video_memory_reservation)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::RegisterVideoMemoryBudgetChangeNotificationEvent", narrow step(watching) RegisterBudgetEvent)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::UnregisterVideoMemoryBudgetChangeNotification", narrow pure(watching) unregister_budget)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter4::GetDesc3", narrow pure(machine) get_desc3)),
    ],
};

/// IDXGIOutput。
pub static IDXGIOUTPUT: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIOutput",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIOutput::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetDesc", narrow pure(machine) output_desc)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetDisplayModeList", narrow pure(machine) get_display_mode_list)),
        Slot::Missing("IDXGIOutput::FindClosestMatchingMode"),
        Slot::Missing("IDXGIOutput::WaitForVBlank"),
        Slot::Missing("IDXGIOutput::TakeOwnership"),
        Slot::Missing("IDXGIOutput::ReleaseOwnership"),
        Slot::Missing("IDXGIOutput::GetGammaControlCapabilities"),
        Slot::Missing("IDXGIOutput::SetGammaControl"),
        Slot::Missing("IDXGIOutput::GetGammaControl"),
        Slot::Missing("IDXGIOutput::SetDisplaySurface"),
        Slot::Missing("IDXGIOutput::GetDisplaySurfaceData"),
        Slot::Missing("IDXGIOutput::GetFrameStatistics"),
    ],
};

/// IDXGISwapChain3。
pub static IDXGISWAPCHAIN3: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGISwapChain3",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDevice", narrow step(unknown) GetOwner)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::Present", narrow step(presenting) Present)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetBuffer", narrow step(unknown) GetSwapChainBuffer)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetFullscreenState", narrow step(watching) SetFullscreenState)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFullscreenState", narrow step(machine) GetFullscreenState)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDesc", narrow pure(machine) chain_desc)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::ResizeBuffers", narrow step(watching) ResizeBuffers)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::ResizeTarget", narrow step(watching) ResizeTarget)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetContainingOutput", narrow step(machine) GetContainingOutput)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFrameStatistics", narrow pure(machine) get_frame_statistics)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetLastPresentCount", narrow pure(machine) get_last_present_count)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDesc1", narrow pure(machine) chain_desc1)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFullscreenDesc", narrow pure(machine) chain_full_desc)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetHwnd", narrow pure(machine) chain_window)),
        Slot::Missing("IDXGISwapChain3::GetCoreWindow"),
        Slot::Missing("IDXGISwapChain3::Present1"),
        Slot::Missing("IDXGISwapChain3::IsTemporaryMonoSupported"),
        Slot::Missing("IDXGISwapChain3::GetRestrictToOutput"),
        Slot::Missing("IDXGISwapChain3::SetBackgroundColor"),
        Slot::Missing("IDXGISwapChain3::GetBackgroundColor"),
        Slot::Missing("IDXGISwapChain3::SetRotation"),
        Slot::Missing("IDXGISwapChain3::GetRotation"),
        Slot::Missing("IDXGISwapChain3::SetSourceSize"),
        Slot::Missing("IDXGISwapChain3::GetSourceSize"),
        Slot::Missing("IDXGISwapChain3::SetMaximumFrameLatency"),
        Slot::Missing("IDXGISwapChain3::GetMaximumFrameLatency"),
        Slot::Missing("IDXGISwapChain3::GetFrameLatencyWaitableObject"),
        Slot::Missing("IDXGISwapChain3::SetMatrixTransform"),
        Slot::Missing("IDXGISwapChain3::GetMatrixTransform"),
        Slot::Missing("IDXGISwapChain3::GetCurrentBackBufferIndex"),
        Slot::Missing("IDXGISwapChain3::CheckColorSpaceSupport"),
        Slot::Missing("IDXGISwapChain3::SetColorSpace1"),
        Slot::Missing("IDXGISwapChain3::ResizeBuffers1"),
    ],
};

/// IDXGIDevice3。
pub static IDXGIDEVICE3: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIDevice3",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIDevice3::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetAdapter", narrow step(machine) GetAdapter)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::CreateSurface", narrow step(creating) CreateSurface)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::QueryResourceResidency", narrow pure(offering) query_residency)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetGPUThreadPriority", narrow pure(objects) set_thread_priority)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetGPUThreadPriority", narrow pure(described) get_thread_priority)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetMaximumFrameLatency", narrow pure(objects) set_frame_latency)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetMaximumFrameLatency", narrow pure(described) get_frame_latency)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::OfferResources", narrow pure(offering) offer_resources)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::ReclaimResources", narrow pure(offering) reclaim_resources)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::EnqueueSetEvent", narrow step(watching) EnqueueSetEvent)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::Trim", narrow pure(described) succeed_on_device)),
    ],
};

/// IDXGIKeyedMutex。
pub static IDXGIKEYEDMUTEX: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIKeyedMutex",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::GetDevice", narrow step(unknown) GetOwner)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::AcquireSync", narrow step(locking) AcquireSync)),
        Slot::Api(api!(Dxgi, "IDXGIKeyedMutex::ReleaseSync", narrow step(locking) ReleaseSync)),
    ],
};

/// IDXGIResource1。
pub static IDXGIRESOURCE1: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGIResource1",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIResource1::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetDevice", narrow step(unknown) GetOwner)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetSharedHandle", narrow pure(sharing) get_shared_handle)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetUsage", narrow pure(described) get_usage)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::SetEvictionPriority", narrow pure(objects) set_eviction_priority)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetEvictionPriority", narrow pure(described) write_eviction_priority)),
        Slot::Missing("IDXGIResource1::CreateSubresourceSurface"),
        Slot::Api(api!(Dxgi, "IDXGIResource1::CreateSharedHandle", narrow step(sharing) CreateSharedHandle)),
    ],
};

/// IDXGISurface2。
pub static IDXGISURFACE2: Interface = Interface {
    module: sake::win::api::Dll::Dxgi,
    name: "IDXGISurface2",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGISurface2::QueryInterface", narrow step(unknown) QueryInterface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::AddRef", narrow step(unknown) AddRef)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::Release", narrow step(unknown) Release)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::SetPrivateData", narrow step(unknown) SetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::SetPrivateDataInterface", narrow step(unknown) SetPrivateDataInterface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetPrivateData", narrow step(unknown) GetPrivateData)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetParent", narrow step(unknown) GetParent)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetDevice", narrow step(unknown) GetOwner)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetDesc", narrow step(binding) DescribeSurface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::Map", narrow step(binding) MapSurface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::Unmap", narrow step(binding) UnmapSurface)),
        Slot::Missing("IDXGISurface2::GetDC"),
        Slot::Missing("IDXGISurface2::ReleaseDC"),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetResource", narrow step(unknown) GetSurfaceResource)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 8] = [
    &IDXGIFACTORY6,
    &IDXGIADAPTER4,
    &IDXGIOUTPUT,
    &IDXGISWAPCHAIN3,
    &IDXGIDEVICE3,
    &IDXGIRESOURCE1,
    &IDXGIKEYEDMUTEX,
    &IDXGISURFACE2,
];
