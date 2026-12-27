//! Direct3D 8 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 8.1 SDK の d3d8.h の宣言の順で、guest/d3d8.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod device;

pub use self::device::{IDIRECT3DDEVICE8};

use sake_d3d9_core::common::reclaim::Releasing;
use sake_d3d9_core::d3d8::{blocks, bound, lock, surfaces, targets};
use super::buffer::{create_index_buffer, create_vertex_buffer};
use sake_d3d9_core::d3d8::{buffer, query};
use super::chain::{create_additional_swap_chain, present, present_chain};
use super::clear::clear;
use super::copy::copy_rects;
use super::cursor::{get_front_buffer, set_cursor_position, set_cursor_properties, show_cursor};
use super::device::{create_device, queried};
use sake_d3d9_core::d3d8::held;
use super::factory::adapters;
use sake_d3d9_core::d3d8::factory;
use super::draw::{draw_indexed_primitive, draw_indexed_primitive_up, draw_primitive, draw_primitive_up};
use super::fixed::fixing;
use super::object::Kind;
use sake_d3d9_core::d3d8::fixed as calls;
use super::misc::odds;
use sake_d3d9_core::d3d8::misc;
use super::object::release;
use super::process::process_vertices;
use sake_d3d9_core::d3d8::render;
use super::reset::{reset, test_cooperative_level};
use super::resource::resourcing;
use sake_d3d9_core::d3d8::resource;
use sake_d3d9_core::d3d8::shader;
use super::surface::{create_depth_stencil_surface, create_image_surface, create_render_target};
use super::texture::{create_cube_texture, create_texture, create_volume_texture};
use super::update::update_texture;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirect3D8。
pub static IDIRECT3D8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3D8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3D8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3D8::RegisterSoftwareDevice", pure(adapters) factory::register_software_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterCount", pure(adapters) factory::get_adapter_count::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterIdentifier", pure(adapters) factory::get_adapter_identifier::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterModeCount", pure(adapters) factory::get_adapter_mode_count::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::EnumAdapterModes", pure(adapters) factory::enum_adapter_modes::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterDisplayMode", pure(adapters) factory::get_adapter_display_mode::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceType", pure(adapters) factory::check_device_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceFormat", pure(adapters) factory::check_device_format::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceMultiSampleType", pure(adapters) factory::check_device_multi_sample_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDepthStencilMatch", pure(adapters) factory::check_depth_stencil_match::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetDeviceCaps", pure(adapters) factory::get_adapter_caps::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterMonitor", pure(adapters) factory::get_adapter_monitor::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::CreateDevice", create_device)),
    ],
};

/// IDirect3DSwapChain8。
pub static IDIRECT3DSWAPCHAIN8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DSwapChain8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Present", present_chain)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::GetBackBuffer", pure(resourcing) surfaces::get_chain_back_buffer::<Kind>)),
    ],
};

/// IDirect3DTexture8。
pub static IDIRECT3DTEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetLOD", pure(resourcing) query::set_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLOD", pure(resourcing) query::get_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelCount", pure(resourcing) query::get_level_count::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelDesc", pure(resourcing) query::get_level_desc::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetSurfaceLevel", step(resourcing) surfaces::GetSurface<Kind, surfaces::ByLevel>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::LockRect", pure(resourcing) lock::lock_texture::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::UnlockRect", pure(resourcing) lock::unlock_texture::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddDirtyRect", pure(resourcing) lock::add_dirty_rect::<Kind>)),
    ],
};

/// IDirect3DVolumeTexture8。
pub static IDIRECT3DVOLUMETEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVolumeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetLOD", pure(resourcing) query::set_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLOD", pure(resourcing) query::get_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelCount", pure(resourcing) query::get_level_count::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelDesc", pure(resourcing) query::get_level_desc::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetVolumeLevel", step(resourcing) surfaces::GetSurface<Kind, surfaces::ByLevel>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::LockBox", pure(resourcing) lock::lock_texture::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::UnlockBox", pure(resourcing) lock::unlock_texture::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddDirtyBox", pure(resourcing) lock::add_dirty_rect::<Kind>)),
    ],
};

/// IDirect3DCubeTexture8。
pub static IDIRECT3DCUBETEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DCubeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetLOD", pure(resourcing) query::set_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLOD", pure(resourcing) query::get_lod::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelCount", pure(resourcing) query::get_level_count::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelDesc", pure(resourcing) query::get_level_desc::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetCubeMapSurface", step(resourcing) surfaces::GetSurface<Kind, surfaces::ByFace>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::LockRect", pure(resourcing) lock::lock_cube::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::UnlockRect", pure(resourcing) lock::unlock_cube::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddDirtyRect", pure(resourcing) lock::add_dirty_cube::<Kind>)),
    ],
};

/// IDirect3DVertexBuffer8。
pub static IDIRECT3DVERTEXBUFFER8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVertexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Lock", pure(resourcing) buffer::lock::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Unlock", pure(resourcing) buffer::unlock::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDesc", pure(resourcing) buffer::vertex_desc::<Kind>)),
    ],
};

/// IDirect3DIndexBuffer8。
pub static IDIRECT3DINDEXBUFFER8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DIndexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Lock", pure(resourcing) buffer::lock::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Unlock", pure(resourcing) buffer::unlock::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDesc", pure(resourcing) buffer::index_desc::<Kind>)),
    ],
};

/// IDirect3DSurface8。
pub static IDIRECT3DSURFACE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DSurface8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSurface8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetContainer", pure(resourcing) resource::get_container::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDesc", pure(resourcing) query::get_desc::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::LockRect", pure(resourcing) lock::lock_surface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::UnlockRect", pure(resourcing) lock::unlock_surface::<Kind>)),
    ],
};

/// IDirect3DVolume8。
pub static IDIRECT3DVOLUME8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVolume8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolume8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::AddRef", pure(resourcing) held::add_ref::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetContainer", pure(resourcing) resource::get_container::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDesc", pure(resourcing) query::get_volume_desc::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::LockBox", pure(resourcing) lock::lock_surface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::UnlockBox", pure(resourcing) lock::unlock_surface::<Kind>)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 10] = [
    &IDIRECT3D8,
    &IDIRECT3DDEVICE8,
    &IDIRECT3DSWAPCHAIN8,
    &IDIRECT3DTEXTURE8,
    &IDIRECT3DVOLUMETEXTURE8,
    &IDIRECT3DCUBETEXTURE8,
    &IDIRECT3DVERTEXBUFFER8,
    &IDIRECT3DINDEXBUFFER8,
    &IDIRECT3DSURFACE8,
    &IDIRECT3DVOLUME8,
];
