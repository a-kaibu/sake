//! 工場の仮想関数の表。並びの約束は [`super::super`] と同じ。

use crate::d2d1::dc::create_dc_render_target;
use crate::d2d1::wictarget::create_wic_render_target;
use crate::d2d1::device::create_device;
use crate::d2d1::factory::{create_drawing_state_block, create_ellipse_geometry, create_geometry_group, create_path_geometry, create_rectangle_geometry, create_rounded_rectangle_geometry, create_stroke_style, create_stroke_style1, create_transformed_geometry, get_desktop_dpi, reload_system_metrics};
use crate::d2d1::object::{add_ref, query_interface, release};
use crate::d2d1::straight::create_surface_target;
use crate::d2d1::window::create_hwnd_render_target;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// 工場 (ID2D1Factory の 17 個の方法の後に ID2D1Factory1 と ID2D1Factory2 の方法が並ぶ)。
pub static ID2D1FACTORY2: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Factory2",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Factory2::QueryInterface", portable query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::AddRef", portable add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::Release", portable release)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::ReloadSystemMetrics", portable reload_system_metrics)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::GetDesktopDpi", portable get_desktop_dpi)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRectangleGeometry", create_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRoundedRectangleGeometry", create_rounded_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateEllipseGeometry", create_ellipse_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateGeometryGroup", create_geometry_group)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateTransformedGeometry", create_transformed_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry", create_path_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle", create_stroke_style)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDrawingStateBlock", create_drawing_state_block)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateWicBitmapRenderTarget", create_wic_render_target)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateHwndRenderTarget", create_hwnd_render_target)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDxgiSurfaceRenderTarget", create_surface_target)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDCRenderTarget", create_dc_render_target)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle1", create_stroke_style1)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry1", create_path_geometry)),
        Slot::Missing("ID2D1Factory2::CreateDrawingStateBlock1"),
        Slot::Missing("ID2D1Factory2::CreateGdiMetafile"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromStream"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromString"),
        Slot::Missing("ID2D1Factory2::UnregisterEffect"),
        Slot::Missing("ID2D1Factory2::GetRegisteredEffects"),
        Slot::Missing("ID2D1Factory2::GetEffectProperties"),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice1", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice2", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice3", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice4", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice5", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice6", create_device)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice7", create_device)),
    ],
};
