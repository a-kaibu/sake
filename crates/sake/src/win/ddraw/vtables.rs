//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の ddraw.h の宣言の順で、guest/ddraw.h と同じ (sake-lint の com-vtables が
//! 確かめる)。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::api::{query_interface, add_ref, release, create_clipper, create_palette, create_surface, set_cooperative_level, restore_all_surfaces, test_cooperative_level};
use super::query::{compact, duplicate_surface, enum_display_modes, enum_surfaces, evaluate_mode, flip_to_gdi_surface, get_available_vid_mem, get_caps as get_dd_caps, get_device_identifier, get_display_mode, get_four_cc_codes, get_gdi_surface, get_monitor_frequency, get_scan_line, get_surface_from_dc, get_vertical_blank_status, initialize_dd, restore_display_mode, set_display_mode, start_mode_test};
use super::d3d::{begin_scene, clear, compute_sphere_visibility, apply_state_block, begin_state_block, capture_state_block, create_state_block, delete_state_block, end_state_block, create_device, create_vertex_buffer, draw_primitive, draw_primitive_vb, draw_indexed_primitive_vb, end_scene, enum_devices, enum_texture_formats, enum_zbuffer_formats, evict_managed_textures, get_device_caps, get_direct3d, get_render_state, get_render_target, get_transform, get_viewport, optimize, pre_load, set_render_state, set_render_target, set_transform, set_viewport, validate_device, get_info, load, draw_indexed_primitive, draw_primitive_strided, draw_indexed_primitive_strided, multiply_transform, vb_lock, vb_unlock, vb_get_desc, process_vertices, process_vertices_strided, set_material, get_material, set_light, get_light, light_enable, get_light_enable, set_clip_status, get_clip_status, set_clip_plane, get_clip_plane};
use super::tex::{get_texture, get_texture_stage_state, set_texture, set_texture_stage_state};
use super::surface::{add_overlay_dirty_rect, blt_batch, enum_overlay_z_orders, get_overlay_position, initialize_surface, set_overlay_position, set_surface_desc, update_overlay, update_overlay_display, update_overlay_z_order, add_attached_surface, blt, blt_fast, change_uniqueness_value, delete_attached_surface, enum_attached_surfaces, flip, free_private_data, get_attached_surface, get_blt_status, get_caps, get_clip_list, get_clipper, get_color_key, get_dc, get_dd_interface, get_entries, get_flip_status, get_hwnd, get_lod, get_palette, get_pixel_format, get_priority, get_private_data, get_surface_desc, get_uniqueness_value, is_lost, lock, page_lock, page_unlock, query_interface_surface, release_dc, restore, set_clip_list, set_clipper, set_color_key, set_entries, set_hwnd, set_lod, set_palette, set_priority, set_private_data, surface_get_caps, unlock, wait_for_vertical_blank};
use crate::win::api::{Api, api};
use crate::win::com::{Interface, Slot};

/// IDirectDraw7。
pub static IDIRECTDRAW7: Interface = Interface {
    module: "ddraw",
    name: "IDirectDraw7",
    slots: &[
        Slot::Api(api!("ddraw", "IDirectDraw7::QueryInterface", query_interface, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::Compact", compact, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreateClipper", create_clipper, 4)),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreatePalette", create_palette, 5)),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreateSurface", create_surface, 4)),
        Slot::Api(api!("ddraw", "IDirectDraw7::DuplicateSurface", duplicate_surface, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::EnumDisplayModes", enum_display_modes, 5)),
        Slot::Api(api!("ddraw", "IDirectDraw7::EnumSurfaces", enum_surfaces, 5)),
        Slot::Api(api!("ddraw", "IDirectDraw7::FlipToGDISurface", flip_to_gdi_surface, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetCaps", get_dd_caps, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetDisplayMode", get_display_mode, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetFourCCCodes", get_four_cc_codes, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetGDISurface", get_gdi_surface, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetMonitorFrequency", get_monitor_frequency, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetScanLine", get_scan_line, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetVerticalBlankStatus", get_vertical_blank_status, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::Initialize", initialize_dd, 2)),
        Slot::Api(api!("ddraw", "IDirectDraw7::RestoreDisplayMode", restore_display_mode, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::SetCooperativeLevel", set_cooperative_level, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::SetDisplayMode", set_display_mode, 6)),
        Slot::Api(api!("ddraw", "IDirectDraw7::WaitForVerticalBlank", wait_for_vertical_blank, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetAvailableVidMem", get_available_vid_mem, 4)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetSurfaceFromDC", get_surface_from_dc, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::RestoreAllSurfaces", restore_all_surfaces, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::TestCooperativeLevel", test_cooperative_level, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::GetDeviceIdentifier", get_device_identifier, 3)),
        Slot::Api(api!("ddraw", "IDirectDraw7::StartModeTest", start_mode_test, 4)),
        Slot::Api(api!("ddraw", "IDirectDraw7::EvaluateMode", evaluate_mode, 3)),
    ],
};

/// IDirect3D7。DirectDraw7 のオブジェクトに QueryInterface で得る Direct3D 7 のインターフェイス。
pub static IDIRECT3D7: Interface = Interface {
    module: "ddraw",
    name: "IDirect3D7",
    slots: &[
        Slot::Api(api!("ddraw", "IDirect3D7::QueryInterface", query_interface, 3)),
        Slot::Api(api!("ddraw", "IDirect3D7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirect3D7::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirect3D7::EnumDevices", enum_devices, 3)),
        Slot::Api(api!("ddraw", "IDirect3D7::CreateDevice", create_device, 4)),
        Slot::Api(api!("ddraw", "IDirect3D7::CreateVertexBuffer", create_vertex_buffer, 4)),
        Slot::Api(api!("ddraw", "IDirect3D7::EnumZBufferFormats", enum_zbuffer_formats, 4)),
        Slot::Api(api!("ddraw", "IDirect3D7::EvictManagedTextures", evict_managed_textures, 1)),
    ],
};

/// IDirect3DDevice7。CreateDevice で作る Direct3D 7 の描画の装置。
pub static IDIRECT3DDEVICE7: Interface = Interface {
    module: "ddraw",
    name: "IDirect3DDevice7",
    slots: &[
        Slot::Api(api!("ddraw", "IDirect3DDevice7::QueryInterface", query_interface, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetCaps", get_device_caps, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::EnumTextureFormats", enum_texture_formats, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::BeginScene", begin_scene, 1)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::EndScene", end_scene, 1)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetDirect3D", get_direct3d, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetRenderTarget", set_render_target, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetRenderTarget", get_render_target, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::Clear", clear, 7)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetTransform", set_transform, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetTransform", get_transform, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetViewport", set_viewport, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::MultiplyTransform", multiply_transform, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetViewport", get_viewport, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetMaterial", set_material, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetMaterial", get_material, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetLight", set_light, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetLight", get_light, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetRenderState", set_render_state, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetRenderState", get_render_state, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::BeginStateBlock", begin_state_block, 1)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::EndStateBlock", end_state_block, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::PreLoad", pre_load, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawPrimitive", draw_primitive, 6)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawIndexedPrimitive", draw_indexed_primitive, 8)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetClipStatus", set_clip_status, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetClipStatus", get_clip_status, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawPrimitiveStrided", draw_primitive_strided, 6)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawIndexedPrimitiveStrided", draw_indexed_primitive_strided, 8)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawPrimitiveVB", draw_primitive_vb, 6)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DrawIndexedPrimitiveVB", draw_indexed_primitive_vb, 8)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::ComputeSphereVisibility", compute_sphere_visibility, 6)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetTexture", get_texture, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetTexture", set_texture, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetTextureStageState", get_texture_stage_state, 4)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetTextureStageState", set_texture_stage_state, 4)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::ValidateDevice", validate_device, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::ApplyStateBlock", apply_state_block, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::CaptureStateBlock", capture_state_block, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::DeleteStateBlock", delete_state_block, 2)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::CreateStateBlock", create_state_block, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::Load", load, 6)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::LightEnable", light_enable, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetLightEnable", get_light_enable, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::SetClipPlane", set_clip_plane, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetClipPlane", get_clip_plane, 3)),
        Slot::Api(api!("ddraw", "IDirect3DDevice7::GetInfo", get_info, 4)),
    ],
};

/// IDirect3DVertexBuffer7。CreateVertexBuffer で作る頂点バッファ。
pub static IDIRECT3DVERTEXBUFFER7: Interface = Interface {
    module: "ddraw",
    name: "IDirect3DVertexBuffer7",
    slots: &[
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::QueryInterface", query_interface, 3)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::Lock", vb_lock, 4)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::Unlock", vb_unlock, 1)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::ProcessVertices", process_vertices, 8)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::GetVertexBufferDesc", vb_get_desc, 2)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::Optimize", optimize, 3)),
        Slot::Api(api!("ddraw", "IDirect3DVertexBuffer7::ProcessVerticesStrided", process_vertices_strided, 8)),
    ],
};

/// IDirectDraw (DirectX 1 のインターフェイス。QueryInterface で得る)。
pub static IDIRECTDRAW: Interface = Interface {
    module: "ddraw",
    name: "IDirectDraw",
    slots: &[
        Slot::Missing("IDirectDraw::QueryInterface"),
        Slot::Api(api!("ddraw", "IDirectDraw::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw::Release", release, 1)),
        Slot::Missing("IDirectDraw::Compact"),
        Slot::Missing("IDirectDraw::CreateClipper"),
        Slot::Missing("IDirectDraw::CreatePalette"),
        Slot::Missing("IDirectDraw::CreateSurface"),
        Slot::Missing("IDirectDraw::DuplicateSurface"),
        Slot::Missing("IDirectDraw::EnumDisplayModes"),
        Slot::Missing("IDirectDraw::EnumSurfaces"),
        Slot::Missing("IDirectDraw::FlipToGDISurface"),
        Slot::Missing("IDirectDraw::GetCaps"),
        Slot::Missing("IDirectDraw::GetDisplayMode"),
        Slot::Missing("IDirectDraw::GetFourCCCodes"),
        Slot::Missing("IDirectDraw::GetGDISurface"),
        Slot::Missing("IDirectDraw::GetMonitorFrequency"),
        Slot::Missing("IDirectDraw::GetScanLine"),
        Slot::Missing("IDirectDraw::GetVerticalBlankStatus"),
        Slot::Missing("IDirectDraw::Initialize"),
        Slot::Missing("IDirectDraw::RestoreDisplayMode"),
        Slot::Missing("IDirectDraw::SetCooperativeLevel"),
        Slot::Missing("IDirectDraw::SetDisplayMode"),
        Slot::Missing("IDirectDraw::WaitForVerticalBlank"),
    ],
};

/// IDirectDrawSurface7。
pub static IDIRECTDRAWSURFACE7: Interface = Interface {
    module: "ddraw",
    name: "IDirectDrawSurface7",
    slots: &[
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::QueryInterface", query_interface_surface, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::AddAttachedSurface", add_attached_surface, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::AddOverlayDirtyRect", add_overlay_dirty_rect, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Blt", blt, 6)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::BltBatch", blt_batch, 4)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::BltFast", blt_fast, 6)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::DeleteAttachedSurface", delete_attached_surface, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::EnumAttachedSurfaces", enum_attached_surfaces, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::EnumOverlayZOrders", enum_overlay_z_orders, 4)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Flip", flip, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetAttachedSurface", get_attached_surface, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetBltStatus", get_blt_status, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetCaps", surface_get_caps, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetClipper", get_clipper, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetColorKey", get_color_key, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetDC", get_dc, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetFlipStatus", get_flip_status, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetOverlayPosition", get_overlay_position, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetPalette", get_palette, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetPixelFormat", get_pixel_format, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetSurfaceDesc", get_surface_desc, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Initialize", initialize_surface, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::IsLost", is_lost, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Lock", lock, 5)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::ReleaseDC", release_dc, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Restore", restore, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetClipper", set_clipper, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetColorKey", set_color_key, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetOverlayPosition", set_overlay_position, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetPalette", set_palette, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Unlock", unlock, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::UpdateOverlay", update_overlay, 6)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::UpdateOverlayDisplay", update_overlay_display, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::UpdateOverlayZOrder", update_overlay_z_order, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetDDInterface", get_dd_interface, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::PageLock", page_lock, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::PageUnlock", page_unlock, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetSurfaceDesc", set_surface_desc, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetPrivateData", set_private_data, 5)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetPrivateData", get_private_data, 4)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::FreePrivateData", free_private_data, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetUniquenessValue", get_uniqueness_value, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::ChangeUniquenessValue", change_uniqueness_value, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetPriority", set_priority, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetPriority", get_priority, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetLOD", set_lod, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetLOD", get_lod, 2)),
    ],
};

/// IDirectDrawPalette。
pub static IDIRECTDRAWPALETTE: Interface = Interface {
    module: "ddraw",
    name: "IDirectDrawPalette",
    slots: &[
        Slot::Missing("IDirectDrawPalette::QueryInterface"),
        Slot::Api(api!("ddraw", "IDirectDrawPalette::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawPalette::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawPalette::GetCaps", get_caps, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawPalette::GetEntries", get_entries, 5)),
        Slot::Missing("IDirectDrawPalette::Initialize"),
        Slot::Api(api!("ddraw", "IDirectDrawPalette::SetEntries", set_entries, 5)),
    ],
};

/// IDirectDrawClipper。
pub static IDIRECTDRAWCLIPPER: Interface = Interface {
    module: "ddraw",
    name: "IDirectDrawClipper",
    slots: &[
        Slot::Missing("IDirectDrawClipper::QueryInterface"),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::Release", release, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::GetClipList", get_clip_list, 4)),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::GetHWnd", get_hwnd, 2)),
        Slot::Missing("IDirectDrawClipper::Initialize"),
        Slot::Missing("IDirectDrawClipper::IsClipListChanged"),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::SetClipList", set_clip_list, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawClipper::SetHWnd", set_hwnd, 3)),
    ],
};
