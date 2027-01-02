//! GDI+ の塗り・線・絵を描く関数の表。処理は [`sake_gdiplus_core::paint`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::paint::{State, calls, ellipse, filled, curves, outlines, pies, picture, polygon, regions, splines};

use sake_gdi32::Gdi;
use sake_gdiplus_core::text::Hint;

use crate::Gdiplus;
use crate::objects::Drawn;

/// 描く・文章・ビットマップの関数が分けて借りる物。
pub(super) struct Lent<'a> {
    pub(super) image: sake_gdiplus_core::image::calls::State<'a>,
    pub(super) tables: Drawn<'a>,
    pub(super) system_hint: &'a mut Option<Hint>,
    pub(super) gdi: &'a mut Gdi,
    /// user32 の状態。
    pub user: &'a mut sake_user32::User,
}

/// 文脈から、絵の状態と描くのに使う表と GDI を借りる。
pub(super) fn lent<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> Lent<'a> {
    let process = ctx.process();
    let (gdiplus, under, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (shelf, tables) = gdiplus.objects.drawing_shelf();
    let image = sake_gdiplus_core::image::calls::State { running, pixels: &mut gdiplus.pixels, made: shelf.made, graphics: shelf.graphics, images: shelf.images, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) };
    Lent { image, tables, system_hint: &mut gdiplus.system_hint, gdi: &mut under.gdi, user: &mut under.user }
}

/// 描く関数が借りる状態。
pub(super) fn painting<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> State<'a> {
    let Lent { image, tables, gdi, system_hint: _, user: _ } = lent(ctx);
    State { image, brushes: tables.brushes, pens: tables.pens, attributes: tables.attributes, paths: tables.paths, regions: tables.regions, gdi }
}

/// 塗り・線・絵の関数。
pub static APIS: [Api; 61] = [
    api!(Gdiplus, "GdipDrawLineI", narrow step(painting) outlines::DrawLineI),
    api!(Gdiplus, "GdipFillRectangle", narrow step(painting) calls::FillRectangle),
    api!(Gdiplus, "GdipGraphicsClear", narrow step(painting) calls::GraphicsClear),
    api!(Gdiplus, "GdipFillEllipse", narrow step(painting) ellipse::FillEllipse),
    api!(Gdiplus, "GdipFillEllipseI", narrow step(painting) ellipse::FillEllipseI),
    api!(Gdiplus, "GdipDrawLine", narrow step(painting) outlines::DrawLine),
    api!(Gdiplus, "GdipDrawLines", narrow step(painting) outlines::DrawLines),
    api!(Gdiplus, "GdipDrawLinesI", narrow step(painting) outlines::DrawLinesI),
    api!(Gdiplus, "GdipDrawPolygon", narrow step(painting) outlines::DrawPolygon),
    api!(Gdiplus, "GdipDrawPolygonI", narrow step(painting) outlines::DrawPolygonI),
    api!(Gdiplus, "GdipDrawRectangle", narrow step(painting) outlines::DrawRectangle),
    api!(Gdiplus, "GdipDrawRectangleI", narrow step(painting) outlines::DrawRectangleI),
    api!(Gdiplus, "GdipDrawRectangles", narrow step(painting) outlines::DrawRectangles),
    api!(Gdiplus, "GdipDrawRectanglesI", narrow step(painting) outlines::DrawRectanglesI),
    api!(Gdiplus, "GdipDrawEllipse", narrow step(painting) curves::DrawEllipse),
    api!(Gdiplus, "GdipDrawEllipseI", narrow step(painting) curves::DrawEllipseI),
    api!(Gdiplus, "GdipDrawBezier", narrow step(painting) curves::DrawBezier),
    api!(Gdiplus, "GdipDrawPath", narrow step(painting) curves::DrawPath),
    api!(Gdiplus, "GdipDrawBeziers", narrow step(painting) curves::DrawBeziers),
    api!(Gdiplus, "GdipDrawBeziersI", narrow step(painting) curves::DrawBeziersI),
    api!(Gdiplus, "GdipFillRectangles", narrow step(painting) calls::FillRectangles),
    api!(Gdiplus, "GdipFillRectanglesI", narrow step(painting) calls::FillRectanglesI),
    api!(Gdiplus, "GdipDrawArc", narrow step(painting) pies::DrawArc),
    api!(Gdiplus, "GdipDrawArcI", narrow step(painting) pies::DrawArcI),
    api!(Gdiplus, "GdipDrawPie", narrow step(painting) pies::DrawPie),
    api!(Gdiplus, "GdipDrawPieI", narrow step(painting) pies::DrawPieI),
    api!(Gdiplus, "GdipFillPie", narrow step(painting) pies::FillPie),
    api!(Gdiplus, "GdipFillPieI", narrow step(painting) pies::FillPieI),
    api!(Gdiplus, "GdipFillPath", narrow step(painting) filled::FillPath),
    api!(Gdiplus, "GdipFillPolygon", narrow step(painting) polygon::FillPolygon),
    api!(Gdiplus, "GdipFillPolygonI", narrow step(painting) polygon::FillPolygonI),
    api!(Gdiplus, "GdipFillPolygon2", narrow step(painting) polygon::FillPolygon2),
    api!(Gdiplus, "GdipFillPolygon2I", narrow step(painting) polygon::FillPolygon2I),
    api!(Gdiplus, "GdipFillRectangleI", narrow step(painting) calls::FillRectangleI),
    api!(Gdiplus, "GdipGetImageThumbnail", narrow step(painting) picture::thumbnail::Thumbnail),
    api!(Gdiplus, "GdipDrawImage", narrow step(painting) picture::calls::DrawImage),
    api!(Gdiplus, "GdipDrawImageI", narrow step(painting) picture::calls::DrawImageI),
    api!(Gdiplus, "GdipDrawImageRect", narrow step(painting) picture::calls::DrawImageRect),
    api!(Gdiplus, "GdipDrawImageRectI", narrow step(painting) picture::calls::DrawImageRectI),
    api!(Gdiplus, "GdipDrawImageRectRect", narrow step(painting) picture::calls::DrawImageRectRect),
    api!(Gdiplus, "GdipDrawImageRectRectI", narrow step(painting) picture::calls::DrawImageRectRectI),
    api!(Gdiplus, "GdipDrawImagePoints", narrow step(painting) picture::calls::DrawImagePoints),
    api!(Gdiplus, "GdipDrawImagePointsI", narrow step(painting) picture::calls::DrawImagePointsI),
    api!(Gdiplus, "GdipFillRegion", narrow step(painting) regions::FillRegion),
    api!(Gdiplus, "GdipDrawCurve", narrow step(painting) splines::DrawCurve),
    api!(Gdiplus, "GdipDrawCurve2", narrow step(painting) splines::DrawCurve2),
    api!(Gdiplus, "GdipDrawCurve3", narrow step(painting) splines::DrawCurve3),
    api!(Gdiplus, "GdipDrawClosedCurve", narrow step(painting) splines::DrawClosedCurve),
    api!(Gdiplus, "GdipDrawClosedCurve2", narrow step(painting) splines::DrawClosedCurve2),
    api!(Gdiplus, "GdipFillClosedCurve", narrow step(painting) splines::FillClosedCurve),
    api!(Gdiplus, "GdipFillClosedCurve2", narrow step(painting) splines::FillClosedCurve2),
    api!(Gdiplus, "GdipDrawCurveI", narrow step(painting) splines::DrawCurveI),
    api!(Gdiplus, "GdipDrawCurve2I", narrow step(painting) splines::DrawCurve2I),
    api!(Gdiplus, "GdipDrawCurve3I", narrow step(painting) splines::DrawCurve3I),
    api!(Gdiplus, "GdipDrawClosedCurveI", narrow step(painting) splines::DrawClosedCurveI),
    api!(Gdiplus, "GdipDrawClosedCurve2I", narrow step(painting) splines::DrawClosedCurve2I),
    api!(Gdiplus, "GdipFillClosedCurveI", narrow step(painting) splines::FillClosedCurveI),
    api!(Gdiplus, "GdipFillClosedCurve2I", narrow step(painting) splines::FillClosedCurve2I),
    api!(Gdiplus, "GdipDrawImagePointRect", narrow step(painting) picture::calls::DrawImagePointRect),
    api!(Gdiplus, "GdipDrawImagePointsRect", narrow step(painting) picture::calls::DrawImagePointsRect),
    api!(Gdiplus, "GdipDrawImagePointsRectI", narrow step(painting) picture::calls::DrawImagePointsRectI),
];
