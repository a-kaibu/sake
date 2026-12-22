//! Direct3D 9 のインターフェイスの仮想関数の表。
//!
//! 並びは DirectX 9 SDK の d3d9.h の宣言の順で、guest/d3d9.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::buffer::{buffer_desc, buffer_type, create_vertex_buffer, lock_buffer, unlock_buffer};
use super::clear::clear;
use super::declaration::{create_state_block, create_vertex_declaration};
use super::device::{create_device, get_back_buffer, get_creation_parameters, get_depth_stencil_surface, get_device_caps, get_direct3d, get_display_mode, get_number_of_swap_chains, get_render_target, get_transform, set_dialog_box_mode, set_transform, test_cooperative_level};
use super::draw::{draw_primitive, draw_primitive_up};
use super::factory::{check_depth_stencil_match, check_device_format, check_device_format_conversion, check_device_multi_sample_type, check_device_type, enum_adapter_modes, get_adapter_caps, get_adapter_count, get_adapter_display_mode, get_adapter_identifier, get_adapter_mode_count, get_adapter_monitor};
use super::object::{add_ref, release};
use super::present::{get_raster_status, present};
use super::shader::{create_pixel_shader, create_vertex_shader, get_device, get_function};
use super::state::{begin_scene, end_scene, get_fvf, get_render_state, get_sampler_state, get_stream_source, get_texture, get_texture_stage_state, set_fvf, set_render_state, set_sampler_state, set_stream_source, set_texture, set_texture_stage_state};
use super::stretch::stretch_rect;
use super::surface::{create_offscreen_plain_surface, get_desc, get_render_target_data, get_surface_dc, lock_surface, release_surface_dc, surface_type, unlock_surface};
use super::rendertarget::{create_render_target, get_available_texture_mem, get_viewport, set_render_target, set_viewport};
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
        Slot::Missing("IDirect3D9::QueryInterface"),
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
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DDevice9",
    slots: &[
        Slot::Missing("IDirect3DDevice9::QueryInterface"),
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
        Slot::Missing("IDirect3DDevice9::ShowCursor"),
        Slot::Missing("IDirect3DDevice9::CreateAdditionalSwapChain"),
        Slot::Missing("IDirect3DDevice9::GetSwapChain"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetNumberOfSwapChains", get_number_of_swap_chains)),
        Slot::Missing("IDirect3DDevice9::Reset"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Present", present)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetBackBuffer", get_back_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRasterStatus", get_raster_status)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetDialogBoxMode", set_dialog_box_mode)),
        Slot::Missing("IDirect3DDevice9::SetGammaRamp"),
        Slot::Missing("IDirect3DDevice9::GetGammaRamp"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateTexture", create_texture)),
        Slot::Missing("IDirect3DDevice9::CreateVolumeTexture"),
        Slot::Missing("IDirect3DDevice9::CreateCubeTexture"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexBuffer", create_vertex_buffer)),
        Slot::Missing("IDirect3DDevice9::CreateIndexBuffer"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateRenderTarget", create_render_target)),
        Slot::Missing("IDirect3DDevice9::CreateDepthStencilSurface"),
        Slot::Missing("IDirect3DDevice9::UpdateSurface"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::UpdateTexture", update_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTargetData", get_render_target_data)),
        Slot::Missing("IDirect3DDevice9::GetFrontBufferData"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::StretchRect", stretch_rect)),
        Slot::Missing("IDirect3DDevice9::ColorFill"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateOffscreenPlainSurface", create_offscreen_plain_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderTarget", set_render_target)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderTarget", get_render_target)),
        Slot::Missing("IDirect3DDevice9::SetDepthStencilSurface"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetDepthStencilSurface", get_depth_stencil_surface)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::BeginScene", begin_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::EndScene", end_scene)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::Clear", clear)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTransform", set_transform)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTransform", get_transform)),
        Slot::Missing("IDirect3DDevice9::MultiplyTransform"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetViewport", set_viewport)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetViewport", get_viewport)),
        Slot::Missing("IDirect3DDevice9::SetMaterial"),
        Slot::Missing("IDirect3DDevice9::GetMaterial"),
        Slot::Missing("IDirect3DDevice9::SetLight"),
        Slot::Missing("IDirect3DDevice9::GetLight"),
        Slot::Missing("IDirect3DDevice9::LightEnable"),
        Slot::Missing("IDirect3DDevice9::GetLightEnable"),
        Slot::Missing("IDirect3DDevice9::SetClipPlane"),
        Slot::Missing("IDirect3DDevice9::GetClipPlane"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetRenderState", set_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetRenderState", get_render_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateStateBlock", create_state_block)),
        Slot::Missing("IDirect3DDevice9::BeginStateBlock"),
        Slot::Missing("IDirect3DDevice9::EndStateBlock"),
        Slot::Missing("IDirect3DDevice9::SetClipStatus"),
        Slot::Missing("IDirect3DDevice9::GetClipStatus"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTexture", get_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTexture", set_texture)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetTextureStageState", get_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetTextureStageState", set_texture_stage_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetSamplerState", get_sampler_state)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetSamplerState", set_sampler_state)),
        Slot::Missing("IDirect3DDevice9::ValidateDevice"),
        Slot::Missing("IDirect3DDevice9::SetPaletteEntries"),
        Slot::Missing("IDirect3DDevice9::GetPaletteEntries"),
        Slot::Missing("IDirect3DDevice9::SetCurrentTexturePalette"),
        Slot::Missing("IDirect3DDevice9::GetCurrentTexturePalette"),
        Slot::Missing("IDirect3DDevice9::SetScissorRect"),
        Slot::Missing("IDirect3DDevice9::GetScissorRect"),
        Slot::Missing("IDirect3DDevice9::SetSoftwareVertexProcessing"),
        Slot::Missing("IDirect3DDevice9::GetSoftwareVertexProcessing"),
        Slot::Missing("IDirect3DDevice9::SetNPatchMode"),
        Slot::Missing("IDirect3DDevice9::GetNPatchMode"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitive", draw_primitive)),
        Slot::Missing("IDirect3DDevice9::DrawIndexedPrimitive"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::DrawPrimitiveUP", draw_primitive_up)),
        Slot::Missing("IDirect3DDevice9::DrawIndexedPrimitiveUP"),
        Slot::Missing("IDirect3DDevice9::ProcessVertices"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexDeclaration", create_vertex_declaration)),
        Slot::Missing("IDirect3DDevice9::SetVertexDeclaration"),
        Slot::Missing("IDirect3DDevice9::GetVertexDeclaration"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetFVF", set_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetFVF", get_fvf)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreateVertexShader", create_vertex_shader)),
        Slot::Missing("IDirect3DDevice9::SetVertexShader"),
        Slot::Missing("IDirect3DDevice9::GetVertexShader"),
        Slot::Missing("IDirect3DDevice9::SetVertexShaderConstantF"),
        Slot::Missing("IDirect3DDevice9::GetVertexShaderConstantF"),
        Slot::Missing("IDirect3DDevice9::SetVertexShaderConstantI"),
        Slot::Missing("IDirect3DDevice9::GetVertexShaderConstantI"),
        Slot::Missing("IDirect3DDevice9::SetVertexShaderConstantB"),
        Slot::Missing("IDirect3DDevice9::GetVertexShaderConstantB"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::SetStreamSource", set_stream_source)),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::GetStreamSource", get_stream_source)),
        Slot::Missing("IDirect3DDevice9::SetStreamSourceFreq"),
        Slot::Missing("IDirect3DDevice9::GetStreamSourceFreq"),
        Slot::Missing("IDirect3DDevice9::SetIndices"),
        Slot::Missing("IDirect3DDevice9::GetIndices"),
        Slot::Api(api!(D3d9, "IDirect3DDevice9::CreatePixelShader", create_pixel_shader)),
        Slot::Missing("IDirect3DDevice9::SetPixelShader"),
        Slot::Missing("IDirect3DDevice9::GetPixelShader"),
        Slot::Missing("IDirect3DDevice9::SetPixelShaderConstantF"),
        Slot::Missing("IDirect3DDevice9::GetPixelShaderConstantF"),
        Slot::Missing("IDirect3DDevice9::SetPixelShaderConstantI"),
        Slot::Missing("IDirect3DDevice9::GetPixelShaderConstantI"),
        Slot::Missing("IDirect3DDevice9::SetPixelShaderConstantB"),
        Slot::Missing("IDirect3DDevice9::GetPixelShaderConstantB"),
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
        Slot::Missing("IDirect3DTexture9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::Release", release)),
        Slot::Missing("IDirect3DTexture9::GetDevice"),
        Slot::Missing("IDirect3DTexture9::SetPrivateData"),
        Slot::Missing("IDirect3DTexture9::GetPrivateData"),
        Slot::Missing("IDirect3DTexture9::FreePrivateData"),
        Slot::Missing("IDirect3DTexture9::SetPriority"),
        Slot::Missing("IDirect3DTexture9::GetPriority"),
        Slot::Missing("IDirect3DTexture9::PreLoad"),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetType", texture_type)),
        Slot::Missing("IDirect3DTexture9::SetLOD"),
        Slot::Missing("IDirect3DTexture9::GetLOD"),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelCount", get_level_count)),
        Slot::Missing("IDirect3DTexture9::SetAutoGenFilterType"),
        Slot::Missing("IDirect3DTexture9::GetAutoGenFilterType"),
        Slot::Missing("IDirect3DTexture9::GenerateMipSubLevels"),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetLevelDesc", get_level_desc)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::GetSurfaceLevel", get_surface_level)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::LockRect", lock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::UnlockRect", unlock_texture)),
        Slot::Api(api!(D3d9, "IDirect3DTexture9::AddDirtyRect", add_dirty_rect)),
    ],
};

/// IDirect3DSurface9。
pub static IDIRECT3DSURFACE9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DSurface9",
    slots: &[
        Slot::Missing("IDirect3DSurface9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::Release", release)),
        Slot::Missing("IDirect3DSurface9::GetDevice"),
        Slot::Missing("IDirect3DSurface9::SetPrivateData"),
        Slot::Missing("IDirect3DSurface9::GetPrivateData"),
        Slot::Missing("IDirect3DSurface9::FreePrivateData"),
        Slot::Missing("IDirect3DSurface9::SetPriority"),
        Slot::Missing("IDirect3DSurface9::GetPriority"),
        Slot::Missing("IDirect3DSurface9::PreLoad"),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetType", surface_type)),
        Slot::Missing("IDirect3DSurface9::GetContainer"),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDesc", get_desc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::LockRect", lock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::UnlockRect", unlock_surface)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::GetDC", get_surface_dc)),
        Slot::Api(api!(D3d9, "IDirect3DSurface9::ReleaseDC", release_surface_dc)),
    ],
};

/// IDirect3DVertexBuffer9。
pub static IDIRECT3DVERTEXBUFFER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DVertexBuffer9",
    slots: &[
        Slot::Missing("IDirect3DVertexBuffer9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Release", release)),
        Slot::Missing("IDirect3DVertexBuffer9::GetDevice"),
        Slot::Missing("IDirect3DVertexBuffer9::SetPrivateData"),
        Slot::Missing("IDirect3DVertexBuffer9::GetPrivateData"),
        Slot::Missing("IDirect3DVertexBuffer9::FreePrivateData"),
        Slot::Missing("IDirect3DVertexBuffer9::SetPriority"),
        Slot::Missing("IDirect3DVertexBuffer9::GetPriority"),
        Slot::Missing("IDirect3DVertexBuffer9::PreLoad"),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetType", buffer_type)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Lock", lock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::Unlock", unlock_buffer)),
        Slot::Api(api!(D3d9, "IDirect3DVertexBuffer9::GetDesc", buffer_desc)),
    ],
};

/// IDirect3DVertexDeclaration9。
pub static IDIRECT3DVERTEXDECLARATION9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DVertexDeclaration9",
    slots: &[
        Slot::Missing("IDirect3DVertexDeclaration9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DVertexDeclaration9::Release", release)),
        Slot::Missing("IDirect3DVertexDeclaration9::GetDevice"),
        Slot::Missing("IDirect3DVertexDeclaration9::GetDeclaration"),
    ],
};

/// IDirect3DVertexShader9。
pub static IDIRECT3DVERTEXSHADER9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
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
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DPixelShader9",
    slots: &[
        Slot::Missing("IDirect3DPixelShader9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::Release", release)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetDevice", get_device)),
        Slot::Api(api!(D3d9, "IDirect3DPixelShader9::GetFunction", get_function)),
    ],
};

/// IDirect3DStateBlock9。
pub static IDIRECT3DSTATEBLOCK9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
    name: "IDirect3DStateBlock9",
    slots: &[
        Slot::Missing("IDirect3DStateBlock9::QueryInterface"),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::AddRef", add_ref)),
        Slot::Api(api!(D3d9, "IDirect3DStateBlock9::Release", release)),
        Slot::Missing("IDirect3DStateBlock9::GetDevice"),
        Slot::Missing("IDirect3DStateBlock9::Capture"),
        Slot::Missing("IDirect3DStateBlock9::Apply"),
    ],
};

/// IDirect3DShaderValidator9。
pub static IDIRECT3DSHADERVALIDATOR9: Interface = Interface {
    module: crate::win::api::Dll::D3d9,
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
