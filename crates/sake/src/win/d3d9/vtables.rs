//! Direct3D 9 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 9 SDK の d3d9.h の宣言の順で、guest/d3d9.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::bind::{get_indices, get_pixel_shader, get_stream_source, get_stream_source_freq, get_texture, get_vertex_shader, set_indices, set_pixel_shader, set_stream_source, set_stream_source_freq, set_texture, set_vertex_shader};
use super::block::{apply, begin_state_block, capture, create_state_block, end_state_block};
use super::buffer::{buffer_desc, buffer_type, create_index_buffer, create_vertex_buffer, index_buffer_desc, lock_buffer, unlock_buffer};
use super::chain::{create_additional_swap_chain, get_back_buffer, get_chain_back_buffer, get_chain_device, get_chain_display_mode, get_present_parameters, get_swap_chain};
use super::clear::clear;
use super::constants::{get_pixel_shader_constant_b, get_pixel_shader_constant_f, get_pixel_shader_constant_i, get_vertex_shader_constant_b, get_vertex_shader_constant_f, get_vertex_shader_constant_i, set_pixel_shader_constant_b, set_pixel_shader_constant_f, set_pixel_shader_constant_i, set_vertex_shader_constant_b, set_vertex_shader_constant_f, set_vertex_shader_constant_i};
use super::copy::{color_fill, update_surface};
use super::object::counts::{add_ref, release};
use super::declaration::{create_vertex_declaration, get_declaration, get_fvf, get_vertex_declaration, set_fvf, set_vertex_declaration};
use super::depth::{create_depth_stencil_surface, get_depth_stencil_surface, set_depth_stencil_surface};
use super::device::{create_device, get_creation_parameters, get_device_caps, get_direct3d, get_display_mode, get_number_of_swap_chains, get_render_target, set_dialog_box_mode, show_cursor, test_cooperative_level};
use super::draw::{draw_primitive, draw_primitive_up};
use super::factory::{check_depth_stencil_match, check_device_format, check_device_format_conversion, check_device_multi_sample_type, check_device_type, enum_adapter_modes, get_adapter_caps, get_adapter_count, get_adapter_display_mode, get_adapter_identifier, get_adapter_mode_count, get_adapter_monitor};
use super::fixed::{get_clip_plane, get_clip_status, get_current_texture_palette, get_light, get_light_enable, get_material, get_n_patch_mode, get_palette_entries, get_scissor_rect, get_software_vertex_processing, get_transform, get_viewport, light_enable, multiply_transform, set_clip_plane, set_clip_status, set_current_texture_palette, set_light, set_material, set_n_patch_mode, set_palette_entries, set_scissor_rect, set_software_vertex_processing, set_transform, set_viewport};
use super::gamma::{get_gamma_ramp, set_gamma_ramp};
use super::indexed::{draw_indexed_primitive, draw_indexed_primitive_up};
use super::level::{generate_mip_sub_levels, get_auto_gen_filter_type, get_lod, set_auto_gen_filter_type, set_lod};
use super::numbered::{get_render_state, get_sampler_state, get_texture_stage_state, set_render_state, set_sampler_state, set_texture_stage_state};
use super::present::{get_chain_raster_status, get_raster_status, present, present_chain};
use super::rendertarget::{create_render_target, get_available_texture_mem, set_render_target};
use super::resource::{free_private_data, get_container, get_device, get_priority, get_private_data, pre_load, query_interface, set_priority, set_private_data};
use super::scene::{begin_scene, end_scene};
use super::shader::{create_pixel_shader, create_vertex_shader, get_function};
use super::stretch::stretch_rect;
use super::surface::{create_offscreen_plain_surface, get_desc, get_render_target_data, get_surface_dc, lock_surface, release_surface_dc, surface_type, unlock_surface};
use super::texture::{create_texture, get_level_count, get_level_desc, get_surface_level, lock_texture, texture_type, unlock_texture};
use super::update::{add_dirty_rect, update_texture};
use super::validator::{begin, end, instruction};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDirect3D9。
pub static IDIRECT3D9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3D9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3D9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3D9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3D9::Release", typed release)),
        Slot::Missing("IDirect3D9::RegisterSoftwareDevice"),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterCount", typed get_adapter_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterIdentifier", typed get_adapter_identifier)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterModeCount", typed get_adapter_mode_count)),
        Slot::Api(api!(D3d9, "IDirect3D9::EnumAdapterModes", typed enum_adapter_modes)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterDisplayMode", typed get_adapter_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceType", typed check_device_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormat", typed check_device_format)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceMultiSampleType", typed check_device_multi_sample_type)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDepthStencilMatch", typed check_depth_stencil_match)),
        Slot::Api(api!(D3d9, "IDirect3D9::CheckDeviceFormatConversion", typed check_device_format_conversion)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetDeviceCaps", typed get_adapter_caps)),
        Slot::Api(api!(D3d9, "IDirect3D9::GetAdapterMonitor", typed get_adapter_monitor)),
        Slot::Api(api!(D3d9, "IDirect3D9::CreateDevice", typed create_device)),
    ],
};

/// IDirect3DDevice9。
pub static IDIRECT3DDEVICE9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DDevice9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DDevice9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::TestCooperativeLevel", typed test_cooperative_level)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetAvailableTextureMem", typed get_available_texture_mem)),
        Slot::Missing("IDirect3DDevice9::EvictManagedResources"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDirect3D", typed get_direct3d)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDeviceCaps", typed get_device_caps)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDisplayMode", typed get_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetCreationParameters", typed get_creation_parameters)),
        Slot::Missing("IDirect3DDevice9::SetCursorProperties"),
        Slot::Missing("IDirect3DDevice9::SetCursorPosition"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::ShowCursor", typed show_cursor)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateAdditionalSwapChain", typed create_additional_swap_chain)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSwapChain", typed get_swap_chain)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetNumberOfSwapChains", typed get_number_of_swap_chains)),
        Slot::Missing("IDirect3DDevice9::Reset"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Present", typed present)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetBackBuffer", typed get_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRasterStatus", typed get_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetDialogBoxMode", typed set_dialog_box_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetGammaRamp", typed set_gamma_ramp)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetGammaRamp", typed get_gamma_ramp)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateTexture", typed create_texture)),
        Slot::Missing("IDirect3DDevice9::CreateVolumeTexture"),
        Slot::Missing("IDirect3DDevice9::CreateCubeTexture"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexBuffer", typed create_vertex_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateIndexBuffer", typed create_index_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateRenderTarget", typed create_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateDepthStencilSurface", typed create_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::UpdateSurface", typed update_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::UpdateTexture", typed update_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTargetData", typed get_render_target_data)),
        Slot::Missing("IDirect3DDevice9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::StretchRect", typed stretch_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::ColorFill", typed color_fill)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateOffscreenPlainSurface", typed create_offscreen_plain_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderTarget", typed set_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTarget", typed get_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetDepthStencilSurface", typed set_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDepthStencilSurface", typed get_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::BeginScene", typed begin_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::EndScene", typed end_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Clear", typed clear)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTransform", typed set_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTransform", typed get_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::MultiplyTransform", typed multiply_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetViewport", typed set_viewport)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetViewport", typed get_viewport)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetMaterial", typed set_material)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetMaterial", typed get_material)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetLight", typed set_light)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetLight", typed get_light)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::LightEnable", typed light_enable)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetLightEnable", typed get_light_enable)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetClipPlane", typed set_clip_plane)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetClipPlane", typed get_clip_plane)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderState", typed set_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderState", typed get_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateStateBlock", typed create_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::BeginStateBlock", typed begin_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::EndStateBlock", typed end_state_block)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetClipStatus", typed set_clip_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetClipStatus", typed get_clip_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTexture", typed get_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTexture", typed set_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTextureStageState", typed get_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTextureStageState", typed set_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSamplerState", typed get_sampler_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetSamplerState", typed set_sampler_state)),
        Slot::Missing("IDirect3DDevice9::ValidateDevice"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPaletteEntries", typed set_palette_entries)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPaletteEntries", typed get_palette_entries)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetCurrentTexturePalette", typed set_current_texture_palette)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetCurrentTexturePalette", typed get_current_texture_palette)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetScissorRect", typed set_scissor_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetScissorRect", typed get_scissor_rect)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetSoftwareVertexProcessing", typed set_software_vertex_processing)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSoftwareVertexProcessing", typed get_software_vertex_processing)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetNPatchMode", typed set_n_patch_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetNPatchMode", typed get_n_patch_mode)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitive", typed draw_primitive)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawIndexedPrimitive", typed draw_indexed_primitive)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitiveUP", typed draw_primitive_up)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawIndexedPrimitiveUP", typed draw_indexed_primitive_up)),
        Slot::Missing("IDirect3DDevice9::ProcessVertices"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexDeclaration", typed create_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexDeclaration", typed set_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexDeclaration", typed get_vertex_declaration)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetFVF", typed set_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetFVF", typed get_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexShader", typed create_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShader", typed set_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShader", typed get_vertex_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantF", typed set_vertex_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantF", typed get_vertex_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantI", typed set_vertex_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantI", typed get_vertex_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetVertexShaderConstantB", typed set_vertex_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetVertexShaderConstantB", typed get_vertex_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetStreamSource", typed set_stream_source)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetStreamSource", typed get_stream_source)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetStreamSourceFreq", typed set_stream_source_freq)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetStreamSourceFreq", typed get_stream_source_freq)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetIndices", typed set_indices)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetIndices", typed get_indices)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreatePixelShader", typed create_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShader", typed set_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShader", typed get_pixel_shader)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantF", typed set_pixel_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantF", typed get_pixel_shader_constant_f)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantI", typed set_pixel_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantI", typed get_pixel_shader_constant_i)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetPixelShaderConstantB", typed set_pixel_shader_constant_b)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetPixelShaderConstantB", typed get_pixel_shader_constant_b)),
        Slot::Missing("IDirect3DDevice9::DrawRectPatch"),
        Slot::Missing("IDirect3DDevice9::DrawTriPatch"),
        Slot::Missing("IDirect3DDevice9::DeletePatch"),
        Slot::Missing("IDirect3DDevice9::CreateQuery"),
    ],
};

/// IDirect3DTexture9。
pub static IDIRECT3DTEXTURE9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DTexture9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DTexture9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetType", typed texture_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetLOD", typed set_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLOD", typed get_lod)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelCount", typed get_level_count)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::SetAutoGenFilterType", typed set_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetAutoGenFilterType", typed get_auto_gen_filter_type)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GenerateMipSubLevels", typed generate_mip_sub_levels)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelDesc", typed get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetSurfaceLevel", typed get_surface_level)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::LockRect", typed lock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::UnlockRect", typed unlock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddDirtyRect", typed add_dirty_rect)),
    ],
};

/// IDirect3DSurface9。
pub static IDIRECT3DSURFACE9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DSurface9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSurface9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetType", typed surface_type)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetContainer", typed get_container)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDesc", typed get_desc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::LockRect", typed lock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::UnlockRect", typed unlock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDC", typed get_surface_dc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::ReleaseDC", typed release_surface_dc)),
    ],
};

/// IDirect3DVertexBuffer9。
pub static IDIRECT3DVERTEXBUFFER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DVertexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetType", typed buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Lock", typed lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Unlock", typed unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDesc", typed buffer_desc)),
    ],
};

/// IDirect3DIndexBuffer9。
pub static IDIRECT3DINDEXBUFFER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DIndexBuffer9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPrivateData", typed set_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPrivateData", typed get_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::FreePrivateData", typed free_private_data)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::SetPriority", typed set_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetPriority", typed get_priority)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::PreLoad", typed pre_load)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetType", typed buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Lock", typed lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::Unlock", typed unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DIndexBuffer9::GetDesc", typed index_buffer_desc)),
    ],
};

/// IDirect3DVertexDeclaration9。
pub static IDIRECT3DVERTEXDECLARATION9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DVertexDeclaration9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::GetDeclaration", typed get_declaration)),
    ],
};

/// IDirect3DVertexShader9。
pub static IDIRECT3DVERTEXSHADER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DVertexShader9",
    slots: &[
        Slot::Missing("IDirect3DVertexShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DVertexShader9::GetFunction", typed get_function)),
    ],
};

/// IDirect3DPixelShader9。
pub static IDIRECT3DPIXELSHADER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DPixelShader9",
    slots: &[
        Slot::Missing("IDirect3DPixelShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetFunction", typed get_function)),
    ],
};

/// IDirect3DSwapChain9。
pub static IDIRECT3DSWAPCHAIN9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DSwapChain9",
    slots: &[
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::Present", typed present_chain)),
        Slot::Missing("IDirect3DSwapChain9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetBackBuffer", typed get_chain_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetRasterStatus", typed get_chain_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDisplayMode", typed get_chain_display_mode)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetDevice", typed get_chain_device)),
        Slot::Api(api!(D3d9, "IDirect3DSwapChain9::GetPresentParameters", typed get_present_parameters)),
    ],
};

/// IDirect3DStateBlock9。
pub static IDIRECT3DSTATEBLOCK9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DStateBlock9",
    slots: &[
        Slot::Missing("IDirect3DStateBlock9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::GetDevice", typed get_device)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Capture", typed capture)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Apply", typed apply)),
    ],
};

/// IDirect3DShaderValidator9。
pub static IDIRECT3DSHADERVALIDATOR9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DShaderValidator9",
    slots: &[
        Slot::Missing("IDirect3DShaderValidator9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::AddRef", typed add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Release", typed release)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Begin", typed begin)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::Instruction", typed instruction)),
        Slot::Api(api!(D3d9, "IDirect3DShaderValidator9::End", typed end)),
    ],
};
