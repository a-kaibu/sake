//! DXGI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の dxgi1_2.h・dxgi1_3.h の宣言の順で、guest/dxgi.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::adapter::{enum_adapters, enum_outputs, get_adapter, get_desc, get_desc1, output_desc};
use super::object::{add_ref, drop_reference, get_parent, query_interface};
use super::private::{get_private_data, set_private_data};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDXGIFactory2。
pub static IDXGIFACTORY2: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIFactory2",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIFactory2::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGIFactory2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::GetPrivateData", get_private_data)),
        Slot::Missing("IDXGIFactory2::GetParent"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::EnumAdapters", enum_adapters)),
        Slot::Missing("IDXGIFactory2::MakeWindowAssociation"),
        Slot::Missing("IDXGIFactory2::GetWindowAssociation"),
        Slot::Missing("IDXGIFactory2::CreateSwapChain"),
        Slot::Missing("IDXGIFactory2::CreateSoftwareAdapter"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::EnumAdapters1", enum_adapters)),
        Slot::Missing("IDXGIFactory2::IsCurrent"),
        Slot::Missing("IDXGIFactory2::IsWindowedStereoEnabled"),
        Slot::Missing("IDXGIFactory2::CreateSwapChainForHwnd"),
        Slot::Missing("IDXGIFactory2::CreateSwapChainForCoreWindow"),
        Slot::Missing("IDXGIFactory2::GetSharedResourceAdapterLuid"),
        Slot::Missing("IDXGIFactory2::RegisterStereoStatusWindow"),
        Slot::Missing("IDXGIFactory2::RegisterStereoStatusEvent"),
        Slot::Missing("IDXGIFactory2::UnregisterStereoStatus"),
        Slot::Missing("IDXGIFactory2::RegisterOcclusionStatusWindow"),
        Slot::Missing("IDXGIFactory2::RegisterOcclusionStatusEvent"),
        Slot::Missing("IDXGIFactory2::UnregisterOcclusionStatus"),
        Slot::Missing("IDXGIFactory2::CreateSwapChainForComposition"),
    ],
};

/// IDXGIAdapter2。
pub static IDXGIADAPTER2: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIAdapter2",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGIAdapter2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetParent", get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::EnumOutputs", enum_outputs)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetDesc", get_desc)),
        Slot::Missing("IDXGIAdapter2::CheckInterfaceSupport"),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetDesc1", get_desc1)),
        Slot::Missing("IDXGIAdapter2::GetDesc2"),
    ],
};

/// IDXGIOutput。
pub static IDXGIOUTPUT: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIOutput",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIOutput::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGIOutput::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetParent", get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetDesc", output_desc)),
        Slot::Missing("IDXGIOutput::GetDisplayModeList"),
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
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGISwapChain3",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGISwapChain3::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetParent", get_parent)),
        Slot::Missing("IDXGISwapChain3::GetDevice"),
        Slot::Missing("IDXGISwapChain3::Present"),
        Slot::Missing("IDXGISwapChain3::GetBuffer"),
        Slot::Missing("IDXGISwapChain3::SetFullscreenState"),
        Slot::Missing("IDXGISwapChain3::GetFullscreenState"),
        Slot::Missing("IDXGISwapChain3::GetDesc"),
        Slot::Missing("IDXGISwapChain3::ResizeBuffers"),
        Slot::Missing("IDXGISwapChain3::ResizeTarget"),
        Slot::Missing("IDXGISwapChain3::GetContainingOutput"),
        Slot::Missing("IDXGISwapChain3::GetFrameStatistics"),
        Slot::Missing("IDXGISwapChain3::GetLastPresentCount"),
        Slot::Missing("IDXGISwapChain3::GetDesc1"),
        Slot::Missing("IDXGISwapChain3::GetFullscreenDesc"),
        Slot::Missing("IDXGISwapChain3::GetHwnd"),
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
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIDevice3",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIDevice3::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGIDevice3::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetParent", get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetAdapter", get_adapter)),
        Slot::Missing("IDXGIDevice3::CreateSurface"),
        Slot::Missing("IDXGIDevice3::QueryResourceResidency"),
        Slot::Missing("IDXGIDevice3::SetGPUThreadPriority"),
        Slot::Missing("IDXGIDevice3::GetGPUThreadPriority"),
        Slot::Missing("IDXGIDevice3::SetMaximumFrameLatency"),
        Slot::Missing("IDXGIDevice3::GetMaximumFrameLatency"),
        Slot::Missing("IDXGIDevice3::OfferResources"),
        Slot::Missing("IDXGIDevice3::ReclaimResources"),
        Slot::Missing("IDXGIDevice3::EnqueueSetEvent"),
        Slot::Missing("IDXGIDevice3::Trim"),
    ],
};

/// IDXGIResource1。
pub static IDXGIRESOURCE1: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIResource1",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIResource1::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGIResource1::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetParent", get_parent)),
        Slot::Missing("IDXGIResource1::GetDevice"),
        Slot::Missing("IDXGIResource1::GetSharedHandle"),
        Slot::Missing("IDXGIResource1::GetUsage"),
        Slot::Missing("IDXGIResource1::SetEvictionPriority"),
        Slot::Missing("IDXGIResource1::GetEvictionPriority"),
        Slot::Missing("IDXGIResource1::CreateSubresourceSurface"),
        Slot::Missing("IDXGIResource1::CreateSharedHandle"),
    ],
};

/// IDXGISurface2。
pub static IDXGISURFACE2: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGISurface2",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGISurface2::QueryInterface", query_interface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::AddRef", add_ref)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::Release", drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::SetPrivateData", set_private_data)),
        Slot::Missing("IDXGISurface2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetPrivateData", get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetParent", get_parent)),
        Slot::Missing("IDXGISurface2::GetDevice"),
        Slot::Missing("IDXGISurface2::GetDesc"),
        Slot::Missing("IDXGISurface2::Map"),
        Slot::Missing("IDXGISurface2::Unmap"),
        Slot::Missing("IDXGISurface2::GetDC"),
        Slot::Missing("IDXGISurface2::ReleaseDC"),
        Slot::Missing("IDXGISurface2::GetResource"),
    ],
};
