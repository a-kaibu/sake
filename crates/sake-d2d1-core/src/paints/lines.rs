//! 線と図形の縁を描く方法 (DrawLine、DrawRectangle、DrawRoundedRectangle、DrawEllipse、DrawGeometry) と、線の縁の作り方の選び方。

use sake_geom::FillRule;
use sake_vector::Refusal;
use sake_vector::figure::{Figure, Outline};
use sake_vector::paint::{Canvas, Placed};
use sake_vector::real::Real;
use sake_vector::stroke::Stroke;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DONE, Painter, Painting, Shaped, drawable_shape, drawn, paint, ready, target};
use crate::cases::{D2d1Case, WRONG_FACTORY};
use crate::drawing::refused;

/// 描画先 `this` の線の書式。`style` が 0 なら書式なし。別の工場の書式は D2DERR_WRONG_FACTORY を覚えて `Err(())`。
fn styled(painting: &mut dyn Painting, this: u32, style: u32) -> Result<Result<Option<Stroke>, ()>, Halt> {
    if style == 0 {
        return Ok(Ok(None));
    }
    let (factory, stroke) = painting.stroke(style).map_err(refused)?;
    let held = target(painting, this).map_err(refused)?;
    if factory != held.factory {
        held.record(WRONG_FACTORY);
        return Ok(Err(()));
    }
    Ok(Ok(Some(stroke)))
}

/// 線の書式を引いて、`plan` の組んだ升をブラシで塗る。
fn lined(
    painting: &mut dyn Painting,
    this: u32,
    (brush, style): (u32, u32),
    plan: impl FnOnce(&Canvas, Option<&Stroke>) -> Result<Vec<Placed>, Refusal>,
) -> Result<Answer, Halt> {
    let Ok(style) = styled(painting, this, style)? else { return DONE };
    paint(painting, this, |painting, canvas| {
        let placed = plan(canvas, style.as_ref()).map_err(D2d1Case::from)?;
        painting.inked(brush, canvas, placed)
    })
}

/// ID2D1RenderTarget::DrawRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシか線の書式でないか、NULL の長方形、測っていない使い方
/// - 後: 書式が無く値が全て有限なら枠を、他は線として縁を塗る @test(sake_d2d1_core::paints::tests::outlines_queue_steps) @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn draw_rectangle(mut painter: Painter<'_>, (this, rect, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Answer, Halt> {
    let Some(rect) = drawn::<4>(&mut painter, this.0, rect, brush.0)? else { return DONE };
    lined(painter.painting, this.0, (brush.0, style.0), |canvas, style| match style {
        Some(_) => canvas.lined(&Figure::of(Outline::rectangle(rect)), width, style),
        None if rect.iter().chain(&canvas.matrix).chain(&[width]).all(|value| value.is_finite()) => canvas.framed(rect, width, FillRule::Winding),
        None => Ok(Vec::new()),
    })
}

/// ID2D1RenderTarget::DrawLine。
///
/// # 契約
/// - 拒む: [`draw_rectangle`] と同じ (長方形は無い)
/// - 後: 線を塗る @test(sake_d2d1_core::paints::tests::outlines_queue_steps) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn draw_line(painter: Painter<'_>, (this, x0, y0, x1, y1, brush, width, style): (ComObject, Real, Real, Real, Real, ComObject, Real, ComObject)) -> Result<Answer, Halt> {
    if !ready(painter.painting, this.0, Some(brush.0)).map_err(refused)? {
        return DONE;
    }
    lined(painter.painting, this.0, (brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::segment([x0, y0], [x1, y1])), width, style))
}

/// ID2D1RenderTarget::DrawRoundedRectangle。
///
/// # 契約
/// - 拒む: [`draw_rectangle`] と同じ
/// - 後: 角の丸い長方形の縁を塗る @test(sake_d2d1_core::paints::tests::outlines_queue_steps) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn draw_rounded_rectangle(mut painter: Painter<'_>, (this, rect, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Answer, Halt> {
    let Some(rounded) = drawn::<6>(&mut painter, this.0, rect, brush.0)? else { return DONE };
    lined(painter.painting, this.0, (brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::rounded(rounded)), width, style))
}

/// ID2D1RenderTarget::DrawEllipse。
///
/// # 契約
/// - 拒む: [`draw_rectangle`] と同じ
/// - 後: 楕円の縁を塗る @test(sake_d2d1_core::paints::tests::outlines_queue_steps) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn draw_ellipse(mut painter: Painter<'_>, (this, ellipse, brush, width, style): (ComObject, Va, ComObject, Real, ComObject)) -> Result<Answer, Halt> {
    let Some(ellipse) = drawn::<4>(&mut painter, this.0, ellipse, brush.0)? else { return DONE };
    lined(painter.painting, this.0, (brush.0, style.0), |canvas, style| canvas.lined(&Figure::of(Outline::ellipse(ellipse)), width, style))
}

/// ID2D1RenderTarget::DrawGeometry。
///
/// # 契約
/// - 拒む: 描画先かブラシか図形か線の書式でないか、測っていない使い方
/// - 後: 図形の縁を塗る。[`drawable_shape`] の描けない図形は描かない @test(sake_d2d1_core::paints::tests::foreign_and_open_shapes_are_recorded) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn draw_geometry(painter: Painter<'_>, (this, geometry, brush, width, style): (ComObject, ComObject, ComObject, Real, ComObject)) -> Result<Answer, Halt> {
    if !ready(painter.painting, this.0, Some(brush.0)).map_err(refused)? {
        return DONE;
    }
    match drawable_shape(painter.painting, Shaped { target: this.0, geometry: geometry.0 }).map_err(refused)? {
        Some(figure) => lined(painter.painting, this.0, (brush.0, style.0), |canvas, style| canvas.lined(&figure, width, style)),
        None => DONE,
    }
}
