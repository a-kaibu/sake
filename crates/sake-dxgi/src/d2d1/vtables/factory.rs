//! 工場の仮想関数の表。並びの約束は [`super::super`] と同じ。

use crate::d2d1::window::hosted;
use sake_d2d1_core::hosted::{CreateHwndRenderTarget, CreateDcRenderTarget};
use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use sake_d2d1_core::wictarget::CreateWicRenderTarget;
use sake_d2d1_core::made::CreateDevice;
use sake_d2d1_core::made::{CreateDrawingStateBlock, CreateDrawingStateBlock1, get_desktop_dpi, reload_system_metrics};
use crate::d2d1::surface::surfacing;
use sake_d2d1_core::surfaces::CreateSurfaceTarget;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::made::shaper;
use sake_d2d1_core::made::{CreateRectangleGeometry, CreateRoundedRectangleGeometry, CreateEllipseGeometry, CreateGeometryGroup, CreateTransformedGeometry, CreatePathGeometry, CreateStrokeStyle, CreateStrokeStyle1};

/// 工場 (ID2D1Factory の 17 個の方法の後に ID2D1Factory1 と ID2D1Factory2 の方法が並ぶ)。
pub static ID2D1FACTORY2: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Factory2",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Factory2::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::ReloadSystemMetrics", pure(shaper) reload_system_metrics)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::GetDesktopDpi", pure(shaper) get_desktop_dpi)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRectangleGeometry", step(shaper) CreateRectangleGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRoundedRectangleGeometry", step(shaper) CreateRoundedRectangleGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateEllipseGeometry", step(shaper) CreateEllipseGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateGeometryGroup", step(shaper) CreateGeometryGroup)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateTransformedGeometry", step(shaper) CreateTransformedGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry", step(shaper) CreatePathGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle", step(shaper) CreateStrokeStyle)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDrawingStateBlock", narrow step(shaper) CreateDrawingStateBlock)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateWicBitmapRenderTarget", narrow step(shaper) CreateWicRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateHwndRenderTarget", narrow step(hosted) CreateHwndRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDxgiSurfaceRenderTarget", narrow step(surfacing) CreateSurfaceTarget)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDCRenderTarget", narrow step(hosted) CreateDcRenderTarget)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle1", step(shaper) CreateStrokeStyle1)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry1", step(shaper) CreatePathGeometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDrawingStateBlock1", narrow step(shaper) CreateDrawingStateBlock1)),
        Slot::Missing("ID2D1Factory2::CreateGdiMetafile"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromStream"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromString"),
        Slot::Missing("ID2D1Factory2::UnregisterEffect"),
        Slot::Missing("ID2D1Factory2::GetRegisteredEffects"),
        Slot::Missing("ID2D1Factory2::GetEffectProperties"),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice1", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice2", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice3", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice4", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice5", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice6", narrow step(shaper) CreateDevice)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDevice7", narrow step(shaper) CreateDevice)),
    ],
};
