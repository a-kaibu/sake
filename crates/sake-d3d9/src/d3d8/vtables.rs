//! Direct3D 8 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 8.1 SDK の d3d8.h の宣言の順で、guest/d3d8.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::bind::{get_indices, get_stream_source, get_texture, set_indices, set_stream_source, set_texture};
use super::block::{apply_state_block, begin_state_block, capture_state_block, create_state_block, delete_state_block, end_state_block};
use super::buffer::{create_index_buffer, create_vertex_buffer, index_buffer_desc, lock_buffer, unlock_buffer, vertex_buffer_desc};
use super::chain::{create_additional_swap_chain, get_back_buffer, get_chain_back_buffer, present, present_chain};
use super::clear::clear;
use super::copy::copy_rects;
use super::cursor::{get_front_buffer, set_cursor_position, set_cursor_properties, show_cursor};
use super::device::{create_device, get_creation_parameters, get_device_caps, get_direct3d, get_display_mode};
use super::factory::{check_depth_stencil_match, check_device_format, check_device_multi_sample_type, check_device_type, enum_adapter_modes, get_adapter_caps, get_adapter_count, get_adapter_display_mode, get_adapter_identifier, get_adapter_mode_count, get_adapter_monitor, register_software_device};
use super::draw::{draw_indexed_primitive, draw_indexed_primitive_up, draw_primitive, draw_primitive_up};
use super::fixed::{get_clip_plane, get_clip_status, get_current_texture_palette, get_light, get_light_enable, get_material, get_palette_entries, get_transform, get_viewport, light_enable, multiply_transform, set_clip_plane, set_clip_status, set_current_texture_palette, set_light, set_material, set_palette_entries, set_transform, set_viewport};
use super::misc::{
    delete_patch, draw_rect_patch, draw_tri_patch, get_available_texture_mem, get_gamma_ramp, get_info, get_raster_status, resource_manager_discard_bytes, set_gamma_ramp, validate_device,
};
use super::object::{add_ref, release};
use super::process::process_vertices;
use super::render::{get_render_state, get_texture_stage_state, set_render_state, set_texture_stage_state};
use super::reset::{reset, test_cooperative_level};
use super::resource::{free_private_data, get_container, get_device, get_priority, get_private_data, get_type, pre_load, query_interface, set_priority, set_private_data};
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
        Slot::Api(api!(D3d8, "IDirect3D8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3D8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3D8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3D8::RegisterSoftwareDevice", register_software_device)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterCount", get_adapter_count)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterIdentifier", get_adapter_identifier)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterModeCount", get_adapter_mode_count)),
        Slot::Api(api!(D3d8, "IDirect3D8::EnumAdapterModes", enum_adapter_modes)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterDisplayMode", get_adapter_display_mode)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceType", check_device_type)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceFormat", check_device_format)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceMultiSampleType", check_device_multi_sample_type)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDepthStencilMatch", check_depth_stencil_match)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetDeviceCaps", get_adapter_caps)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterMonitor", get_adapter_monitor)),
        Slot::Api(api!(D3d8, "IDirect3D8::CreateDevice", create_device)),
    ],
};

/// IDirect3DDevice8。
pub static IDIRECT3DDEVICE8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DDevice8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DDevice8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::TestCooperativeLevel", test_cooperative_level)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetAvailableTextureMem", get_available_texture_mem)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ResourceManagerDiscardBytes", resource_manager_discard_bytes)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDirect3D", get_direct3d)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDeviceCaps", get_device_caps)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetCreationParameters", get_creation_parameters)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCursorProperties", set_cursor_properties)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCursorPosition", set_cursor_position)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ShowCursor", show_cursor)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateAdditionalSwapChain", create_additional_swap_chain)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Reset", reset)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Present", present)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetBackBuffer", get_back_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRasterStatus", get_raster_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetGammaRamp", set_gamma_ramp)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetGammaRamp", get_gamma_ramp)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateTexture", create_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVolumeTexture", create_volume_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateCubeTexture", create_cube_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVertexBuffer", create_vertex_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateIndexBuffer", create_index_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateRenderTarget", create_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateDepthStencilSurface", create_depth_stencil_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateImageSurface", create_image_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CopyRects", copy_rects)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::UpdateTexture", update_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetFrontBuffer", get_front_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetRenderTarget", set_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRenderTarget", get_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDepthStencilSurface", get_depth_stencil_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::BeginScene", begin_scene)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::EndScene", end_scene)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Clear", clear)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTransform", set_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTransform", get_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::MultiplyTransform", multiply_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetViewport", set_viewport)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetViewport", get_viewport)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetMaterial", set_material)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetMaterial", get_material)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetLight", set_light)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetLight", get_light)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::LightEnable", light_enable)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetLightEnable", get_light_enable)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetClipPlane", set_clip_plane)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetClipPlane", get_clip_plane)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetRenderState", set_render_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRenderState", get_render_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::BeginStateBlock", begin_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::EndStateBlock", end_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ApplyStateBlock", apply_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CaptureStateBlock", capture_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeleteStateBlock", delete_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateStateBlock", create_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetClipStatus", set_clip_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetClipStatus", get_clip_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTexture", get_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTexture", set_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTextureStageState", get_texture_stage_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTextureStageState", set_texture_stage_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ValidateDevice", validate_device)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetInfo", get_info)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPaletteEntries", set_palette_entries)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPaletteEntries", get_palette_entries)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCurrentTexturePalette", set_current_texture_palette)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetCurrentTexturePalette", get_current_texture_palette)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawPrimitive", draw_primitive)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawIndexedPrimitive", draw_indexed_primitive)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawPrimitiveUP", draw_primitive_up)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawIndexedPrimitiveUP", draw_indexed_primitive_up)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ProcessVertices", process_vertices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVertexShader", create_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetVertexShader", set_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShader", get_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeleteVertexShader", delete_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetVertexShaderConstant", set_vertex_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderConstant", get_vertex_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderDeclaration", get_vertex_shader_declaration)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderFunction", get_vertex_shader_function)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetStreamSource", set_stream_source)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetStreamSource", get_stream_source)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetIndices", set_indices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetIndices", get_indices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreatePixelShader", create_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPixelShader", set_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShader", get_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeletePixelShader", delete_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPixelShaderConstant", set_pixel_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShaderConstant", get_pixel_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShaderFunction", get_pixel_shader_function)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawRectPatch", draw_rect_patch)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawTriPatch", draw_tri_patch)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeletePatch", delete_patch)),
    ],
};

/// IDirect3DSwapChain8。
pub static IDIRECT3DSWAPCHAIN8: Interface = Interface {
    module: sake::win::api::Dll::D3d8,
    name: "IDirect3DSwapChain8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::QueryInterface", query_interface)),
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
        Slot::Api(api!(D3d8, "IDirect3DTexture8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPriority", set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPriority", get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::PreLoad", pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetType", get_type)),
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
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPriority", set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPriority", get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::PreLoad", pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetType", get_type)),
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
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPriority", set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPriority", get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::PreLoad", pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetType", get_type)),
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
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPriority", set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPriority", get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::PreLoad", pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetType", get_type)),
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
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPriority", set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPriority", get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::PreLoad", pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetType", get_type)),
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
        Slot::Api(api!(D3d8, "IDirect3DSurface8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetContainer", get_container)),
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
        Slot::Api(api!(D3d8, "IDirect3DVolume8::QueryInterface", query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::AddRef", add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::Release", release)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDevice", get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetContainer", get_container)),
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
