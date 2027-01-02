//! ジオメトリと線の形の仮想関数の表。

use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use sake_d2d1_core::made::OpenSink;
use crate::d2d1::figures::figures;
use sake_d2d1_core::figures as calls;
use crate::d2d1::sink::sinks;
use sake_d2d1_core::sink as sink_calls;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// 長方形。
pub static ID2D1RECTANGLEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1RectangleGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1RectangleGeometry::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1RectangleGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1RectangleGeometry::Simplify"),
        Slot::Missing("ID2D1RectangleGeometry::Tessellate"),
        Slot::Missing("ID2D1RectangleGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1RectangleGeometry::Outline"),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1RectangleGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1RectangleGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1RectangleGeometry::GetRect", narrow pure(figures) calls::get_rect)),
    ],
};

/// 角の丸い長方形。
pub static ID2D1ROUNDEDRECTANGLEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RoundedRectangleGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1RoundedRectangleGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1RoundedRectangleGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Simplify"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Tessellate"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Outline"),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1RoundedRectangleGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1RoundedRectangleGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1RoundedRectangleGeometry::GetRoundedRect", narrow pure(figures) calls::get_rounded_rect)),
    ],
};

/// 楕円。
pub static ID2D1ELLIPSEGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1EllipseGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1EllipseGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1EllipseGeometry::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1EllipseGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1EllipseGeometry::Simplify"),
        Slot::Missing("ID2D1EllipseGeometry::Tessellate"),
        Slot::Missing("ID2D1EllipseGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1EllipseGeometry::Outline"),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1EllipseGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1EllipseGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1EllipseGeometry::GetEllipse", narrow pure(figures) calls::get_ellipse)),
    ],
};

/// 図形の集まり。
pub static ID2D1GEOMETRYGROUP: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GeometryGroup",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1GeometryGroup::GetWidenedBounds"),
        Slot::Missing("ID2D1GeometryGroup::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1GeometryGroup::CompareWithGeometry"),
        Slot::Missing("ID2D1GeometryGroup::Simplify"),
        Slot::Missing("ID2D1GeometryGroup::Tessellate"),
        Slot::Missing("ID2D1GeometryGroup::CombineWithGeometry"),
        Slot::Missing("ID2D1GeometryGroup::Outline"),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1GeometryGroup::ComputePointAtLength"),
        Slot::Missing("ID2D1GeometryGroup::Widen"),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetFillMode", narrow pure(figures) calls::get_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometryCount", narrow pure(figures) calls::get_source_geometry_count)),
        Slot::Api(api!(D2d1, "ID2D1GeometryGroup::GetSourceGeometries", narrow pure(figures) calls::get_source_geometries)),
    ],
};

/// 変換した図形。
pub static ID2D1TRANSFORMEDGEOMETRY: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1TransformedGeometry",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1TransformedGeometry::GetWidenedBounds"),
        Slot::Missing("ID2D1TransformedGeometry::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1TransformedGeometry::CompareWithGeometry"),
        Slot::Missing("ID2D1TransformedGeometry::Simplify"),
        Slot::Missing("ID2D1TransformedGeometry::Tessellate"),
        Slot::Missing("ID2D1TransformedGeometry::CombineWithGeometry"),
        Slot::Missing("ID2D1TransformedGeometry::Outline"),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1TransformedGeometry::ComputePointAtLength"),
        Slot::Missing("ID2D1TransformedGeometry::Widen"),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetSourceGeometry", narrow pure(figures) calls::get_source_geometry)),
        Slot::Api(api!(D2d1, "ID2D1TransformedGeometry::GetTransform", narrow pure(figures) calls::get_transform)),
    ],
};

/// 道。
pub static ID2D1PATHGEOMETRY1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1PathGeometry1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetBounds", narrow pure(figures) calls::get_bounds)),
        Slot::Missing("ID2D1PathGeometry1::GetWidenedBounds"),
        Slot::Missing("ID2D1PathGeometry1::StrokeContainsPoint"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::FillContainsPoint", narrow pure(figures) calls::fill_contains_point)),
        Slot::Missing("ID2D1PathGeometry1::CompareWithGeometry"),
        Slot::Missing("ID2D1PathGeometry1::Simplify"),
        Slot::Missing("ID2D1PathGeometry1::Tessellate"),
        Slot::Missing("ID2D1PathGeometry1::CombineWithGeometry"),
        Slot::Missing("ID2D1PathGeometry1::Outline"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::ComputeArea", narrow pure(figures) calls::compute_area)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::ComputeLength", narrow pure(figures) calls::compute_length)),
        Slot::Missing("ID2D1PathGeometry1::ComputePointAtLength"),
        Slot::Missing("ID2D1PathGeometry1::Widen"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::Open", narrow step(sinks) OpenSink)),
        Slot::Missing("ID2D1PathGeometry1::Stream"),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetSegmentCount", narrow pure(sinks) sink_calls::get_segment_count)),
        Slot::Api(api!(D2d1, "ID2D1PathGeometry1::GetFigureCount", narrow pure(sinks) sink_calls::get_figure_count)),
        Slot::Missing("ID2D1PathGeometry1::ComputePointAndSegmentAtLength"),
    ],
};

/// 道の口。
pub static ID2D1GEOMETRYSINK: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GeometrySink",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetFillMode", narrow pure(sinks) sink_calls::set_fill_mode)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::SetSegmentFlags", narrow pure(sinks) sink_calls::set_segment_flags)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::BeginFigure", narrow pure(sinks) sink_calls::begin_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLines", narrow pure(sinks) sink_calls::add_lines)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBeziers", narrow pure(sinks) sink_calls::add_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::EndFigure", narrow pure(sinks) sink_calls::end_figure)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::Close", narrow pure(sinks) sink_calls::close)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddLine", narrow pure(sinks) sink_calls::add_line)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddBezier", narrow pure(sinks) sink_calls::add_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBezier", narrow pure(sinks) sink_calls::add_quadratic_bezier)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddQuadraticBeziers", narrow pure(sinks) sink_calls::add_quadratic_beziers)),
        Slot::Api(api!(D2d1, "ID2D1GeometrySink::AddArc", narrow pure(sinks) sink_calls::add_arc)),
    ],
};

/// 線の書式。
pub static ID2D1STROKESTYLE1: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1StrokeStyle1",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::QueryInterface", step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::Release", step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetStartCap", narrow pure(figures) calls::get_start_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetEndCap", narrow pure(figures) calls::get_end_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashCap", narrow pure(figures) calls::get_dash_cap)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetMiterLimit", narrow pure(figures) calls::get_miter_limit)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetLineJoin", narrow pure(figures) calls::get_line_join)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashOffset", narrow pure(figures) calls::get_dash_offset)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashStyle", narrow pure(figures) calls::get_dash_style)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashesCount", narrow pure(figures) calls::get_dashes_count)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetDashes", narrow pure(figures) calls::get_dashes)),
        Slot::Api(api!(D2d1, "ID2D1StrokeStyle1::GetStrokeTransformType", narrow pure(figures) calls::get_transform_type)),
    ],
};
