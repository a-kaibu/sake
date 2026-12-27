//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の ddraw.h の宣言の順で、guest/ddraw.h と同じ (試験 com_vtables が
//! 確かめる)。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::gamma::{get_gamma_ramp, set_gamma_ramp};
use super::ask::{query_interface, query_interface_child, query_interface_surface};
use super::refs::{add_ref, release};
use super::make::create_surface;
use super::api::{create_clipper, create_palette, set_cooperative_level, restore_all_surfaces, test_cooperative_level};
use super::search::enum_surfaces;
use super::modes::enum_display_modes;
use super::query::{compact, duplicate_surface, evaluate_mode, flip_to_gdi_surface, get_available_vid_mem, get_caps as get_dd_caps, get_device_identifier, get_display_mode, get_four_cc_codes, get_gdi_surface, get_monitor_frequency, get_scan_line, get_surface_from_dc, get_vertical_blank_status, initialize_dd, restore_display_mode, set_display_mode, set_display_mode_first, start_mode_test};
use super::d3d::{begin_scene, clear, compute_sphere_visibility, apply_state_block, begin_state_block, capture_state_block, create_state_block, delete_state_block, end_state_block, create_device, create_vertex_buffer, create_vertex_buffer_early, draw_primitive_vb_early, draw_indexed_primitive_vb_early, process_vertices_early, draw_primitive, draw_primitive_vb, draw_indexed_primitive_vb, end_scene, enum_devices, enum_devices_early, enum_texture_formats_early, get_texture_early, get_stats_early, find_device, enum_texture_formats, enum_zbuffer_formats, evict_managed_textures, get_device_caps, get_direct3d, get_render_state, get_render_target, get_transform, get_viewport, optimize, pre_load, set_render_state, set_render_target, set_transform, set_viewport, validate_device, get_info, load, draw_indexed_primitive, draw_primitive_strided, draw_indexed_primitive_strided, multiply_transform, vb_lock, vb_unlock, vb_get_desc, process_vertices, process_vertices_strided, set_material, get_material, set_light, get_light, light_enable, get_light_enable, set_clip_status, get_clip_status, set_clip_plane, get_clip_plane};
use super::d3d::backdrop::{get_background_depth, get_background_depth2, set_background_depth, set_background_depth2};
use super::d3d::transform_vertices::{light_elements, transform_vertices};
use super::d3d::matter::{create_light, create_material, get_d3d_light, get_d3d_material, get_material_handle, query_interface_material, set_d3d_light, set_d3d_material};
use super::d3d::view::{add_light, add_viewport, create_viewport, delete_light, delete_viewport, get_background, get_current_viewport, get_viewport as get_d3d_viewport, get_viewport2, next_light, next_viewport, set_background, set_current_viewport, query_interface_part, set_viewport as set_d3d_viewport, set_viewport2};
use super::d3d::early_draw::{begin, begin_indexed, clear2_viewport, clear_viewport, draw_indexed_primitive_early, draw_primitive_early, draw_primitive_strided_early, draw_indexed_primitive_strided_early, end, index, vertex};
use super::tex::{load_texture, get_texture, get_texture_handle, get_texture_stage_state, set_texture, set_texture_stage_state};
use super::d3d::execute::{create_execute_buffer, execute, get_execute_data, lock_execute_buffer, set_execute_data, unlock_execute_buffer};
use super::d3d::matrix::{create_matrix, delete_matrix, get_matrix, initialize_device_first, set_matrix};
use super::d3d::early::{create_device_second, create_device_third, get_caps_early, get_direct3d_early, get_light_state, get_render_state_early, query_interface_device, set_light_state, set_render_state_early};
use super::attach::{add_attached_surface, delete_attached_surface, enum_attached_surfaces, get_attached_surface};
use super::surface::{add_overlay_dirty_rect, blt_batch, enum_overlay_z_orders, get_overlay_position, initialize_surface, set_overlay_position, set_surface_desc, update_overlay, update_overlay_display, update_overlay_z_order, change_uniqueness_value, free_private_data, get_blt_status, get_dd_interface, get_lod, get_pixel_format, get_priority, get_private_data, get_surface_desc, get_uniqueness_value, is_lost, page_lock, page_unlock, restore, set_lod, set_priority, set_private_data, surface_get_caps, wait_for_vertical_blank};
use super::lock::{get_dc, lock, release_dc, unlock};
use super::flip::{flip, get_flip_status};
use super::binding::{get_caps, get_clip_list, get_clipper, get_color_key, get_entries, get_hwnd, get_palette, query_interface_clipper, query_interface_palette, initialize_clipper, initialize_palette, is_clip_list_changed, set_clip_list, set_clipper, set_color_key, set_entries, set_hwnd, set_palette};
use super::transfer::{blt, blt_fast};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectDraw7。
pub static IDIRECTDRAW7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw7::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Compact", compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreateClipper", create_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreatePalette", create_palette)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreateSurface", create_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::DuplicateSurface", duplicate_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EnumDisplayModes", enum_display_modes)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EnumSurfaces", enum_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::FlipToGDISurface", flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetCaps", get_dd_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetFourCCCodes", get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetGDISurface", get_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetMonitorFrequency", get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetScanLine", get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetVerticalBlankStatus", get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Initialize", initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::RestoreDisplayMode", restore_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::SetDisplayMode", set_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::WaitForVerticalBlank", wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetAvailableVidMem", get_available_vid_mem)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetSurfaceFromDC", get_surface_from_dc)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::RestoreAllSurfaces", restore_all_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::TestCooperativeLevel", test_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetDeviceIdentifier", get_device_identifier)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::StartModeTest", start_mode_test)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EvaluateMode", evaluate_mode)),
    ],
};

/// IDirect3D7。DirectDraw7 のオブジェクトに QueryInterface で得る Direct3D 7 のインターフェイス。
pub static IDIRECT3D7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D7::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirect3D7::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D7::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EnumDevices", enum_devices)),
        Slot::Api(api!(Ddraw, "IDirect3D7::CreateDevice", create_device)),
        Slot::Api(api!(Ddraw, "IDirect3D7::CreateVertexBuffer", create_vertex_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EnumZBufferFormats", enum_zbuffer_formats)),
        Slot::Api(api!(Ddraw, "IDirect3D7::EvictManagedTextures", evict_managed_textures)),
    ],
};

/// IDirect3DDevice7。CreateDevice で作る Direct3D 7 の描画の装置。
pub static IDIRECT3DDEVICE7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::QueryInterface", query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetCaps", get_device_caps)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EnumTextureFormats", enum_texture_formats)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::BeginScene", begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EndScene", end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetDirect3D", get_direct3d)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetRenderTarget", set_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetRenderTarget", get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Clear", clear)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTransform", set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTransform", get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetViewport", set_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::MultiplyTransform", multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetViewport", get_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetMaterial", set_material)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetMaterial", get_material)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetLight", set_light)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetLight", get_light)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetRenderState", set_render_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetRenderState", get_render_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::BeginStateBlock", begin_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::EndStateBlock", end_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::PreLoad", pre_load)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitive", draw_primitive)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitive", draw_indexed_primitive)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetClipStatus", set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetClipStatus", get_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitiveStrided", draw_primitive_strided)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitiveStrided", draw_indexed_primitive_strided)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawPrimitiveVB", draw_primitive_vb)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DrawIndexedPrimitiveVB", draw_indexed_primitive_vb)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ComputeSphereVisibility", compute_sphere_visibility)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTexture", get_texture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTexture", set_texture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetTextureStageState", get_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetTextureStageState", set_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ValidateDevice", validate_device)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::ApplyStateBlock", apply_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::CaptureStateBlock", capture_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::DeleteStateBlock", delete_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::CreateStateBlock", create_state_block)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::Load", load)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::LightEnable", light_enable)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetLightEnable", get_light_enable)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::SetClipPlane", set_clip_plane)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetClipPlane", get_clip_plane)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice7::GetInfo", get_info)),
    ],
};

/// IDirect3DVertexBuffer。IDirect3D3::CreateVertexBuffer で作る頂点バッファ。
pub static IDIRECT3DVERTEXBUFFER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DVertexBuffer",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::QueryInterface", query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Lock", vb_lock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Unlock", vb_unlock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::ProcessVertices", process_vertices_early)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::GetVertexBufferDesc", vb_get_desc)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer::Optimize", optimize)),
    ],
};

/// IDirect3DVertexBuffer7。CreateVertexBuffer で作る頂点バッファ。
pub static IDIRECT3DVERTEXBUFFER7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DVertexBuffer7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::QueryInterface", query_interface_child)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Lock", vb_lock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Unlock", vb_unlock)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::ProcessVertices", process_vertices)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::GetVertexBufferDesc", vb_get_desc)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::Optimize", optimize)),
        Slot::Api(api!(Ddraw, "IDirect3DVertexBuffer7::ProcessVerticesStrided", process_vertices_strided)),
    ],
};

/// IDirectDraw。
pub static IDIRECTDRAW: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Compact", compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreateClipper", create_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreatePalette", create_palette)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreateSurface", create_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::DuplicateSurface", duplicate_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::EnumDisplayModes", enum_display_modes)),
        Slot::Api(api!(Ddraw, "IDirectDraw::EnumSurfaces", enum_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw::FlipToGDISurface", flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetCaps", get_dd_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetFourCCCodes", get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetGDISurface", get_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetMonitorFrequency", get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetScanLine", get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetVerticalBlankStatus", get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Initialize", initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw::RestoreDisplayMode", restore_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw::SetDisplayMode", set_display_mode_first)),
        Slot::Api(api!(Ddraw, "IDirectDraw::WaitForVerticalBlank", wait_for_vertical_blank)),
    ],
};

/// IDirectDraw2。IDirectDraw に GetAvailableVidMem を足し、SetDisplayMode がリフレッシュレートと旗を受け取る。
pub static IDIRECTDRAW2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw2::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Compact", compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreateClipper", create_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreatePalette", create_palette)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreateSurface", create_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::DuplicateSurface", duplicate_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::EnumDisplayModes", enum_display_modes)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::EnumSurfaces", enum_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::FlipToGDISurface", flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetCaps", get_dd_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetFourCCCodes", get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetGDISurface", get_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetMonitorFrequency", get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetScanLine", get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetVerticalBlankStatus", get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Initialize", initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::RestoreDisplayMode", restore_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::SetDisplayMode", set_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::WaitForVerticalBlank", wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetAvailableVidMem", get_available_vid_mem)),
    ],
};

/// IDirectDraw4。IDirectDraw7 の StartModeTest と EvaluateMode だけが無い。
pub static IDIRECTDRAW4: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw4",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw4::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Compact", compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreateClipper", create_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreatePalette", create_palette)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreateSurface", create_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::DuplicateSurface", duplicate_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::EnumDisplayModes", enum_display_modes)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::EnumSurfaces", enum_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::FlipToGDISurface", flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetCaps", get_dd_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetDisplayMode", get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetFourCCCodes", get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetGDISurface", get_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetMonitorFrequency", get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetScanLine", get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetVerticalBlankStatus", get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Initialize", initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::RestoreDisplayMode", restore_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::SetCooperativeLevel", set_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::SetDisplayMode", set_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::WaitForVerticalBlank", wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetAvailableVidMem", get_available_vid_mem)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetSurfaceFromDC", get_surface_from_dc)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::RestoreAllSurfaces", restore_all_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::TestCooperativeLevel", test_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetDeviceIdentifier", get_device_identifier)),
    ],
};

/// IDirectDrawSurface。
pub static IDIRECTDRAWSURFACE1: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawSurface",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::AddAttachedSurface", add_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::AddOverlayDirtyRect", add_overlay_dirty_rect)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Blt", blt)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::BltBatch", blt_batch)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::BltFast", blt_fast)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::DeleteAttachedSurface", delete_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::EnumAttachedSurfaces", enum_attached_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::EnumOverlayZOrders", enum_overlay_z_orders)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Flip", flip)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetAttachedSurface", get_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetBltStatus", get_blt_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetCaps", surface_get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetClipper", get_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetColorKey", get_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetDC", get_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetFlipStatus", get_flip_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetOverlayPosition", get_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetPalette", get_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::GetSurfaceDesc", get_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Initialize", initialize_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::IsLost", is_lost)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Lock", lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::ReleaseDC", release_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Restore", restore)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::SetClipper", set_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::SetColorKey", set_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::SetOverlayPosition", set_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::SetPalette", set_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::Unlock", unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::UpdateOverlay", update_overlay)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::UpdateOverlayDisplay", update_overlay_display)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface::UpdateOverlayZOrder", update_overlay_z_order)),
    ],
};

/// IDirectDrawSurface2。IDirectDrawSurface に GetDDInterface・PageLock・PageUnlock を足した表。
pub static IDIRECTDRAWSURFACE2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawSurface2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::AddAttachedSurface", add_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::AddOverlayDirtyRect", add_overlay_dirty_rect)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Blt", blt)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::BltBatch", blt_batch)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::BltFast", blt_fast)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::DeleteAttachedSurface", delete_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::EnumAttachedSurfaces", enum_attached_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::EnumOverlayZOrders", enum_overlay_z_orders)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Flip", flip)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetAttachedSurface", get_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetBltStatus", get_blt_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetCaps", surface_get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetClipper", get_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetColorKey", get_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetDC", get_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetFlipStatus", get_flip_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetOverlayPosition", get_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetPalette", get_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetSurfaceDesc", get_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Initialize", initialize_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::IsLost", is_lost)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Lock", lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::ReleaseDC", release_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Restore", restore)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::SetClipper", set_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::SetColorKey", set_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::SetOverlayPosition", set_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::SetPalette", set_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::Unlock", unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::UpdateOverlay", update_overlay)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::UpdateOverlayDisplay", update_overlay_display)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::UpdateOverlayZOrder", update_overlay_z_order)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::GetDDInterface", get_dd_interface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::PageLock", page_lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface2::PageUnlock", page_unlock)),
    ],
};

/// IDirectDrawSurface3。IDirectDrawSurface2 に SetSurfaceDesc を足した表。
pub static IDIRECTDRAWSURFACE3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawSurface3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::AddAttachedSurface", add_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::AddOverlayDirtyRect", add_overlay_dirty_rect)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Blt", blt)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::BltBatch", blt_batch)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::BltFast", blt_fast)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::DeleteAttachedSurface", delete_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::EnumAttachedSurfaces", enum_attached_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::EnumOverlayZOrders", enum_overlay_z_orders)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Flip", flip)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetAttachedSurface", get_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetBltStatus", get_blt_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetCaps", surface_get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetClipper", get_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetColorKey", get_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetDC", get_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetFlipStatus", get_flip_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetOverlayPosition", get_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetPalette", get_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetSurfaceDesc", get_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Initialize", initialize_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::IsLost", is_lost)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Lock", lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::ReleaseDC", release_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Restore", restore)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::SetClipper", set_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::SetColorKey", set_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::SetOverlayPosition", set_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::SetPalette", set_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::Unlock", unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::UpdateOverlay", update_overlay)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::UpdateOverlayDisplay", update_overlay_display)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::UpdateOverlayZOrder", update_overlay_z_order)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::GetDDInterface", get_dd_interface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::PageLock", page_lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::PageUnlock", page_unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface3::SetSurfaceDesc", set_surface_desc)),
    ],
};

/// IDirectDrawSurface4。IDirectDrawSurface7 の優先度と LOD の方法だけが無い。
pub static IDIRECTDRAWSURFACE4: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawSurface4",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::AddAttachedSurface", add_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::AddOverlayDirtyRect", add_overlay_dirty_rect)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Blt", blt)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::BltBatch", blt_batch)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::BltFast", blt_fast)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::DeleteAttachedSurface", delete_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::EnumAttachedSurfaces", enum_attached_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::EnumOverlayZOrders", enum_overlay_z_orders)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Flip", flip)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetAttachedSurface", get_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetBltStatus", get_blt_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetCaps", surface_get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetClipper", get_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetColorKey", get_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetDC", get_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetFlipStatus", get_flip_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetOverlayPosition", get_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetPalette", get_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetSurfaceDesc", get_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Initialize", initialize_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::IsLost", is_lost)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Lock", lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::ReleaseDC", release_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Restore", restore)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetClipper", set_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetColorKey", set_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetOverlayPosition", set_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetPalette", set_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::Unlock", unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::UpdateOverlay", update_overlay)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::UpdateOverlayDisplay", update_overlay_display)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::UpdateOverlayZOrder", update_overlay_z_order)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetDDInterface", get_dd_interface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::PageLock", page_lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::PageUnlock", page_unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetSurfaceDesc", set_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::SetPrivateData", set_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetPrivateData", get_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::FreePrivateData", free_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::GetUniquenessValue", get_uniqueness_value)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface4::ChangeUniquenessValue", change_uniqueness_value)),
    ],
};

/// IDirectDrawSurface7。
pub static IDIRECTDRAWSURFACE7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawSurface7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::AddAttachedSurface", add_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::AddOverlayDirtyRect", add_overlay_dirty_rect)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Blt", blt)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::BltBatch", blt_batch)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::BltFast", blt_fast)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::DeleteAttachedSurface", delete_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::EnumAttachedSurfaces", enum_attached_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::EnumOverlayZOrders", enum_overlay_z_orders)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Flip", flip)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetAttachedSurface", get_attached_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetBltStatus", get_blt_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetCaps", surface_get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetClipper", get_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetColorKey", get_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetDC", get_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetFlipStatus", get_flip_status)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetOverlayPosition", get_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetPalette", get_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetSurfaceDesc", get_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Initialize", initialize_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::IsLost", is_lost)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Lock", lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::ReleaseDC", release_dc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Restore", restore)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetClipper", set_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetColorKey", set_color_key)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetOverlayPosition", set_overlay_position)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetPalette", set_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::Unlock", unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::UpdateOverlay", update_overlay)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::UpdateOverlayDisplay", update_overlay_display)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::UpdateOverlayZOrder", update_overlay_z_order)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetDDInterface", get_dd_interface)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::PageLock", page_lock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::PageUnlock", page_unlock)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetSurfaceDesc", set_surface_desc)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetPrivateData", set_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetPrivateData", get_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::FreePrivateData", free_private_data)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetUniquenessValue", get_uniqueness_value)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::ChangeUniquenessValue", change_uniqueness_value)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetPriority", set_priority)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetPriority", get_priority)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::SetLOD", set_lod)),
        Slot::Api(api!(Ddraw, "IDirectDrawSurface7::GetLOD", get_lod)),
    ],
};

/// IDirectDrawPalette。
pub static IDIRECTDRAWPALETTE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawPalette",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::QueryInterface", query_interface_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetCaps", get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetEntries", get_entries)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Initialize", initialize_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::SetEntries", set_entries)),
    ],
};

/// IDirectDrawClipper。
pub static IDIRECTDRAWCLIPPER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawClipper",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::QueryInterface", query_interface_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetClipList", get_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetHWnd", get_hwnd)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Initialize", initialize_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::IsClipListChanged", is_clip_list_changed)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetClipList", set_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetHWnd", set_hwnd)),
    ],
};

/// IDirect3D。DirectDrawCreate の DirectDraw から得る、Direct3D 1〜3 の入口。
pub static IDIRECT3D: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirect3D::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D::Release", release)),
        Slot::Missing("IDirect3D::Initialize"),
        Slot::Api(api!(Ddraw, "IDirect3D::EnumDevices", enum_devices_early)),
        Slot::Missing("IDirect3D::CreateLight"),
        Slot::Missing("IDirect3D::CreateMaterial"),
        Slot::Api(api!(Ddraw, "IDirect3D::CreateViewport", create_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3D::FindDevice", find_device)),
    ],
};

/// IDirect3D2。Direct3D 5 の入口。
pub static IDIRECT3D2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D2::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirect3D2::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D2::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3D2::EnumDevices", enum_devices_early)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateLight", create_light)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateMaterial", create_material)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateViewport", create_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3D2::FindDevice", find_device)),
        Slot::Api(api!(Ddraw, "IDirect3D2::CreateDevice", create_device_second)),
    ],
};

/// IDirect3D3。Direct3D 6 の入口。
pub static IDIRECT3D3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3D3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3D3::QueryInterface", query_interface)),
        Slot::Api(api!(Ddraw, "IDirect3D3::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3D3::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3D3::EnumDevices", enum_devices_early)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateLight", create_light)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateMaterial", create_material)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateViewport", create_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3D3::FindDevice", find_device)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateDevice", create_device_third)),
        Slot::Api(api!(Ddraw, "IDirect3D3::CreateVertexBuffer", create_vertex_buffer_early)),
        Slot::Missing("IDirect3D3::EnumZBufferFormats"),
        Slot::Missing("IDirect3D3::EvictManagedTextures"),
    ],
};

/// IDirect3DTexture。面から得る、Direct3D 1〜3 のテクスチャ。
pub static IDIRECT3DTEXTURE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DTexture",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DTexture::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture::Release", release)),
        Slot::Missing("IDirect3DTexture::Initialize"),
        Slot::Missing("IDirect3DTexture::GetHandle"),
        Slot::Missing("IDirect3DTexture::PaletteChanged"),
        Slot::Missing("IDirect3DTexture::Load"),
        Slot::Missing("IDirect3DTexture::Unload"),
    ],
};

/// IDirect3DTexture2。Direct3D 5 と 6 のテクスチャ。
pub static IDIRECT3DTEXTURE2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DTexture2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::GetHandle", get_texture_handle)),
        Slot::Missing("IDirect3DTexture2::PaletteChanged"),
        Slot::Api(api!(Ddraw, "IDirect3DTexture2::Load", load_texture)),
    ],
};

/// IDirectDrawGammaControl。面から得る、画面の明るさの表。
pub static IDIRECTDRAWGAMMACONTROL: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawGammaControl",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::QueryInterface", query_interface_surface)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::GetGammaRamp", get_gamma_ramp)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::SetGammaRamp", set_gamma_ramp)),
    ],
};

/// IDirect3DDevice。Direct3D 2 の装置。
pub static IDIRECT3DDEVICE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice::QueryInterface", query_interface_device)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Initialize", initialize_device_first)),
        Slot::Missing("IDirect3DDevice::GetCaps"),
        Slot::Missing("IDirect3DDevice::SwapTextureHandles"),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::CreateExecuteBuffer", create_execute_buffer)),
        Slot::Missing("IDirect3DDevice::GetStats"),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::Execute", execute)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::AddViewport", add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::DeleteViewport", delete_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::NextViewport", next_viewport)),
        Slot::Missing("IDirect3DDevice::Pick"),
        Slot::Missing("IDirect3DDevice::GetPickRecords"),
        Slot::Missing("IDirect3DDevice::EnumTextureFormats"),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::CreateMatrix", create_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::SetMatrix", set_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetMatrix", get_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::DeleteMatrix", delete_matrix)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::BeginScene", begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::EndScene", end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice::GetDirect3D", get_direct3d_early)),
    ],
};

/// IDirect3DExecuteBuffer。
pub static IDIRECT3DEXECUTEBUFFER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DExecuteBuffer",
    slots: &[
        Slot::Missing("IDirect3DExecuteBuffer::QueryInterface"),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Release", release)),
        Slot::Missing("IDirect3DExecuteBuffer::Initialize"),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Lock", lock_execute_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::Unlock", unlock_execute_buffer)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::SetExecuteData", set_execute_data)),
        Slot::Api(api!(Ddraw, "IDirect3DExecuteBuffer::GetExecuteData", get_execute_data)),
        Slot::Missing("IDirect3DExecuteBuffer::Validate"),
        Slot::Missing("IDirect3DExecuteBuffer::Optimize"),
    ],
};

/// IDirect3DDevice2。Direct3D 5 の装置。
pub static IDIRECT3DDEVICE2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::QueryInterface", query_interface_device)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetCaps", get_caps_early)),
        Slot::Missing("IDirect3DDevice2::SwapTextureHandles"),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetStats", get_stats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::AddViewport", add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DeleteViewport", delete_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::NextViewport", next_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::EnumTextureFormats", enum_texture_formats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::BeginScene", begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::EndScene", end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetDirect3D", get_direct3d_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetCurrentViewport", set_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetCurrentViewport", get_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetRenderTarget", set_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetRenderTarget", get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Begin", begin)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::BeginIndexed", begin_indexed)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Vertex", vertex)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::Index", index)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::End", end)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetRenderState", get_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetRenderState", set_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetLightState", get_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetLightState", set_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetTransform", set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetTransform", get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::MultiplyTransform", multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DrawPrimitive", draw_primitive_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::DrawIndexedPrimitive", draw_indexed_primitive_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::SetClipStatus", set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice2::GetClipStatus", get_clip_status)),
    ],
};

/// IDirect3DDevice3。Direct3D 6 の装置。
pub static IDIRECT3DDEVICE3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DDevice3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::QueryInterface", query_interface_device)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetCaps", get_caps_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetStats", get_stats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::AddViewport", add_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DeleteViewport", delete_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::NextViewport", next_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::EnumTextureFormats", enum_texture_formats_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::BeginScene", begin_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::EndScene", end_scene)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetDirect3D", get_direct3d_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetCurrentViewport", set_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetCurrentViewport", get_current_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetRenderTarget", set_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetRenderTarget", get_render_target)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Begin", begin)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::BeginIndexed", begin_indexed)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Vertex", vertex)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::Index", index)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::End", end)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetRenderState", get_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetRenderState", set_render_state_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetLightState", get_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetLightState", set_light_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTransform", set_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTransform", get_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::MultiplyTransform", multiply_transform)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitive", draw_primitive_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitive", draw_indexed_primitive_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetClipStatus", set_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetClipStatus", get_clip_status)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitiveStrided", draw_primitive_strided_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitiveStrided", draw_indexed_primitive_strided_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawPrimitiveVB", draw_primitive_vb_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::DrawIndexedPrimitiveVB", draw_indexed_primitive_vb_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::ComputeSphereVisibility", compute_sphere_visibility)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTexture", get_texture_early)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTexture", set_texture)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::GetTextureStageState", get_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::SetTextureStageState", set_texture_stage_state)),
        Slot::Api(api!(Ddraw, "IDirect3DDevice3::ValidateDevice", validate_device)),
    ],
};

/// IDirect3DViewport3。IDirect3DViewport と IDirect3DViewport2 の並びはこの表の頭と同じなので、どの版にもこの表を渡す。
pub static IDIRECT3DVIEWPORT3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DViewport3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::QueryInterface", query_interface_part)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Release", release)),
        Slot::Missing("IDirect3DViewport3::Initialize"),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetViewport", get_d3d_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetViewport", set_d3d_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::TransformVertices", transform_vertices)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::LightElements", light_elements)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackground", set_background)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackground", get_background)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackgroundDepth", set_background_depth)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackgroundDepth", get_background_depth)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Clear", clear_viewport)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::AddLight", add_light)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::DeleteLight", delete_light)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::NextLight", next_light)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetViewport2", get_viewport2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetViewport2", set_viewport2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::SetBackgroundDepth2", set_background_depth2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::GetBackgroundDepth2", get_background_depth2)),
        Slot::Api(api!(Ddraw, "IDirect3DViewport3::Clear2", clear2_viewport)),
    ],
};

/// IDirect3DMaterial3。IDirect3DMaterial2 も同じ並び。
pub static IDIRECT3DMATERIAL3: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DMaterial3",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::QueryInterface", query_interface_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::Release", release)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::SetMaterial", set_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::GetMaterial", get_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial3::GetHandle", get_material_handle)),
    ],
};

/// IDirect3DMaterial。
pub static IDIRECT3DMATERIAL: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DMaterial",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::QueryInterface", query_interface_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::Release", release)),
        Slot::Missing("IDirect3DMaterial::Initialize"),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::SetMaterial", set_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::GetMaterial", get_d3d_material)),
        Slot::Api(api!(Ddraw, "IDirect3DMaterial::GetHandle", get_material_handle)),
        Slot::Missing("IDirect3DMaterial::Reserve"),
        Slot::Missing("IDirect3DMaterial::Unreserve"),
    ],
};

/// IDirect3DLight。
pub static IDIRECT3DLIGHT: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirect3DLight",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirect3DLight::QueryInterface", query_interface_part)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::Release", release)),
        Slot::Missing("IDirect3DLight::Initialize"),
        Slot::Api(api!(Ddraw, "IDirect3DLight::SetLight", set_d3d_light)),
        Slot::Api(api!(Ddraw, "IDirect3DLight::GetLight", get_d3d_light)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 29] = [
    &IDIRECTDRAW7,
    &IDIRECT3D7,
    &IDIRECT3DDEVICE7,
    &IDIRECT3DVERTEXBUFFER7,
    &IDIRECT3DVERTEXBUFFER,
    &IDIRECTDRAW,
    &IDIRECTDRAW2,
    &IDIRECTDRAW4,
    &IDIRECTDRAWSURFACE1,
    &IDIRECTDRAWSURFACE2,
    &IDIRECTDRAWSURFACE3,
    &IDIRECTDRAWSURFACE4,
    &IDIRECTDRAWSURFACE7,
    &IDIRECTDRAWPALETTE,
    &IDIRECTDRAWCLIPPER,
    &IDIRECT3D,
    &IDIRECT3D2,
    &IDIRECT3D3,
    &IDIRECT3DDEVICE,
    &IDIRECT3DDEVICE2,
    &IDIRECT3DDEVICE3,
    &IDIRECT3DTEXTURE,
    &IDIRECT3DTEXTURE2,
    &IDIRECTDRAWGAMMACONTROL,
    &IDIRECT3DVIEWPORT3,
    &IDIRECT3DMATERIAL,
    &IDIRECT3DMATERIAL3,
    &IDIRECT3DLIGHT,
    &IDIRECT3DEXECUTEBUFFER,
];
