//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の ddraw.h の宣言の順で、guest/ddraw.h と同じ (sake-lint の com-vtables が
//! 確かめる)。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::api::{query_interface, add_ref, release, create_clipper, create_palette, create_surface, set_cooperative_level, restore_all_surfaces, test_cooperative_level};
use super::d3d::enum_devices;
use super::surface::{get_surface_desc, is_lost, restore, lock, unlock, set_color_key, get_color_key, set_palette, get_palette, set_clipper, set_clip_list, get_clip_list, get_clipper, blt, blt_fast, get_caps, get_dc, release_dc, get_entries, set_entries, get_hwnd, set_hwnd, flip, get_attached_surface, get_flip_status, wait_for_vertical_blank};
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
        Slot::Missing("IDirectDraw7::Compact"),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreateClipper", create_clipper, 4)),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreatePalette", create_palette, 5)),
        Slot::Api(api!("ddraw", "IDirectDraw7::CreateSurface", create_surface, 4)),
        Slot::Missing("IDirectDraw7::DuplicateSurface"),
        Slot::Missing("IDirectDraw7::EnumDisplayModes"),
        Slot::Missing("IDirectDraw7::EnumSurfaces"),
        Slot::Missing("IDirectDraw7::FlipToGDISurface"),
        Slot::Missing("IDirectDraw7::GetCaps"),
        Slot::Missing("IDirectDraw7::GetDisplayMode"),
        Slot::Missing("IDirectDraw7::GetFourCCCodes"),
        Slot::Missing("IDirectDraw7::GetGDISurface"),
        Slot::Missing("IDirectDraw7::GetMonitorFrequency"),
        Slot::Missing("IDirectDraw7::GetScanLine"),
        Slot::Missing("IDirectDraw7::GetVerticalBlankStatus"),
        Slot::Missing("IDirectDraw7::Initialize"),
        Slot::Missing("IDirectDraw7::RestoreDisplayMode"),
        Slot::Api(api!("ddraw", "IDirectDraw7::SetCooperativeLevel", set_cooperative_level, 3)),
        Slot::Missing("IDirectDraw7::SetDisplayMode"),
        Slot::Api(api!("ddraw", "IDirectDraw7::WaitForVerticalBlank", wait_for_vertical_blank, 3)),
        Slot::Missing("IDirectDraw7::GetAvailableVidMem"),
        Slot::Missing("IDirectDraw7::GetSurfaceFromDC"),
        Slot::Api(api!("ddraw", "IDirectDraw7::RestoreAllSurfaces", restore_all_surfaces, 1)),
        Slot::Api(api!("ddraw", "IDirectDraw7::TestCooperativeLevel", test_cooperative_level, 1)),
        Slot::Missing("IDirectDraw7::GetDeviceIdentifier"),
        Slot::Missing("IDirectDraw7::StartModeTest"),
        Slot::Missing("IDirectDraw7::EvaluateMode"),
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
        Slot::Missing("IDirect3D7::CreateDevice"),
        Slot::Missing("IDirect3D7::CreateVertexBuffer"),
        Slot::Missing("IDirect3D7::EnumZBufferFormats"),
        Slot::Missing("IDirect3D7::EvictManagedTextures"),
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
        Slot::Missing("IDirectDrawSurface7::QueryInterface"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::AddRef", add_ref, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Release", release, 1)),
        Slot::Missing("IDirectDrawSurface7::AddAttachedSurface"),
        Slot::Missing("IDirectDrawSurface7::AddOverlayDirtyRect"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Blt", blt, 6)),
        Slot::Missing("IDirectDrawSurface7::BltBatch"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::BltFast", blt_fast, 6)),
        Slot::Missing("IDirectDrawSurface7::DeleteAttachedSurface"),
        Slot::Missing("IDirectDrawSurface7::EnumAttachedSurfaces"),
        Slot::Missing("IDirectDrawSurface7::EnumOverlayZOrders"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Flip", flip, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetAttachedSurface", get_attached_surface, 3)),
        Slot::Missing("IDirectDrawSurface7::GetBltStatus"),
        Slot::Missing("IDirectDrawSurface7::GetCaps"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetClipper", get_clipper, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetColorKey", get_color_key, 3)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetDC", get_dc, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetFlipStatus", get_flip_status, 2)),
        Slot::Missing("IDirectDrawSurface7::GetOverlayPosition"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetPalette", get_palette, 2)),
        Slot::Missing("IDirectDrawSurface7::GetPixelFormat"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::GetSurfaceDesc", get_surface_desc, 2)),
        Slot::Missing("IDirectDrawSurface7::Initialize"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::IsLost", is_lost, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Lock", lock, 5)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::ReleaseDC", release_dc, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Restore", restore, 1)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetClipper", set_clipper, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetColorKey", set_color_key, 3)),
        Slot::Missing("IDirectDrawSurface7::SetOverlayPosition"),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::SetPalette", set_palette, 2)),
        Slot::Api(api!("ddraw", "IDirectDrawSurface7::Unlock", unlock, 2)),
        Slot::Missing("IDirectDrawSurface7::UpdateOverlay"),
        Slot::Missing("IDirectDrawSurface7::UpdateOverlayDisplay"),
        Slot::Missing("IDirectDrawSurface7::UpdateOverlayZOrder"),
        Slot::Missing("IDirectDrawSurface7::GetDDInterface"),
        Slot::Missing("IDirectDrawSurface7::PageLock"),
        Slot::Missing("IDirectDrawSurface7::PageUnlock"),
        Slot::Missing("IDirectDrawSurface7::SetSurfaceDesc"),
        Slot::Missing("IDirectDrawSurface7::SetPrivateData"),
        Slot::Missing("IDirectDrawSurface7::GetPrivateData"),
        Slot::Missing("IDirectDrawSurface7::FreePrivateData"),
        Slot::Missing("IDirectDrawSurface7::GetUniquenessValue"),
        Slot::Missing("IDirectDrawSurface7::ChangeUniquenessValue"),
        Slot::Missing("IDirectDrawSurface7::SetPriority"),
        Slot::Missing("IDirectDrawSurface7::GetPriority"),
        Slot::Missing("IDirectDrawSurface7::SetLOD"),
        Slot::Missing("IDirectDrawSurface7::GetLOD"),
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
