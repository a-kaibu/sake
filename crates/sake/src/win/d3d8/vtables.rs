//! Direct3D 8 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 8.1 SDK の d3d8.h の宣言の順で、guest/d3d8.h と同じ (sake-lint の com-vtables が確かめる)。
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
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDirect3D8。
pub static IDIRECT3D8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3D8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3D8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3D8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3D8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3D8::RegisterSoftwareDevice", typed register_software_device)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterCount", typed get_adapter_count)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterIdentifier", typed get_adapter_identifier)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterModeCount", typed get_adapter_mode_count)),
        Slot::Api(api!(D3d8, "IDirect3D8::EnumAdapterModes", typed enum_adapter_modes)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterDisplayMode", typed get_adapter_display_mode)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceType", typed check_device_type)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceFormat", typed check_device_format)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDeviceMultiSampleType", typed check_device_multi_sample_type)),
        Slot::Api(api!(D3d8, "IDirect3D8::CheckDepthStencilMatch", typed check_depth_stencil_match)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetDeviceCaps", typed get_adapter_caps)),
        Slot::Api(api!(D3d8, "IDirect3D8::GetAdapterMonitor", typed get_adapter_monitor)),
        Slot::Api(api!(D3d8, "IDirect3D8::CreateDevice", typed create_device)),
    ],
};

/// IDirect3DDevice8。
pub static IDIRECT3DDEVICE8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DDevice8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DDevice8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::TestCooperativeLevel", typed test_cooperative_level)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetAvailableTextureMem", typed get_available_texture_mem)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ResourceManagerDiscardBytes", typed resource_manager_discard_bytes)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDirect3D", typed get_direct3d)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDeviceCaps", typed get_device_caps)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDisplayMode", typed get_display_mode)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetCreationParameters", typed get_creation_parameters)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCursorProperties", typed set_cursor_properties)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCursorPosition", typed set_cursor_position)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ShowCursor", typed show_cursor)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateAdditionalSwapChain", typed create_additional_swap_chain)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Reset", typed reset)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Present", typed present)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetBackBuffer", typed get_back_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRasterStatus", typed get_raster_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetGammaRamp", typed set_gamma_ramp)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetGammaRamp", typed get_gamma_ramp)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateTexture", typed create_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVolumeTexture", typed create_volume_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateCubeTexture", typed create_cube_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVertexBuffer", typed create_vertex_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateIndexBuffer", typed create_index_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateRenderTarget", typed create_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateDepthStencilSurface", typed create_depth_stencil_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateImageSurface", typed create_image_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CopyRects", typed copy_rects)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::UpdateTexture", typed update_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetFrontBuffer", typed get_front_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetRenderTarget", typed set_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRenderTarget", typed get_render_target)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetDepthStencilSurface", typed get_depth_stencil_surface)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::BeginScene", typed begin_scene)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::EndScene", typed end_scene)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::Clear", typed clear)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTransform", typed set_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTransform", typed get_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::MultiplyTransform", typed multiply_transform)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetViewport", typed set_viewport)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetViewport", typed get_viewport)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetMaterial", typed set_material)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetMaterial", typed get_material)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetLight", typed set_light)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetLight", typed get_light)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::LightEnable", typed light_enable)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetLightEnable", typed get_light_enable)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetClipPlane", typed set_clip_plane)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetClipPlane", typed get_clip_plane)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetRenderState", typed set_render_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetRenderState", typed get_render_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::BeginStateBlock", typed begin_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::EndStateBlock", typed end_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ApplyStateBlock", typed apply_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CaptureStateBlock", typed capture_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeleteStateBlock", typed delete_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateStateBlock", typed create_state_block)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetClipStatus", typed set_clip_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetClipStatus", typed get_clip_status)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTexture", typed get_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTexture", typed set_texture)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetTextureStageState", typed get_texture_stage_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetTextureStageState", typed set_texture_stage_state)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ValidateDevice", typed validate_device)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetInfo", typed get_info)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPaletteEntries", typed set_palette_entries)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPaletteEntries", typed get_palette_entries)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetCurrentTexturePalette", typed set_current_texture_palette)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetCurrentTexturePalette", typed get_current_texture_palette)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawPrimitive", typed draw_primitive)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawIndexedPrimitive", typed draw_indexed_primitive)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawPrimitiveUP", typed draw_primitive_up)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawIndexedPrimitiveUP", typed draw_indexed_primitive_up)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::ProcessVertices", typed process_vertices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreateVertexShader", typed create_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetVertexShader", typed set_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShader", typed get_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeleteVertexShader", typed delete_vertex_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetVertexShaderConstant", typed set_vertex_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderConstant", typed get_vertex_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderDeclaration", typed get_vertex_shader_declaration)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetVertexShaderFunction", typed get_vertex_shader_function)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetStreamSource", typed set_stream_source)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetStreamSource", typed get_stream_source)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetIndices", typed set_indices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetIndices", typed get_indices)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::CreatePixelShader", typed create_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPixelShader", typed set_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShader", typed get_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeletePixelShader", typed delete_pixel_shader)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::SetPixelShaderConstant", typed set_pixel_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShaderConstant", typed get_pixel_shader_constant)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::GetPixelShaderFunction", typed get_pixel_shader_function)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawRectPatch", typed draw_rect_patch)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DrawTriPatch", typed draw_tri_patch)),
        Slot::Api(api!(D3d8, "IDirect3DDevice8::DeletePatch", typed delete_patch)),
    ],
};

/// IDirect3DSwapChain8。
pub static IDIRECT3DSWAPCHAIN8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DSwapChain8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::Present", typed present_chain)),
        Slot::Api(api!(D3d8, "IDirect3DSwapChain8::GetBackBuffer", typed get_chain_back_buffer)),
    ],
};

/// IDirect3DTexture8。
pub static IDIRECT3DTEXTURE8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DTexture8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetType", typed get_type)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::SetLOD", typed set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLOD", typed get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelCount", typed get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetLevelDesc", typed get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::GetSurfaceLevel", typed get_surface_level)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::LockRect", typed lock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::UnlockRect", typed unlock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DTexture8::AddDirtyRect", typed add_dirty_rect)),
    ],
};

/// IDirect3DVolumeTexture8。
pub static IDIRECT3DVOLUMETEXTURE8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DVolumeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetType", typed get_type)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::SetLOD", typed set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLOD", typed get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelCount", typed get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetLevelDesc", typed get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::GetVolumeLevel", typed get_surface_level)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::LockBox", typed lock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::UnlockBox", typed unlock_texture)),
        Slot::Api(api!(D3d8, "IDirect3DVolumeTexture8::AddDirtyBox", typed add_dirty_rect)),
    ],
};

/// IDirect3DCubeTexture8。
pub static IDIRECT3DCUBETEXTURE8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DCubeTexture8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetType", typed get_type)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::SetLOD", typed set_lod)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLOD", typed get_lod)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelCount", typed get_level_count)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetLevelDesc", typed get_level_desc)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::GetCubeMapSurface", typed get_cube_map_surface)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::LockRect", typed lock_cube)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::UnlockRect", typed unlock_cube)),
        Slot::Api(api!(D3d8, "IDirect3DCubeTexture8::AddDirtyRect", typed add_dirty_cube)),
    ],
};

/// IDirect3DVertexBuffer8。
pub static IDIRECT3DVERTEXBUFFER8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DVertexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetType", typed get_type)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Lock", typed lock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::Unlock", typed unlock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DVertexBuffer8::GetDesc", typed vertex_buffer_desc)),
    ],
};

/// IDirect3DIndexBuffer8。
pub static IDIRECT3DINDEXBUFFER8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DIndexBuffer8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetType", typed get_type)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Lock", typed lock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::Unlock", typed unlock_buffer)),
        Slot::Api(api!(D3d8, "IDirect3DIndexBuffer8::GetDesc", typed index_buffer_desc)),
    ],
};

/// IDirect3DSurface8。
pub static IDIRECT3DSURFACE8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DSurface8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DSurface8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetContainer", typed get_container)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::GetDesc", typed get_desc)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::LockRect", typed lock_surface)),
        Slot::Api(api!(D3d8, "IDirect3DSurface8::UnlockRect", typed unlock_surface)),
    ],
};

/// IDirect3DVolume8。
pub static IDIRECT3DVOLUME8: Interface = Interface {
    module: crate::win::api::Dll::D3d8,
    name: "IDirect3DVolume8",
    slots: &[
        Slot::Api(api!(D3d8, "IDirect3DVolume8::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::AddRef", typed add_ref)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::Release", typed release)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDevice", typed get_device)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetContainer", typed get_container)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::GetDesc", typed get_volume_desc)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::LockBox", typed lock_surface)),
        Slot::Api(api!(D3d8, "IDirect3DVolume8::UnlockBox", typed unlock_surface)),
    ],
};
