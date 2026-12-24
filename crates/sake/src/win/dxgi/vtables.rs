//! DXGI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の dxgi1_2.h・dxgi1_3.h の宣言の順で、guest/dxgi.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::adapter::{enum_adapters, enum_outputs, get_adapter, get_desc, get_desc1, output_desc};
use super::object::{add_ref, drop_reference, get_owner, get_parent, query_interface};
use super::private::{get_private_data, set_private_data};
use super::swap::{chain_desc, chain_desc1, chain_full_desc, chain_window, create_swap_chain_for_hwnd, get_buffer, get_containing_output, get_frame_statistics, get_fullscreen_state, get_last_present_count, get_window_association, is_windowed_stereo_enabled, make_window_association, present, resize_buffers, resize_target, set_fullscreen_state};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDXGIFactory2。
pub static IDXGIFACTORY2: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIFactory2",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIFactory2::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGIFactory2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::GetPrivateData", typed get_private_data)),
        Slot::Missing("IDXGIFactory2::GetParent"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::EnumAdapters", typed enum_adapters)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::MakeWindowAssociation", typed make_window_association)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::GetWindowAssociation", typed get_window_association)),
        Slot::Missing("IDXGIFactory2::CreateSwapChain"),
        Slot::Missing("IDXGIFactory2::CreateSoftwareAdapter"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::EnumAdapters1", typed enum_adapters)),
        Slot::Missing("IDXGIFactory2::IsCurrent"),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::IsWindowedStereoEnabled", typed is_windowed_stereo_enabled)),
        Slot::Api(api!(Dxgi, "IDXGIFactory2::CreateSwapChainForHwnd", typed create_swap_chain_for_hwnd)),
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
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGIAdapter2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::EnumOutputs", typed enum_outputs)),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetDesc", typed get_desc)),
        Slot::Missing("IDXGIAdapter2::CheckInterfaceSupport"),
        Slot::Api(api!(Dxgi, "IDXGIAdapter2::GetDesc1", typed get_desc1)),
        Slot::Missing("IDXGIAdapter2::GetDesc2"),
    ],
};

/// IDXGIOutput。
pub static IDXGIOUTPUT: Interface = Interface {
    module: crate::win::api::Dll::Dxgi,
    name: "IDXGIOutput",
    slots: &[
        Slot::Api(api!(Dxgi, "IDXGIOutput::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGIOutput::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIOutput::GetDesc", typed output_desc)),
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
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGISwapChain3::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDevice", typed get_owner)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::Present", typed present)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetBuffer", typed get_buffer)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::SetFullscreenState", typed set_fullscreen_state)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFullscreenState", typed get_fullscreen_state)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDesc", typed chain_desc)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::ResizeBuffers", typed resize_buffers)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::ResizeTarget", typed resize_target)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetContainingOutput", typed get_containing_output)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFrameStatistics", typed get_frame_statistics)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetLastPresentCount", typed get_last_present_count)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetDesc1", typed chain_desc1)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetFullscreenDesc", typed chain_full_desc)),
        Slot::Api(api!(Dxgi, "IDXGISwapChain3::GetHwnd", typed chain_window)),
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
        Slot::Api(api!(Dxgi, "IDXGIDevice3::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGIDevice3::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIDevice3::GetAdapter", typed get_adapter)),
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
        Slot::Api(api!(Dxgi, "IDXGIResource1::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGIResource1::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGIResource1::GetDevice", typed get_owner)),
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
        Slot::Api(api!(Dxgi, "IDXGISurface2::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::AddRef", typed add_ref)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::Release", typed drop_reference)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::SetPrivateData", typed set_private_data)),
        Slot::Missing("IDXGISurface2::SetPrivateDataInterface"),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetParent", typed get_parent)),
        Slot::Api(api!(Dxgi, "IDXGISurface2::GetDevice", typed get_owner)),
        Slot::Missing("IDXGISurface2::GetDesc"),
        Slot::Missing("IDXGISurface2::Map"),
        Slot::Missing("IDXGISurface2::Unmap"),
        Slot::Missing("IDXGISurface2::GetDC"),
        Slot::Missing("IDXGISurface2::ReleaseDC"),
        Slot::Missing("IDXGISurface2::GetResource"),
    ],
};
