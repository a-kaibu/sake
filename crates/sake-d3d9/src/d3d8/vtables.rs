//! Direct3D 8 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 8.1 SDK の d3d8.h の宣言の順で、guest/d3d8.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod device;

pub use self::device::{IDIRECT3DDEVICE8};

use super::bind::{get_indices, get_stream_source, get_texture, set_indices, set_stream_source, set_texture};
use super::block::{apply_state_block, begin_state_block, capture_state_block, create_state_block, delete_state_block, end_state_block};
use super::buffer::{create_index_buffer, create_vertex_buffer, index_buffer_desc, lock_buffer, unlock_buffer, vertex_buffer_desc};
use super::chain::{create_additional_swap_chain, get_back_buffer, get_chain_back_buffer, present, present_chain};
use super::clear::clear;
use super::copy::copy_rects;
use super::cursor::{get_front_buffer, set_cursor_position, set_cursor_properties, show_cursor};
use super::device::{create_device, get_creation_parameters, get_device_caps, get_direct3d, get_display_mode};
use super::factory::adapters;
use sake_d3d9_core::d3d8::factory;
use super::draw::{draw_indexed_primitive, draw_indexed_primitive_up, draw_primitive, draw_primitive_up};
use super::fixed::fixing;
use super::object::Kind;
use sake_d3d9_core::d3d8::fixed as calls;
use super::misc::{
    delete_patch, draw_rect_patch, draw_tri_patch, get_available_texture_mem, get_gamma_ramp, get_info, get_raster_status, resource_manager_discard_bytes, set_gamma_ramp, validate_device,
};
use super::object::{add_ref, release};
use super::process::process_vertices;
use super::render::{get_render_state, get_texture_stage_state, set_render_state, set_texture_stage_state};
use super::reset::{reset, test_cooperative_level};
use super::resource::resourcing;
use sake_d3d9_core::d3d8::resource;
use super::shader::{create_pixel_shader, create_vertex_shader, delete_pixel_shader, delete_vertex_shader, get_pixel_shader, get_pixel_shader_constant, get_pixel_shader_function, get_vertex_shader, get_vertex_shader_constant, get_vertex_shader_declaration, get_vertex_shader_function, set_pixel_shader, set_pixel_shader_constant, set_vertex_shader, set_vertex_shader_constant};
use super::surface::{create_depth_stencil_surface, create_image_surface, create_render_target, get_desc, get_volume_desc, lock_surface, unlock_surface};
use super::targets::{begin_scene, end_scene, get_depth_stencil_surface, get_render_target, set_render_target};
use super::texture::{add_dirty_cube, add_dirty_rect, create_cube_texture, create_texture, create_volume_texture, get_cube_map_surface, get_level_count, get_level_desc, get_lod, get_surface_level, lock_cube, lock_texture, set_lod, unlock_cube, unlock_texture};
use super::update::update_texture;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirect3D8。
pub static IDIRECT3D8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3D8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3D8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3D8::AddRef", add_ref)),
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
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Present", present_chain)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::GetBackBuffer", get_chain_back_buffer)),
    ],
};

/// IDirect3DTexture8。
pub static IDIRECT3DTEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetLOD", set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLOD", get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetSurfaceLevel", get_surface_level)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::LockRect", lock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::UnlockRect", unlock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddDirtyRect", add_dirty_rect)),
    ],
};

/// IDirect3DVolumeTexture8。
pub static IDIRECT3DVOLUMETEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVolumeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetLOD", set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLOD", get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetVolumeLevel", get_surface_level)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::LockBox", lock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::UnlockBox", unlock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddDirtyBox", add_dirty_rect)),
    ],
};

/// IDirect3DCubeTexture8。
pub static IDIRECT3DCUBETEXTURE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DCubeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetLOD", set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLOD", get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetCubeMapSurface", get_cube_map_surface)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::LockRect", lock_cube)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::UnlockRect", unlock_cube)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddDirtyRect", add_dirty_cube)),
    ],
};

/// IDirect3DVertexBuffer8。
pub static IDIRECT3DVERTEXBUFFER8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVertexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Lock", lock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Unlock", unlock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDesc", vertex_buffer_desc)),
    ],
};

/// IDirect3DIndexBuffer8。
pub static IDIRECT3DINDEXBUFFER8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DIndexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPriority", pure(resourcing) resource::set_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPriority", pure(resourcing) resource::get_priority::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::PreLoad", pure(resourcing) resource::pre_load::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetType", pure(resourcing) resource::get_type::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Lock", lock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Unlock", unlock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDesc", index_buffer_desc)),
    ],
};

/// IDirect3DSurface8。
pub static IDIRECT3DSURFACE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DSurface8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSurface8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetContainer", pure(resourcing) resource::get_container::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDesc", get_desc)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::LockRect", lock_surface)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::UnlockRect", unlock_surface)),
    ],
};

/// IDirect3DVolume8。
pub static IDIRECT3DVOLUME8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DVolume8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolume8::QueryInterface", pure(resourcing) resource::query_interface::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDevice", pure(resourcing) resource::get_device::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::SetPrivateData", pure(resourcing) resource::set_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetPrivateData", pure(resourcing) resource::get_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::FreePrivateData", pure(resourcing) resource::free_private_data::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetContainer", pure(resourcing) resource::get_container::<Kind>)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDesc", get_volume_desc)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::LockBox", lock_surface)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::UnlockBox", unlock_surface)),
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
