//! Direct2D のインターフェイスの仮想関数の表。
//!
//! 並びは Windows SDK の d2d1.h・d2d1_1.h・d2d1_2.h の宣言の順で、guest/d2d.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod targets;

pub use self::targets::{
    ID2D1BITMAP, ID2D1BITMAPRENDERTARGET, ID2D1DEVICE, ID2D1DEVICECONTEXT, ID2D1GDIINTEROPRENDERTARGET,
    ID2D1GRADIENTSTOPCOLLECTION, ID2D1HWNDRENDERTARGET, ID2D1LINEARGRADIENTBRUSH, ID2D1SOLIDCOLORBRUSH,
};
use super::factory::{create_drawing_state_block, create_ellipse_geometry, create_geometry_group, create_path_geometry, create_rectangle_geometry, create_rounded_rectangle_geometry, create_stroke_style, create_transformed_geometry, get_desktop_dpi, get_factory, reload_system_metrics};
use super::geometry::{get_ellipse, get_fill_mode, get_rect, get_rounded_rect, get_source_geometries, get_source_geometry, get_source_geometry_count, get_transform};
use super::object::{add_ref, query_interface, release};
use super::sink::{add_arc, add_bezier, add_beziers, add_line, add_lines, add_quadratic_bezier, add_quadratic_beziers, begin_figure, close, end_figure, get_figure_count, get_segment_count, open, set_fill_mode, set_segment_flags};
use super::style::{get_dash_cap, get_dash_offset, get_dash_style, get_dashes, get_dashes_count, get_description, get_end_cap, get_line_join, get_miter_limit, get_start_cap, get_text_rendering_params, set_description};
use super::target::create_hwnd_render_target;
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// 工場 (ID2D1Factory の 17 個の方法の後に ID2D1Factory1 と ID2D1Factory2 の方法が並ぶ)。
pub static ID2D1FACTORY2: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1Factory2",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Factory2::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::ReloadSystemMetrics", typed reload_system_metrics)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::GetDesktopDpi", typed get_desktop_dpi)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRectangleGeometry", typed create_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRoundedRectangleGeometry", typed create_rounded_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateEllipseGeometry", typed create_ellipse_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateGeometryGroup", typed create_geometry_group)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateTransformedGeometry", typed create_transformed_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry", typed create_path_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle", typed create_stroke_style)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDrawingStateBlock", typed create_drawing_state_block)),
        Slot::Missing("ID2D1Factory2::CreateWicBitmapRenderTarget"),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateHwndRenderTarget", typed create_hwnd_render_target)),
        Slot::Missing("ID2D1Factory2::CreateDxgiSurfaceRenderTarget"),
        Slot::Missing("ID2D1Factory2::CreateDCRenderTarget"),
        Slot::Missing("ID2D1Factory2::CreateDevice"),
        Slot::Missing("ID2D1Factory2::CreateStrokeStyle1"),
        Slot::Missing("ID2D1Factory2::CreatePathGeometry1"),
        Slot::Missing("ID2D1Factory2::CreateDrawingStateBlock1"),
        Slot::Missing("ID2D1Factory2::CreateGdiMetafile"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromStream"),
        Slot::Missing("ID2D1Factory2::RegisterEffectFromString"),
        Slot::Missing("ID2D1Factory2::UnregisterEffect"),
        Slot::Missing("ID2D1Factory2::GetRegisteredEffects"),
        Slot::Missing("ID2D1Factory2::GetEffectProperties"),
        Slot::Missing("ID2D1Factory2::CreateDevice1"),
    ],
};

/// 工場の ID2D1Multithread。
pub static ID2D1MULTITHREAD: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1Multithread",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Multithread::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::Release", typed release)),
        Slot::Missing("ID2D1Multithread::GetMultithreadProtected"),
        Slot::Missing("ID2D1Multithread::Enter"),
        Slot::Missing("ID2D1Multithread::Leave"),
    ],
};

/// 長方形。
pub static ID2D1RECTANGLEGEOMETRY: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1RectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1RectangleGeometry::GetBounds"),
        Slot::Missing("ID2D1RectangleGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1RectangleGeometry::StrokeContainsPoint"),
        Slot::Missing("ID2D1RectangleGeometry::FillContainsPoint"),
        Slot::Missing("ID2D1RectangleGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1RectangleGeometry::Simplify"),
        Slot::Missing("ID2D1RectangleGeometry::Tessellate"),
        Slot::Missing("ID2D1RectangleGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1RectangleGeometry::Outline"),
        Slot::Missing("ID2D1RectangleGeometry::ComputeArea"),
        Slot::Missing("ID2D1RectangleGeometry::ComputeLength"),
        Slot::Missing("ID2D1RectangleGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1RectangleGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetRect", typed get_rect)),
    ],
};

/// 角の丸い長方形。
pub static ID2D1ROUNDEDRECTANGLEGEOMETRY: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1RoundedRectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1RoundedRectangleGeometry::GetBounds"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::StrokeContainsPoint"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::FillContainsPoint"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Simplify"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Tessellate"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Outline"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::ComputeArea"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::ComputeLength"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetRoundedRect", typed get_rounded_rect)),
    ],
};

/// 楕円。
pub static ID2D1ELLIPSEGEOMETRY: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1EllipseGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1EllipseGeometry::GetBounds"),
        Slot::Missing("ID2D1EllipseGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1EllipseGeometry::StrokeContainsPoint"),
        Slot::Missing("ID2D1EllipseGeometry::FillContainsPoint"),
        Slot::Missing("ID2D1EllipseGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1EllipseGeometry::Simplify"),
        Slot::Missing("ID2D1EllipseGeometry::Tessellate"),
        Slot::Missing("ID2D1EllipseGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1EllipseGeometry::Outline"),
        Slot::Missing("ID2D1EllipseGeometry::ComputeArea"),
        Slot::Missing("ID2D1EllipseGeometry::ComputeLength"),
        Slot::Missing("ID2D1EllipseGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1EllipseGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetEllipse", typed get_ellipse)),
    ],
};

/// 図形の集まり。
pub static ID2D1GEOMETRYGROUP: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1GeometryGroup",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1GeometryGroup::GetBounds"),
        Slot::Missing("ID2D1GeometryGroup::GetWidenedBounds"),
        Slot::Missing("ID2D1GeometryGroup::StrokeContainsPoint"),
        Slot::Missing("ID2D1GeometryGroup::FillContainsPoint"),
        Slot::Missing("ID2D1GeometryGroup::CompareWithGeometry"),
        Slot::Missing("ID2D1GeometryGroup::Simplify"),
        Slot::Missing("ID2D1GeometryGroup::Tessellate"),
        Slot::Missing("ID2D1GeometryGroup::CombineWithGeometry"),
        Slot::Missing("ID2D1GeometryGroup::Outline"),
        Slot::Missing("ID2D1GeometryGroup::ComputeArea"),
        Slot::Missing("ID2D1GeometryGroup::ComputeLength"),
        Slot::Missing("ID2D1GeometryGroup::ComputePointAtLength"),
        Slot::Missing("ID2D1GeometryGroup::Widen"),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFillMode", typed get_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometryCount", typed get_source_geometry_count)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometries", typed get_source_geometries)),
    ],
};

/// 変換した図形。
pub static ID2D1TRANSFORMEDGEOMETRY: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1TransformedGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1TransformedGeometry::GetBounds"),
        Slot::Missing("ID2D1TransformedGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1TransformedGeometry::StrokeContainsPoint"),
        Slot::Missing("ID2D1TransformedGeometry::FillContainsPoint"),
        Slot::Missing("ID2D1TransformedGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1TransformedGeometry::Simplify"),
        Slot::Missing("ID2D1TransformedGeometry::Tessellate"),
        Slot::Missing("ID2D1TransformedGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1TransformedGeometry::Outline"),
        Slot::Missing("ID2D1TransformedGeometry::ComputeArea"),
        Slot::Missing("ID2D1TransformedGeometry::ComputeLength"),
        Slot::Missing("ID2D1TransformedGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1TransformedGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetSourceGeometry", typed get_source_geometry)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetTransform", typed get_transform)),
    ],
};

/// 道。
pub static ID2D1PATHGEOMETRY1: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1PathGeometry1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFactory", typed get_factory)),
        Slot::Missing("ID2D1PathGeometry1::GetBounds"),
        Slot::Missing("ID2D1PathGeometry1::GetWidenedBounds"),
        Slot::Missing("ID2D1PathGeometry1::StrokeContainsPoint"),
        Slot::Missing("ID2D1PathGeometry1::FillContainsPoint"),
        Slot::Missing("ID2D1PathGeometry1::CompareWithGeometry"),
        Slot::Missing("ID2D1PathGeometry1::Simplify"),
        Slot::Missing("ID2D1PathGeometry1::Tessellate"),
        Slot::Missing("ID2D1PathGeometry1::CombineWithGeometry"),
        Slot::Missing("ID2D1PathGeometry1::Outline"),
        Slot::Missing("ID2D1PathGeometry1::ComputeArea"),
        Slot::Missing("ID2D1PathGeometry1::ComputeLength"),
        Slot::Missing("ID2D1PathGeometry1::ComputePointAtLength"),
        Slot::Missing("ID2D1PathGeometry1::Widen"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Open", typed open)),
        Slot::Missing("ID2D1PathGeometry1::Stream"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetSegmentCount", typed get_segment_count)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFigureCount", typed get_figure_count)),
        Slot::Missing("ID2D1PathGeometry1::ComputePointAndSegmentAtLength"),
    ],
};

/// 道の口。
pub static ID2D1GEOMETRYSINK: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1GeometrySink",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetFillMode", typed set_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetSegmentFlags", typed set_segment_flags)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::BeginFigure", typed begin_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLines", typed add_lines)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBeziers", typed add_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::EndFigure", typed end_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Close", typed close)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLine", typed add_line)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBezier", typed add_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBezier", typed add_quadratic_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBeziers", typed add_quadratic_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddArc", typed add_arc)),
    ],
};

/// 線の書式。
pub static ID2D1STROKESTYLE1: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1StrokeStyle1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetFactory", typed get_factory)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetStartCap", typed get_start_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetEndCap", typed get_end_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashCap", typed get_dash_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetMiterLimit", typed get_miter_limit)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetLineJoin", typed get_line_join)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashOffset", typed get_dash_offset)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashStyle", typed get_dash_style)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashesCount", typed get_dashes_count)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashes", typed get_dashes)),
        Slot::Missing("ID2D1StrokeStyle1::GetStrokeTransformType"),
    ],
};

/// 描画の状態。
pub static ID2D1DRAWINGSTATEBLOCK1: Interface = Interface {
    module: crate::win::api::Dll::D2d1,
    name: "ID2D1DrawingStateBlock1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::QueryInterface", typed query_interface)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::AddRef", typed add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::Release", typed release)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetFactory", typed get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetDescription", typed get_description)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetDescription", typed set_description)),
        Slot::Missing("ID2D1DrawingStateBlock1::SetTextRenderingParams"),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetTextRenderingParams", typed get_text_rendering_params)),
        Slot::Missing("ID2D1DrawingStateBlock1::GetDescription1"),
        Slot::Missing("ID2D1DrawingStateBlock1::SetDescription1"),
    ],
};
