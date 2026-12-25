//! Direct3D 9 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 9 SDK の d3d9.h の宣言の順で、guest/d3d9.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::bind::{get_indices, get_pixel_shader, get_stream_source, get_stream_source_freq, get_texture, get_vertex_shader, set_indices, set_pixel_shader, set_stream_source, set_stream_source_freq, set_texture, set_vertex_shader};
use super::block::{apply, begin_state_block, capture, create_state_block, end_state_block};
use super::buffer::{buffer_desc, buffer_type, create_index_buffer, create_vertex_buffer, index_buffer_desc, lock_buffer, unlock_buffer};
use super::chain::{create_additional_swap_chain, get_back_buffer, get_chain_back_buffer, get_chain_device, get_chain_display_mode, get_present_parameters, get_swap_chain};
use super::clear::clear;
use super::constants::{get_pixel_shader_constant_b, get_pixel_shader_constant_f, get_pixel_shader_constant_i, get_vertex_shader_constant_b, get_vertex_shader_constant_f, get_vertex_shader_constant_i, set_pixel_shader_constant_b, set_pixel_shader_constant_f, set_pixel_shader_constant_i, set_vertex_shader_constant_b, set_vertex_shader_constant_f, set_vertex_shader_constant_i};
use super::copy::{color_fill, update_surface};
use super::object::counts::{add_ref, release};
use super::cube::{add_dirty_cube_rect, get_cube_map_surface, lock_cube, unlock_cube};
use super::volume::{add_dirty_box, create_volume_texture, get_volume_container, get_volume_desc, get_volume_level, lock_texture_box, lock_volume, unlock_texture_box, unlock_volume};
use super::declaration::{create_vertex_declaration, get_declaration, get_fvf, get_vertex_declaration, set_fvf, set_vertex_declaration};
use super::depth::{create_depth_stencil_surface, get_depth_stencil_surface, set_depth_stencil_surface};
use super::device::{create_device, get_creation_parameters, get_device_caps, get_direct3d, get_display_mode, get_number_of_swap_chains, get_render_target, set_dialog_box_mode, show_cursor};
use super::reset::{reset, test_cooperative_level};
use super::draw::{draw_primitive, draw_primitive_up};
use super::factory::{check_depth_stencil_match, check_device_format, check_device_format_conversion, check_device_multi_sample_type, check_device_type, enum_adapter_modes, get_adapter_caps, get_adapter_count, get_adapter_display_mode, get_adapter_identifier, get_adapter_mode_count, get_adapter_monitor};
use super::fixed::{get_clip_plane, get_clip_status, get_current_texture_palette, get_light, get_light_enable, get_material, get_n_patch_mode, get_palette_entries, get_scissor_rect, get_software_vertex_processing, get_transform, get_viewport, light_enable, multiply_transform, set_clip_plane, set_clip_status, set_current_texture_palette, set_light, set_material, set_n_patch_mode, set_palette_entries, set_scissor_rect, set_software_vertex_processing, set_transform, set_viewport};
use super::gamma::{get_gamma_ramp, set_gamma_ramp};
use super::indexed::{draw_indexed_primitive, draw_indexed_primitive_up};
use super::level::{generate_mip_sub_levels, get_auto_gen_filter_type, get_lod, set_auto_gen_filter_type, set_lod};
use super::numbered::{get_render_state, get_sampler_state, get_texture_stage_state, set_render_state, set_sampler_state, set_texture_stage_state};
use super::present::{get_chain_raster_status, get_raster_status, present, present_chain};
use super::query::{create_query, get_query_data, get_query_data_size, get_query_device, get_query_type, issue};
use super::rendertarget::{create_render_target, get_available_texture_mem, set_render_target};
use super::resource::{free_private_data, get_container, get_device, get_priority, get_private_data, pre_load, query_interface, set_priority, set_private_data};
use super::scene::{begin_scene, end_scene};
use super::shader::{create_pixel_shader, create_vertex_shader, get_function};
use super::stretch::stretch_rect;
use super::surface::{create_offscreen_plain_surface, get_desc, get_render_target_data, get_surface_dc, lock_surface, release_surface_dc, surface_type, unlock_surface};
use super::texture::{create_cube_texture, create_texture, get_level_count, get_level_desc, get_surface_level, lock_texture, texture_type, unlock_texture};
use super::update::{add_dirty_rect, update_texture};
use super::validator::{begin, end, instruction};
use sake::win::ole32::com::{Interface, Slot};

/// 表の一行。失われた装置の物の方法は、処理の前に [`super::reset::gate`] が答える。
macro_rules! api {
    (D3d9, $name:literal, $handler:expr) => {
        sake::win::api::Api {
            call: sake::win::api::Handler(|loans, win, env, call| match super::reset::gate(loans, win.core.process, $name, call.args)? {
                Some(answer) => Ok(sake::win::Reply::Return(answer)),
                None => sake::win::ctx::dispatch($handler, loans, (win, env), call),
            }),
            ..sake::win::api::api!(D3d9, $name, $handler)
        }
    };
}

/// IDirect3D9。
pub static IDIRECT3D9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3D9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3D9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3D9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3D9::Release", release)),
        Slot::Missing("IDirect3D9::RegisterSoftwareDevice"),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterCount", get_adapter_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterIdentifier", get_adapter_identifier)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterModeCount", get_adapter_mode_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::EnumAdapterModes", enum_adapter_modes)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterDisplayMode", get_adapter_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceType", check_device_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormat", check_device_format)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceMultiSampleType", check_device_multi_sample_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDepthStencilMatch", check_depth_stencil_match)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormatConversion", check_device_format_conversion)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetDeviceCaps", get_adapter_caps)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterMonitor", get_adapter_monitor)),
        Slot::Api(api!(D3d9, "IDirect3D9::CreateDevice", create_device)),
    ],
};

/// IDirect3DDevice9。
pub static IDIRECT3DDEVICE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DDevice9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DDevice9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::TestCooperativeLevel", test_cooperative_level)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetAvailableTextureMem", get_available_texture_mem)),
        Slot::Missing("IDirect3DDevice9::EvictManagedResources"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDirect3D", get_direct3d)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDeviceCaps", get_device_caps)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetCreationParameters", get_creation_parameters)),
        Slot::Missing("IDirect3DDevice9::SetCursorProperties"),
        Slot::Missing("IDirect3DDevice9::SetCursorPosition"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::ShowCursor", show_cursor)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateAdditionalSwapChain", create_additional_swap_chain)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSwapChain", get_swap_chain)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetNumberOfSwapChains", get_number_of_swap_chains)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Reset", reset)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Present", present)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetBackBuffer", get_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRasterStatus", get_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetDialogBoxMode", set_dialog_box_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetGammaRamp", set_gamma_ramp)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetGammaRamp", get_gamma_ramp)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateTexture", create_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVolumeTexture", create_volume_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateCubeTexture", create_cube_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexBuffer", create_vertex_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateIndexBuffer", create_index_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateRenderTarget", create_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateDepthStencilSurface", create_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::UpdateSurface", update_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::UpdateTexture", update_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTargetData", get_render_target_data)),
        Slot::Missing("IDirect3DDevice9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::StretchRect", stretch_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::ColorFill", color_fill)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateOffscreenPlainSurface", create_offscreen_plain_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderTarget", set_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTarget", get_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetDepthStencilSurface", set_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDepthStencilSurface", get_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::BeginScene", begin_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::EndScene", end_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Clear", clear)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTransform", set_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTransform", get_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::MultiplyTransform", multiply_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetViewport", set_viewport)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetViewport", get_viewport)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetMaterial", set_material)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetMaterial", get_material)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetLight", set_light)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetLight", get_light)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::LightEnable", light_enable)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetLightEnable", get_light_enable)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetClipPlane", set_clip_plane)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetClipPlane", get_clip_plane)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderState", set_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderState", get_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateStateBlock", create_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::BeginStateBlock", begin_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::EndStateBlock", end_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetClipStatus", set_clip_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetClipStatus", get_clip_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTexture", get_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTexture", set_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTextureStageState", get_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTextureStageState", set_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSamplerState", get_sampler_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetSamplerState", set_sampler_state)),
        Slot::Missing("IDirect3DDevice9::ValidateDevice"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPaletteEntries", set_palette_entries)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPaletteEntries", get_palette_entries)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetCurrentTexturePalette", set_current_texture_palette)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetCurrentTexturePalette", get_current_texture_palette)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetScissorRect", set_scissor_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetScissorRect", get_scissor_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetSoftwareVertexProcessing", set_software_vertex_processing)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSoftwareVertexProcessing", get_software_vertex_processing)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetNPatchMode", set_n_patch_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetNPatchMode", get_n_patch_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitive", draw_primitive)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawIndexedPrimitive", draw_indexed_primitive)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitiveUP", draw_primitive_up)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawIndexedPrimitiveUP", draw_indexed_primitive_up)),
        Slot::Missing("IDirect3DDevice9::ProcessVertices"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexDeclaration", create_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexDeclaration", set_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexDeclaration", get_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetFVF", set_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetFVF", get_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexShader", create_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShader", set_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShader", get_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantF", set_vertex_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantF", get_vertex_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantI", set_vertex_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantI", get_vertex_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantB", set_vertex_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantB", get_vertex_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetStreamSource", set_stream_source)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetStreamSource", get_stream_source)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetStreamSourceFreq", set_stream_source_freq)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetStreamSourceFreq", get_stream_source_freq)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetIndices", set_indices)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetIndices", get_indices)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreatePixelShader", create_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShader", set_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShader", get_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantF", set_pixel_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantF", get_pixel_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantI", set_pixel_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantI", get_pixel_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantB", set_pixel_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantB", get_pixel_shader_constant_b)),
        Slot::Missing("IDirect3DDevice9::DrawRectPatch"),
        Slot::Missing("IDirect3DDevice9::DrawTriPatch"),
        Slot::Missing("IDirect3DDevice9::DeletePatch"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateQuery", create_query)),
    ],
};

/// IDirect3DTexture9。
pub static IDIRECT3DTEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DTexture9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetType", texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetLOD", set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLOD", get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetAutoGenFilterType", set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetAutoGenFilterType", get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GenerateMipSubLevels", generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetSurfaceLevel", get_surface_level)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::LockRect", lock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::UnlockRect", unlock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddDirtyRect", add_dirty_rect)),
    ],
};

/// IDirect3DCubeTexture9。
pub static IDIRECT3DCUBETEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DCubeTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetType", texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetLOD", set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLOD", get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::SetAutoGenFilterType", set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetAutoGenFilterType", get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GenerateMipSubLevels", generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::GetCubeMapSurface", get_cube_map_surface)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::LockRect", lock_cube)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::UnlockRect", unlock_cube)),
        Slot::Api(api!(D3d9, "IDirect3DCubeTexture9::AddDirtyRect", add_dirty_cube_rect)),
    ],
};

/// IDirect3DVolumeTexture9。
pub static IDIRECT3DVOLUMETEXTURE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVolumeTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetType", texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetLOD", set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLOD", get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLevelCount", get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::SetAutoGenFilterType", set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetAutoGenFilterType", get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GenerateMipSubLevels", generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::GetVolumeLevel", get_volume_level)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::LockBox", lock_texture_box)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::UnlockBox", unlock_texture_box)),
        Slot::Api(api!(D3d9, "IDirect3DVolumeTexture9::AddDirtyBox", add_dirty_box)),
    ],
};

/// IDirect3DVolume9。
pub static IDIRECT3DVOLUME9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVolume9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVolume9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetContainer", get_volume_container)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::GetDesc", get_volume_desc)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::LockBox", lock_volume)),
        Slot::Api(api!(D3d9, "IDirect3DVolume9::UnlockBox", unlock_volume)),
    ],
};

/// IDirect3DSurface9。
pub static IDIRECT3DSURFACE9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DSurface9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSurface9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetType", surface_type)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetContainer", get_container)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDesc", get_desc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::LockRect", lock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::UnlockRect", unlock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDC", get_surface_dc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::ReleaseDC", release_surface_dc)),
    ],
};

/// IDirect3DVertexBuffer9。
pub static IDIRECT3DVERTEXBUFFER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetType", buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Lock", lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Unlock", unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDesc", buffer_desc)),
    ],
};

/// IDirect3DIndexBuffer9。
pub static IDIRECT3DINDEXBUFFER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DIndexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPrivateData", set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPrivateData", get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::FreePrivateData", free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPriority", set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPriority", get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::PreLoad", pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetType", buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Lock", lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Unlock", unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDesc", index_buffer_desc)),
    ],
};

/// IDirect3DVertexDeclaration9。
pub static IDIRECT3DVERTEXDECLARATION9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexDeclaration9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDeclaration", get_declaration)),
    ],
};

/// IDirect3DVertexShader9。
pub static IDIRECT3DVERTEXSHADER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DVertexShader9",
    slots: &[
        Slot::Missing("IDirect3DVertexShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetFunction", get_function)),
    ],
};

/// IDirect3DPixelShader9。
pub static IDIRECT3DPIXELSHADER9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DPixelShader9",
    slots: &[
        Slot::Missing("IDirect3DPixelShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetFunction", get_function)),
    ],
};

/// IDirect3DSwapChain9。
pub static IDIRECT3DSWAPCHAIN9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DSwapChain9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Present", present_chain)),
        Slot::Missing("IDirect3DSwapChain9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetBackBuffer", get_chain_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetRasterStatus", get_chain_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDisplayMode", get_chain_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDevice", get_chain_device)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetPresentParameters", get_present_parameters)),
    ],
};

/// IDirect3DStateBlock9。
pub static IDIRECT3DSTATEBLOCK9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DStateBlock9",
    slots: &[
        Slot::Missing("IDirect3DStateBlock9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Capture", capture)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Apply", apply)),
    ],
};

/// IDirect3DShaderValidator9。
pub static IDIRECT3DSHADERVALIDATOR9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DShaderValidator9",
    slots: &[
        Slot::Missing("IDirect3DShaderValidator9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Begin", begin)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Instruction", instruction)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::End", end)),
    ],
};

/// IDirect3DQuery9。
pub static IDIRECT3DQUERY9: Interface = Interface {
    module: sake::win::api::Dll::D3d9,
    name: "IDirect3DQuery9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DQuery9::QueryInterface", query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetDevice", get_query_device)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetType", get_query_type)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetDataSize", get_query_data_size)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::Issue", issue)),
        Slot::Api(api!(D3d9, "IDirect3DQuery9::GetData", get_query_data)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 16] = [
    &IDIRECT3D9,
    &IDIRECT3DDEVICE9,
    &IDIRECT3DTEXTURE9,
    &IDIRECT3DCUBETEXTURE9,
    &IDIRECT3DSURFACE9,
    &IDIRECT3DVERTEXBUFFER9,
    &IDIRECT3DINDEXBUFFER9,
    &IDIRECT3DVERTEXDECLARATION9,
    &IDIRECT3DVERTEXSHADER9,
    &IDIRECT3DPIXELSHADER9,
    &IDIRECT3DVOLUMETEXTURE9,
    &IDIRECT3DVOLUME9,
    &IDIRECT3DSWAPCHAIN9,
    &IDIRECT3DSTATEBLOCK9,
    &IDIRECT3DSHADERVALIDATOR9,
    &IDIRECT3DQUERY9,
];
