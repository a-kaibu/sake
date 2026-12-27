//! Direct2D のインターフェイスの仮想関数の表。
//!
//! 並びは Windows SDK の d2d1.h・d2d1_1.h・d2d1_2.h の宣言の順で、guest/d2d.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

mod targets;

pub use self::targets::{
    ID2D1BITMAP, ID2D1BITMAPRENDERTARGET, ID2D1DEVICE, ID2D1DEVICECONTEXT, ID2D1GDIINTEROPRENDERTARGET,
    ID2D1DCRENDERTARGET, ID2D1GRADIENTSTOPCOLLECTION, ID2D1HWNDRENDERTARGET, ID2D1LINEARGRADIENTBRUSH, ID2D1SOLIDCOLORBRUSH,
};
use super::dc::create_dc_render_target;
use super::device::create_device;
use super::factory::{create_drawing_state_block, create_ellipse_geometry, create_geometry_group, create_path_geometry, create_rectangle_geometry, create_rounded_rectangle_geometry, create_stroke_style, create_stroke_style1, create_transformed_geometry, get_desktop_dpi, get_factory, reload_system_metrics};
use super::layout::{current_transform, draw_strikethrough, draw_underline, pixels_per_dip, query_renderer, renderer_glyph_run, snapping_disabled};
use super::geometry::{get_ellipse, get_fill_mode, get_rect, get_rounded_rect, get_source_geometries, get_source_geometry, get_source_geometry_count, get_transform};
use super::object::{add_ref, query_interface, release};
use super::sink::{add_arc, add_bezier, add_beziers, add_line, add_lines, add_quadratic_bezier, add_quadratic_beziers, begin_figure, close, end_figure, get_figure_count, get_segment_count, open, set_fill_mode, set_segment_flags};
use super::straight::create_surface_target;
use super::style::{get_dash_cap, get_dash_offset, get_dash_style, get_dashes, get_dashes_count, get_description, get_end_cap, get_line_join, get_miter_limit, get_start_cap, get_text_rendering_params, get_transform_type, set_block_params, set_description};
use super::target::create_hwnd_render_target;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// DrawText と DrawTextLayout がレイアウトに渡す描き手 (IDWritePixelSnapping の後に IDWriteTextRenderer の方法が並ぶ)。
pub static IDWRITETEXTRENDERER: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "IDWriteTextRenderer",
    slots: &[
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::QueryInterface", query_renderer)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::Release", release)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::IsPixelSnappingDisabled", snapping_disabled)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::GetCurrentTransform", current_transform)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::GetPixelsPerDip", pixels_per_dip)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawGlyphRun", renderer_glyph_run)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawUnderline", draw_underline)),
        Slot::Api(api!(D2d1, "IDWriteTextRenderer::DrawStrikethrough", draw_strikethrough)),
        Slot::Missing("IDWriteTextRenderer::DrawInlineObject"),
    ],
};

/// 工場 (ID2D1Factory の 17 個の方法の後に ID2D1Factory1 と ID2D1Factory2 の方法が並ぶ)。
pub static ID2D1FACTORY2: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Factory2",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Factory2::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::ReloadSystemMetrics", reload_system_metrics)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::GetDesktopDpi", get_desktop_dpi)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRectangleGeometry", create_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateRoundedRectangleGeometry", create_rounded_rectangle_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateEllipseGeometry", create_ellipse_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateGeometryGroup", create_geometry_group)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateTransformedGeometry", create_transformed_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreatePathGeometry", create_path_geometry)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateStrokeStyle", create_stroke_style)),
        Slot::Api(api!(D2d1, "ID2D1Factory2::CreateDrawingStateBlock", create_drawing_state_block)),
        Slot::Missing("ID2D1Factory2::CreateWicBitmapRenderTarget"),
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

/// 工場の ID2D1Multithread。
pub static ID2D1MULTITHREAD: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Multithread",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Multithread::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Multithread::Release", release)),
        Slot::Missing("ID2D1Multithread::GetMultithreadProtected"),
        Slot::Missing("ID2D1Multithread::Enter"),
        Slot::Missing("ID2D1Multithread::Leave"),
    ],
};

/// 長方形。
pub static ID2D1RECTANGLEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetRect", get_rect)),
    ],
};

/// 角の丸い長方形。
pub static ID2D1ROUNDEDRECTANGLEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RoundedRectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetRoundedRect", get_rounded_rect)),
    ],
};

/// 楕円。
pub static ID2D1ELLIPSEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1EllipseGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetEllipse", get_ellipse)),
    ],
};

/// 図形の集まり。
pub static ID2D1GEOMETRYGROUP: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GeometryGroup",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFillMode", get_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometryCount", get_source_geometry_count)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometries", get_source_geometries)),
    ],
};

/// 変換した図形。
pub static ID2D1TRANSFORMEDGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1TransformedGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetSourceGeometry", get_source_geometry)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetTransform", get_transform)),
    ],
};

/// 道。
pub static ID2D1PATHGEOMETRY1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1PathGeometry1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFactory", get_factory)),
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
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Open", open)),
        Slot::Missing("ID2D1PathGeometry1::Stream"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetSegmentCount", get_segment_count)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFigureCount", get_figure_count)),
        Slot::Missing("ID2D1PathGeometry1::ComputePointAndSegmentAtLength"),
    ],
};

/// 道の口。
pub static ID2D1GEOMETRYSINK: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GeometrySink",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetFillMode", set_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetSegmentFlags", set_segment_flags)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::BeginFigure", begin_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLines", add_lines)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBeziers", add_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::EndFigure", end_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Close", close)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLine", add_line)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBezier", add_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBezier", add_quadratic_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBeziers", add_quadratic_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddArc", add_arc)),
    ],
};

/// 線の書式。
pub static ID2D1STROKESTYLE1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1StrokeStyle1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetFactory", get_factory)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetStartCap", get_start_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetEndCap", get_end_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashCap", get_dash_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetMiterLimit", get_miter_limit)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetLineJoin", get_line_join)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashOffset", get_dash_offset)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashStyle", get_dash_style)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashesCount", get_dashes_count)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashes", get_dashes)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetStrokeTransformType", get_transform_type)),
    ],
};

/// 描画の状態。
pub static ID2D1DRAWINGSTATEBLOCK1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1DrawingStateBlock1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetFactory", get_factory)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetDescription", get_description)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetDescription", set_description)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::SetTextRenderingParams", set_block_params)),
        Slot::Api(api!(D2d1, "ID2D1DrawingStateBlock1::GetTextRenderingParams", get_text_rendering_params)),
        Slot::Missing("ID2D1DrawingStateBlock1::GetDescription1"),
        Slot::Missing("ID2D1DrawingStateBlock1::SetDescription1"),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 22] = [
    &IDWRITETEXTRENDERER,
    &ID2D1FACTORY2,
    &ID2D1MULTITHREAD,
    &ID2D1RECTANGLEGEOMETRY,
    &ID2D1ROUNDEDRECTANGLEGEOMETRY,
    &ID2D1ELLIPSEGEOMETRY,
    &ID2D1GEOMETRYGROUP,
    &ID2D1TRANSFORMEDGEOMETRY,
    &ID2D1PATHGEOMETRY1,
    &ID2D1GEOMETRYSINK,
    &ID2D1STROKESTYLE1,
    &ID2D1DRAWINGSTATEBLOCK1,
    &targets::ID2D1DCRENDERTARGET,
    &targets::ID2D1HWNDRENDERTARGET,
    &targets::ID2D1BITMAPRENDERTARGET,
    &targets::ID2D1BITMAP,
    &targets::ID2D1SOLIDCOLORBRUSH,
    &targets::ID2D1LINEARGRADIENTBRUSH,
    &targets::ID2D1GRADIENTSTOPCOLLECTION,
    &targets::ID2D1DEVICECONTEXT,
    &targets::ID2D1GDIINTEROPRENDERTARGET,
    &targets::ID2D1DEVICE,
];
