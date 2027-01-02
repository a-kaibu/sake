//! GDI+ の道 (GpPath) の 17 個の関数。
//!
//! 処理は [`sake_gdiplus_core::path::calls`] にある。ここは表の行と、実行の文脈から状態を借りる関数だけを持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::paint;
use sake_gdiplus_core::path::{bounds, calls, edit};

use crate::paint::painting;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::path::Path;

/// 道の関数が借りる状態。
fn paths<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, paths) = gdiplus.objects.path_shelf();
    calls::State { running, made, paths, guest: Guest::new(env, process) }
}

/// 道の範囲の関数が借りる状態。
fn bounded<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> bounds::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let (paths, matrices) = gdiplus.objects.bounds_shelf();
    bounds::State { paths, matrices, guest: Guest::new(env, process) }
}

/// 道の関数。
pub static APIS: [Api; 50] = [
    api!(Gdiplus, "GdipGetPathWorldBounds", narrow pure(bounded) bounds::get_path_world_bounds),
    api!(Gdiplus, "GdipAddPathEllipse", narrow pure(paths) calls::add_path_ellipse),
    api!(Gdiplus, "GdipAddPathEllipseI", narrow pure(paths) calls::add_path_ellipse_i),
    api!(Gdiplus, "GdipAddPathPolygon", narrow pure(paths) calls::add_path_polygon),
    api!(Gdiplus, "GdipAddPathPolygonI", narrow pure(paths) calls::add_path_polygon_i),
    api!(Gdiplus, "GdipAddPathRectangles", narrow pure(paths) calls::add_path_rectangles),
    api!(Gdiplus, "GdipAddPathRectanglesI", narrow pure(paths) calls::add_path_rectangles_i),
    api!(Gdiplus, "GdipAddPathRectangle", narrow pure(paths) calls::add_path_rectangle),
    api!(Gdiplus, "GdipAddPathRectangleI", narrow pure(paths) calls::add_path_rectangle_i),
    api!(Gdiplus, "GdipStartPathFigure", narrow pure(paths) calls::start_path_figure),
    api!(Gdiplus, "GdipClosePathFigure", narrow pure(paths) calls::close_path_figure),
    api!(Gdiplus, "GdipClosePathFigures", narrow pure(paths) calls::close_path_figures),
    api!(Gdiplus, "GdipAddPathLine", narrow pure(paths) calls::add_path_line),
    api!(Gdiplus, "GdipAddPathLineI", narrow pure(paths) calls::add_path_line_i),
    api!(Gdiplus, "GdipAddPathLine2", narrow pure(paths) calls::add_path_line2),
    api!(Gdiplus, "GdipAddPathLine2I", narrow pure(paths) calls::add_path_line2_i),
    api!(Gdiplus, "GdipAddPathCurve", narrow pure(paths) calls::add_path_curve),
    api!(Gdiplus, "GdipAddPathCurveI", narrow pure(paths) calls::add_path_curve_i),
    api!(Gdiplus, "GdipAddPathCurve2", narrow pure(paths) calls::add_path_curve2),
    api!(Gdiplus, "GdipAddPathCurve2I", narrow pure(paths) calls::add_path_curve2_i),
    api!(Gdiplus, "GdipAddPathCurve3", narrow pure(paths) calls::add_path_curve3),
    api!(Gdiplus, "GdipAddPathCurve3I", narrow pure(paths) calls::add_path_curve3_i),
    api!(Gdiplus, "GdipAddPathClosedCurve", narrow pure(paths) calls::add_path_closed_curve),
    api!(Gdiplus, "GdipAddPathClosedCurveI", narrow pure(paths) calls::add_path_closed_curve_i),
    api!(Gdiplus, "GdipAddPathClosedCurve2", narrow pure(paths) calls::add_path_closed_curve2),
    api!(Gdiplus, "GdipAddPathClosedCurve2I", narrow pure(paths) calls::add_path_closed_curve2_i),
    api!(Gdiplus, "GdipAddPathBezier", narrow pure(paths) calls::add_path_bezier),
    api!(Gdiplus, "GdipAddPathBezierI", narrow pure(paths) calls::add_path_bezier_i),
    api!(Gdiplus, "GdipAddPathBeziers", narrow pure(paths) calls::add_path_beziers),
    api!(Gdiplus, "GdipAddPathBeziersI", narrow pure(paths) calls::add_path_beziers_i),
    api!(Gdiplus, "GdipAddPathArc", narrow pure(paths) calls::add_path_arc),
    api!(Gdiplus, "GdipAddPathArcI", narrow pure(paths) calls::add_path_arc_i),
    api!(Gdiplus, "GdipAddPathPie", narrow pure(paths) calls::add_path_pie),
    api!(Gdiplus, "GdipAddPathPieI", narrow pure(paths) calls::add_path_pie_i),
    api!(Gdiplus, "GdipClonePath", narrow pure(paths) calls::clone_path),
    api!(Gdiplus, "GdipCreatePath", narrow pure(paths) calls::create_path),
    api!(Gdiplus, "GdipCreatePath2", narrow pure(paths) calls::create_path2),
    api!(Gdiplus, "GdipCreatePath2I", narrow pure(paths) calls::create_path2i),
    api!(Gdiplus, "GdipDeletePath", narrow pure(paths) calls::delete_path),
    api!(Gdiplus, "GdipGetPathFillMode", narrow pure(paths) calls::get_path_fill_mode),
    api!(Gdiplus, "GdipAddPathPath", narrow pure(paths) edit::add_path_path),
    api!(Gdiplus, "GdipGetPathLastPoint", narrow pure(paths) edit::get_path_last_point),
    api!(Gdiplus, "GdipReversePath", narrow pure(paths) edit::reverse_path),
    api!(Gdiplus, "GdipIsVisiblePathPoint", narrow pure(painting) paint::visible::is_visible_path_point),
    api!(Gdiplus, "GdipIsVisiblePathPointI", narrow pure(painting) paint::visible::is_visible_path_point_i),
    api!(Gdiplus, "GdipGetPathPoints", narrow pure(paths) calls::get_path_points),
    api!(Gdiplus, "GdipGetPathTypes", narrow pure(paths) calls::get_path_types),
    api!(Gdiplus, "GdipGetPointCount", narrow pure(paths) calls::get_point_count),
    api!(Gdiplus, "GdipResetPath", narrow pure(paths) calls::reset_path),
    api!(Gdiplus, "GdipSetPathFillMode", narrow pure(paths) calls::set_path_fill_mode),
];
