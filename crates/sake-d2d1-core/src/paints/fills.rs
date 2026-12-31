//! Clear と Fill*。記録を描く先にした文脈は、描かずに塗りを覚える ([`crate::lists`])。

use sake_vector::blend;
use sake_vector::figure::{Figure, Outline};
use sake_vector::form::IGNORED;
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, Hbitmap};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DONE, INCOMPATIBLE_BRUSHES, Painter, Painting, Shaped, drawable_shape, drawn, paint, ready, target};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::lists::{Recorded, Shape, record, recording};

/// 描画先 `this` が記録を描く先にしていれば、その記録。
fn listing(painting: &mut dyn Painting, this: u32) -> Result<Option<u32>, Halt> {
    Ok(recording(target(painting, this).map_err(refused)?))
}

/// 形 `shape` をブラシ `brush` の色で、描画先 `this` の記録 `list` に覚える。
fn noted(painting: &mut dyn Painting, this: u32, (list, brush): (u32, u32), shape: Shape) -> Result<Answer, Halt> {
    let same = painting.device_of(this) == painting.device_of(brush);
    if !same {
        return Err(refused(D2d1Case::UnmeasuredList));
    }
    let color = painting.colored(brush).map_err(refused)?;
    record(painting, Recorded { target: this, list }, (shape, color))
}

/// 図形 `figure` をブラシ `brush` で塗る。
fn fill(painting: &mut dyn Painting, this: u32, brush: u32, figure: &Figure) -> Result<Answer, Halt> {
    if let Some(list) = listing(painting, this)? {
        return noted(painting, this, (list, brush), Shape::Figure(figure.clone()));
    }
    paint(painting, this, |painting, canvas| {
        let placed = canvas.shape(figure).map_err(D2d1Case::from)?;
        painting.inked(brush, canvas, placed.into_iter().collect())
    })
}

/// ID2D1RenderTarget::Clear。
///
/// # 契約
/// - 拒む: 描画先でないか、描けない形式
/// - 後: 切り抜きの中を色 (NULL なら全て 0) で塗る。透けを見ない描画先は、レイヤーの外では透けを 1 にする @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps) @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dlayer::the_default_host_matches_windows)
pub fn clear(mut painter: Painter<'_>, (this, color): (ComObject, Va)) -> Result<Answer, Halt> {
    let color = if color.get() == 0 { [0; 4] } else { words::<4>(&mut painter.guest, color)? };
    let [red, green, blue, alpha] = color.map(Real::from_bits);
    if let Some(list) = listing(painter.painting, this.0)? {
        return record(painter.painting, Recorded { target: this.0, list }, (Shape::Whole, blend::solid([red, green, blue, alpha], Real::ONE)));
    }
    if !ready(painter.painting, this.0, None).map_err(refused)? {
        return DONE;
    }
    let held = target(painter.painting, this.0).map_err(refused)?;
    // レイヤーの中は透けを持つので、透けを見ない描画先でも色の透けのまま塗る (guest/d2dlayer.golden の layer.clear)。
    let alpha = if held.format.alpha == IGNORED && !held.queue.layered() { Real::ONE } else { alpha };
    paint(painter.painting, this.0, |_, canvas| Ok(vec![Step::Clear(blend::solid([red, green, blue, alpha], Real::ONE), canvas.area)]))
}

/// ID2D1RenderTarget::FillRectangle。
///
/// # 契約
/// - 拒む: 描画先かブラシでないか、NULL の長方形、測っていない使い方
/// - 後: 長方形をブラシで塗る @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps) @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn fill_rectangle(mut painter: Painter<'_>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Answer, Halt> {
    if let Some(list) = listing(painter.painting, this.0)? {
        given(&[rect])?;
        let rect = words::<4>(&mut painter.guest, rect)?.map(Real::from_bits);
        return noted(painter.painting, this.0, (list, brush.0), Shape::Rect(rect));
    }
    let Some(rect) = drawn::<4>(&mut painter, this.0, rect, brush.0)? else { return DONE };
    paint(painter.painting, this.0, |painting, canvas| {
        let placed = canvas.place(rect).map_err(D2d1Case::from)?;
        painting.inked(brush.0, canvas, placed.into_iter().collect())
    })
}

/// ID2D1RenderTarget::FillRoundedRectangle。
///
/// # 契約
/// - 拒む: [`fill_rectangle`] と同じ
/// - 後: 角の丸い長方形を塗る @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn fill_rounded_rectangle(mut painter: Painter<'_>, (this, rect, brush): (ComObject, Va, ComObject)) -> Result<Answer, Halt> {
    let rounded = if listing(painter.painting, this.0)?.is_some() {
        given(&[rect])?;
        words::<6>(&mut painter.guest, rect)?.map(Real::from_bits)
    } else {
        let Some(rounded) = drawn::<6>(&mut painter, this.0, rect, brush.0)? else { return DONE };
        rounded
    };
    fill(painter.painting, this.0, brush.0, &Figure::of(Outline::rounded(rounded)))
}

/// ID2D1RenderTarget::FillEllipse。
///
/// # 契約
/// - 拒む: [`fill_rectangle`] と同じ
/// - 後: 楕円を塗る @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn fill_ellipse(mut painter: Painter<'_>, (this, ellipse, brush): (ComObject, Va, ComObject)) -> Result<Answer, Halt> {
    let ellipse = if listing(painter.painting, this.0)?.is_some() {
        given(&[ellipse])?;
        words::<4>(&mut painter.guest, ellipse)?.map(Real::from_bits)
    } else {
        let Some(ellipse) = drawn::<4>(&mut painter, this.0, ellipse, brush.0)? else { return DONE };
        ellipse
    };
    fill(painter.painting, this.0, brush.0, &Figure::of(Outline::ellipse(ellipse)))
}

/// ID2D1RenderTarget::FillGeometry。
///
/// # 契約
/// - 拒む: 描画先かブラシか図形でないか、測っていない使い方
/// - 後: 不透明度のビットマップを渡せば D2DERR_INCOMPATIBLE_BRUSH_TYPES を覚える。他は図形を塗る @test(sake_d2d1_core::paints::tests::foreign_and_open_shapes_are_recorded) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn fill_geometry(painter: Painter<'_>, (this, geometry, brush, mask): (ComObject, ComObject, ComObject, Hbitmap)) -> Result<Answer, Halt> {
    let recorded = listing(painter.painting, this.0)?.is_some();
    if recorded && mask.0 != 0 {
        return Err(refused(D2d1Case::UnmeasuredList));
    }
    if !recorded && !ready(painter.painting, this.0, Some(brush.0)).map_err(refused)? {
        return DONE;
    }
    if mask.0 != 0 {
        target(painter.painting, this.0).map_err(refused)?.record(INCOMPATIBLE_BRUSHES);
        return DONE;
    }
    match drawable_shape(painter.painting, Shaped { target: this.0, geometry: geometry.0 }).map_err(refused)? {
        Some(figure) => fill(painter.painting, this.0, brush.0, &figure),
        None => DONE,
    }
}
