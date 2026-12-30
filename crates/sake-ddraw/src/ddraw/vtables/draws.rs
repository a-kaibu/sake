//! IDirectDraw とパレット・クリッパー・ガンマの表。

use sake_ddraw_core::gamma::calls as gamma_calls;
use sake_ddraw_core::clippers as clip_calls;
use sake_ddraw_core::palette::calls as pal_calls;
use super::super::surface::surfaces;
use super::super::gamma::{set_gamma_ramp};
use super::super::ask::{query_interface, query_interface_surface};
use super::super::refs::add_ref;
use super::super::cover::{release, set_cooperative_level};
use super::super::make::create_surface;
use super::super::api::{create_clipper, create_palette, restore_all_surfaces, test_cooperative_level};
use super::super::search::enum_surfaces;
use super::super::modes::enum_display_modes;
use super::super::query::{compact, duplicate_surface, evaluate_mode, flip_to_gdi_surface, get_available_vid_mem, get_caps as get_dd_caps, get_device_identifier, get_display_mode, get_four_cc_codes, get_gdi_surface, get_monitor_frequency, get_scan_line, get_surface_from_dc, get_vertical_blank_status, initialize_dd, start_mode_test};
use super::super::surface::wait_for_vertical_blank;
use super::super::palettes::{set_entries};
use super::super::clippers::{set_hwnd};
use super::super::screen::{restore_display_mode, set_display_mode, set_display_mode_first};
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

/// IDirectDrawPalette。
pub static IDIRECTDRAWPALETTE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawPalette",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::QueryInterface", narrow pure(surfaces) pal_calls::query_interface_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetCaps", narrow pure(surfaces) pal_calls::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetEntries", narrow pure(surfaces) pal_calls::get_entries)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Initialize", narrow pure(surfaces) pal_calls::initialize_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::SetEntries", set_entries)),
    ],
};

/// IDirectDrawClipper。
pub static IDIRECTDRAWCLIPPER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawClipper",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::QueryInterface", narrow pure(surfaces) clip_calls::query_interface_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::AddRef", add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Release", release)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetClipList", narrow pure(surfaces) clip_calls::get_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetHWnd", narrow pure(surfaces) clip_calls::get_hwnd)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Initialize", narrow pure(surfaces) clip_calls::initialize_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::IsClipListChanged", narrow pure(surfaces) clip_calls::is_clip_list_changed)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetClipList", narrow pure(surfaces) clip_calls::set_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetHWnd", set_hwnd)),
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
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::GetGammaRamp", narrow pure(surfaces) gamma_calls::get_gamma_ramp)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::SetGammaRamp", set_gamma_ramp)),
    ],
};
