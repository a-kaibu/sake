//! IDirectDraw とパレット・クリッパー・ガンマの表。

use sake_ddraw_core::create::lending::interfaces;
use sake_ddraw_core::palette::effects as palette_effects;
use sake_ddraw_core::cover::calls::handlers as cover_calls;
use sake_ddraw_core::create::lending::query as face_query;
use sake_ddraw_core::release::calls as release_calls;
use sake_ddraw_core::create::lending::handlers as face_calls;
use sake_ddraw_core::create::draw as create_draw;
use sake_ddraw_core::directdraw::abilities;
use sake_ddraw_core::directdraw::calls as directdraw;
use sake_ddraw_core::gamma::calls as gamma_calls;
use sake_ddraw_core::clippers as clip_calls;
use sake_ddraw_core::palette::calls as pal_calls;
use super::super::surface::surfaces;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectDraw7。
pub static IDIRECTDRAW7: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw7",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw7::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Compact", narrow pure(surfaces) directdraw::compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreateClipper", narrow step(surfaces) create_draw::CreateClipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreatePalette", narrow step(surfaces) create_draw::CreatePalette)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::CreateSurface", narrow step(surfaces) sake_ddraw_core::making::CreateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::DuplicateSurface", narrow step(surfaces) sake_ddraw_core::making::DuplicateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EnumDisplayModes", narrow step(surfaces) sake_ddraw_core::search::EnumModes)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EnumSurfaces", narrow step(surfaces) sake_ddraw_core::search::Walked::<sake_ddraw_core::search::EnumSurfaces>)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::FlipToGDISurface", narrow pure(surfaces) directdraw::flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetCaps", narrow pure(surfaces) abilities::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetDisplayMode", narrow pure(surfaces) directdraw::get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetFourCCCodes", narrow pure(surfaces) directdraw::get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetGDISurface", narrow step(surfaces) face_calls::GetGdiSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetMonitorFrequency", narrow pure(surfaces) directdraw::get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetScanLine", narrow pure(surfaces) directdraw::get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetVerticalBlankStatus", narrow pure(surfaces) directdraw::get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::Initialize", narrow pure(surfaces) directdraw::initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::RestoreDisplayMode", narrow step(surfaces) cover_calls::RestoreDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::SetCooperativeLevel", narrow step(surfaces) cover_calls::SetCooperativeLevel)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::SetDisplayMode", narrow step(surfaces) cover_calls::SetDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::WaitForVerticalBlank", narrow pure(surfaces) directdraw::wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetAvailableVidMem", narrow pure(surfaces) directdraw::get_available_vid_mem)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetSurfaceFromDC", narrow step(surfaces) face_calls::GetSurfaceFromDc)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::RestoreAllSurfaces", narrow pure(surfaces) sake_ddraw_core::directdraw::restore_all_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::TestCooperativeLevel", narrow pure(surfaces) directdraw::test_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::GetDeviceIdentifier", narrow pure(surfaces) directdraw::get_device_identifier)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::StartModeTest", narrow pure(surfaces) abilities::start_mode_test)),
        Slot::Api(api!(Ddraw, "IDirectDraw7::EvaluateMode", narrow pure(surfaces) abilities::evaluate_mode)),
    ],
};

/// IDirectDraw。
pub static IDIRECTDRAW: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Compact", narrow pure(surfaces) directdraw::compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreateClipper", narrow step(surfaces) create_draw::CreateClipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreatePalette", narrow step(surfaces) create_draw::CreatePalette)),
        Slot::Api(api!(Ddraw, "IDirectDraw::CreateSurface", narrow step(surfaces) sake_ddraw_core::making::CreateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::DuplicateSurface", narrow step(surfaces) sake_ddraw_core::making::DuplicateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::EnumDisplayModes", narrow step(surfaces) sake_ddraw_core::search::EnumModes)),
        Slot::Api(api!(Ddraw, "IDirectDraw::EnumSurfaces", narrow step(surfaces) sake_ddraw_core::search::Walked::<sake_ddraw_core::search::EnumSurfaces>)),
        Slot::Api(api!(Ddraw, "IDirectDraw::FlipToGDISurface", narrow pure(surfaces) directdraw::flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetCaps", narrow pure(surfaces) abilities::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetDisplayMode", narrow pure(surfaces) directdraw::get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetFourCCCodes", narrow pure(surfaces) directdraw::get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetGDISurface", narrow step(surfaces) face_calls::GetGdiSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetMonitorFrequency", narrow pure(surfaces) directdraw::get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetScanLine", narrow pure(surfaces) directdraw::get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw::GetVerticalBlankStatus", narrow pure(surfaces) directdraw::get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw::Initialize", narrow pure(surfaces) directdraw::initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw::RestoreDisplayMode", narrow step(surfaces) cover_calls::RestoreDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw::SetCooperativeLevel", narrow step(surfaces) cover_calls::SetCooperativeLevel)),
        Slot::Api(api!(Ddraw, "IDirectDraw::SetDisplayMode", narrow step(surfaces) cover_calls::SetDisplayModeFirst)),
        Slot::Api(api!(Ddraw, "IDirectDraw::WaitForVerticalBlank", narrow pure(surfaces) directdraw::wait_for_vertical_blank)),
    ],
};

/// IDirectDraw2。IDirectDraw に GetAvailableVidMem を足し、SetDisplayMode がリフレッシュレートと旗を受け取る。
pub static IDIRECTDRAW2: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw2",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw2::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Compact", narrow pure(surfaces) directdraw::compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreateClipper", narrow step(surfaces) create_draw::CreateClipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreatePalette", narrow step(surfaces) create_draw::CreatePalette)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::CreateSurface", narrow step(surfaces) sake_ddraw_core::making::CreateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::DuplicateSurface", narrow step(surfaces) sake_ddraw_core::making::DuplicateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::EnumDisplayModes", narrow step(surfaces) sake_ddraw_core::search::EnumModes)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::EnumSurfaces", narrow step(surfaces) sake_ddraw_core::search::Walked::<sake_ddraw_core::search::EnumSurfaces>)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::FlipToGDISurface", narrow pure(surfaces) directdraw::flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetCaps", narrow pure(surfaces) abilities::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetDisplayMode", narrow pure(surfaces) directdraw::get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetFourCCCodes", narrow pure(surfaces) directdraw::get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetGDISurface", narrow step(surfaces) face_calls::GetGdiSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetMonitorFrequency", narrow pure(surfaces) directdraw::get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetScanLine", narrow pure(surfaces) directdraw::get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetVerticalBlankStatus", narrow pure(surfaces) directdraw::get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::Initialize", narrow pure(surfaces) directdraw::initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::RestoreDisplayMode", narrow step(surfaces) cover_calls::RestoreDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::SetCooperativeLevel", narrow step(surfaces) cover_calls::SetCooperativeLevel)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::SetDisplayMode", narrow step(surfaces) cover_calls::SetDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::WaitForVerticalBlank", narrow pure(surfaces) directdraw::wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw2::GetAvailableVidMem", narrow pure(surfaces) directdraw::get_available_vid_mem)),
    ],
};

/// IDirectDraw4。IDirectDraw7 の StartModeTest と EvaluateMode だけが無い。
pub static IDIRECTDRAW4: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDraw4",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDraw4::QueryInterface", narrow step(surfaces) face_query::QueryInterface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Compact", narrow pure(surfaces) directdraw::compact)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreateClipper", narrow step(surfaces) create_draw::CreateClipper)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreatePalette", narrow step(surfaces) create_draw::CreatePalette)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::CreateSurface", narrow step(surfaces) sake_ddraw_core::making::CreateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::DuplicateSurface", narrow step(surfaces) sake_ddraw_core::making::DuplicateSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::EnumDisplayModes", narrow step(surfaces) sake_ddraw_core::search::EnumModes)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::EnumSurfaces", narrow step(surfaces) sake_ddraw_core::search::Walked::<sake_ddraw_core::search::EnumSurfaces>)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::FlipToGDISurface", narrow pure(surfaces) directdraw::flip_to_gdi_surface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetCaps", narrow pure(surfaces) abilities::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetDisplayMode", narrow pure(surfaces) directdraw::get_display_mode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetFourCCCodes", narrow pure(surfaces) directdraw::get_four_cc_codes)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetGDISurface", narrow step(surfaces) face_calls::GetGdiSurface)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetMonitorFrequency", narrow pure(surfaces) directdraw::get_monitor_frequency)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetScanLine", narrow pure(surfaces) directdraw::get_scan_line)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetVerticalBlankStatus", narrow pure(surfaces) directdraw::get_vertical_blank_status)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::Initialize", narrow pure(surfaces) directdraw::initialize_dd)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::RestoreDisplayMode", narrow step(surfaces) cover_calls::RestoreDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::SetCooperativeLevel", narrow step(surfaces) cover_calls::SetCooperativeLevel)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::SetDisplayMode", narrow step(surfaces) cover_calls::SetDisplayMode)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::WaitForVerticalBlank", narrow pure(surfaces) directdraw::wait_for_vertical_blank)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetAvailableVidMem", narrow pure(surfaces) directdraw::get_available_vid_mem)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetSurfaceFromDC", narrow step(surfaces) face_calls::GetSurfaceFromDc)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::RestoreAllSurfaces", narrow pure(surfaces) sake_ddraw_core::directdraw::restore_all_surfaces)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::TestCooperativeLevel", narrow pure(surfaces) directdraw::test_cooperative_level)),
        Slot::Api(api!(Ddraw, "IDirectDraw4::GetDeviceIdentifier", narrow pure(surfaces) directdraw::get_device_identifier)),
    ],
};

/// IDirectDrawPalette。
pub static IDIRECTDRAWPALETTE: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawPalette",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::QueryInterface", narrow pure(surfaces) pal_calls::query_interface_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetCaps", narrow pure(surfaces) pal_calls::get_caps)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::GetEntries", narrow pure(surfaces) pal_calls::get_entries)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::Initialize", narrow pure(surfaces) pal_calls::initialize_palette)),
        Slot::Api(api!(Ddraw, "IDirectDrawPalette::SetEntries", narrow step(surfaces) palette_effects::SetPaletteEntries)),
    ],
};

/// IDirectDrawClipper。
pub static IDIRECTDRAWCLIPPER: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawClipper",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::QueryInterface", narrow pure(surfaces) clip_calls::query_interface_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetClipList", narrow pure(surfaces) clip_calls::get_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::GetHWnd", narrow pure(surfaces) clip_calls::get_hwnd)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::Initialize", narrow pure(surfaces) clip_calls::initialize_clipper)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::IsClipListChanged", narrow pure(surfaces) clip_calls::is_clip_list_changed)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetClipList", narrow pure(surfaces) clip_calls::set_clip_list)),
        Slot::Api(api!(Ddraw, "IDirectDrawClipper::SetHWnd", narrow step(surfaces) sake_ddraw_core::hosted::SetHwnd)),
    ],
};

/// IDirectDrawGammaControl。面から得る、画面の明るさの表。
pub static IDIRECTDRAWGAMMACONTROL: Interface = Interface {
    module: sake::win::api::Dll::Ddraw,
    name: "IDirectDrawGammaControl",
    slots: &[
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::QueryInterface", narrow step(surfaces) interfaces::QuerySurface)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::AddRef", narrow pure(surfaces) directdraw::add_ref)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::Release", narrow step(surfaces) release_calls::Release)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::GetGammaRamp", narrow pure(surfaces) gamma_calls::get_gamma_ramp)),
        Slot::Api(api!(Ddraw, "IDirectDrawGammaControl::SetGammaRamp", narrow step(surfaces) sake_ddraw_core::effects::Effected<gamma_calls::SetGammaRamp>)),
    ],
};
