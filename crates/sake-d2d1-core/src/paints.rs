//! 塗りと線の描き方 (Clear、Fill*、Draw*)。ブラシと図形を引くのは殻で、[`Painting`] で頼む。

use sake_vector::blend;
use sake_vector::figure::{Figure, Outline};
use sake_vector::form::IGNORED;
use sake_vector::image::{Image, Pixel};
use sake_vector::paint::{Canvas, Placed};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_vector::stroke::Stroke;
use sake_winapi::args::{ComObject, Hbitmap};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::canvases::Target;
use crate::canvases::clips::{Targets, drawable};
use crate::References;
use crate::lists::{Lists, Shape, record, recording};
use crate::cases::{D2d1Case, WRONG_DOMAIN, WRONG_FACTORY};
use crate::drawing::{given, refused, words};

mod layers;
mod lines;
mod pictures;
mod rules;
#[cfg(test)]
pub(crate) mod tests;

pub use layers::push_layer;
pub use lines::{draw_ellipse, draw_geometry, draw_line, draw_rectangle, draw_rounded_rectangle};
pub use rules::{Renderer, draw_strikethrough, draw_underline};
pub use pictures::{draw_bitmap, draw_image, draw_interpolated_bitmap, pop_layer, spread};

/// D2DERR_INCOMPATIBLE_BRUSH_TYPES。
const INCOMPATIBLE_BRUSHES: u32 = 0x8899_0018;

/// 描画先と、描くのに使う物を引く。
pub trait Painting: Targets + References + Lists {
    /// 番地 `at` の装置の物が属する装置。
    fn device_of(&self, at: u32) -> Option<u32>;
    /// ブラシ `brush` で描けない訳の HRESULT。描けるブラシとブラシでない物は `None`。
    ///
    /// # Errors
    ///
    /// 装置の物でない。
    fn brush_fault(&self, brush: u32) -> Result<Option<u32>, D2d1Case>;
    /// 単色のブラシ `brush` の、濃さを掛けた色。
    ///
    /// # Errors
    ///
    /// 単色でないブラシは記録できない。
    fn colored(&self, brush: u32) -> Result<Pixel, D2d1Case>;
    /// 番地 `at` の図形を作った工場と形。閉じていない道を含めば形は `None`。
    ///
    /// # Errors
    ///
    /// 図形でない。
    fn figure(&self, at: u32) -> Result<(u32, Option<Figure>), D2d1Case>;
    /// 番地 `at` の線の書式を作った工場と書式。
    ///
    /// # Errors
    ///
    /// 線の書式でない。
    fn stroke(&self, at: u32) -> Result<(u32, Stroke), D2d1Case>;
    /// 升 `placed` をブラシ `brush` で塗る命令。
    ///
    /// # Errors
    ///
    /// ブラシでないか、測っていない使い方。
    fn inked(&self, brush: u32, canvas: &Canvas, placed: Vec<Placed>) -> Result<Vec<Step>, D2d1Case>;
    /// 描く源にするビットマップ `bitmap` の画素と、1/96 インチあたりの画素の数。
    ///
    /// # Errors
    ///
    /// ビットマップでないか、測っていない使い方。
    fn pictured(&self, bitmap: u32) -> Result<(&Image, [Real; 2]), D2d1Case>;
    /// 番地 `at` がレイヤーであること。
    ///
    /// # Errors
    ///
    /// レイヤーでない。
    fn layer(&self, at: u32) -> Result<(), D2d1Case>;
    /// 単色のブラシ `brush` の色の透けと濃さ。
    ///
    /// # Errors
    ///
    /// 単色でないブラシは測っていない。
    fn flat(&self, brush: u32) -> Result<[Real; 2], D2d1Case>;
    /// 描き手 `at` の描く先とブラシ。
    ///
    /// # Errors
    ///
    /// 描き手でない。
    fn renderer(&self, at: u32) -> Result<Renderer, D2d1Case>;
}

/// 描く方法の借りる状態。
pub struct Painter<'a> {
    /// 描画先と物。
    pub painting: &'a mut dyn Painting,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 描く方法の答え (戻り値は使われない)。
const DONE: Result<Answer, Halt> = Ok(Answer::new(0));

/// 番地 `this` の描画先。
fn target<T: Targets + ?Sized>(targets: &mut T, this: u32) -> Result<&mut Target, D2d1Case> {
    targets.drawn(this).ok_or(D2d1Case::NotObject)
}

/// 描画先 `this` が、装置の物 `used` を使って描いてよいか。
///
/// # 契約
/// - 拒む: 描画先でないか、`used` が装置の物でなければ `NotObject`、[`drawable`] の拒む描画先
/// - 後: 描いている間でないか、描く先が無ければ D2DERR_WRONG_STATE、`used` が他の装置の物なら D2DERR_WRONG_RESOURCE_DOMAIN、描けないブラシはその誤りを覚えて `false` @test(sake_d2d1_core::paints::tests::drawing_outside_a_frame_or_with_foreign_things_is_recorded) @test(sake::guests d2dbegin::the_default_host_matches_windows)
pub fn ready<T: Painting + ?Sized>(painting: &mut T, this: u32, used: Option<u32>) -> Result<bool, D2d1Case> {
    let device = painting.device_of(this).ok_or(D2d1Case::NotObject)?;
    let (foreign, fault) = match used {
        Some(used) => (painting.device_of(used).ok_or(D2d1Case::NotObject)? != device, painting.brush_fault(used)?),
        None => (false, None),
    };
    let held = target(painting, this)?;
    let ready = drawable(held)?;
    if ready && foreign {
        held.record(WRONG_DOMAIN);
    } else if ready && let Some(fault) = fault {
        held.record(fault);
    }
    Ok(ready && !foreign && fault.is_none())
}

/// 描画先 `this` の描く先の升目。
///
/// # 契約
/// - 拒む: 描画先でなければ `NotObject`、色を 1 バイトずつ持たない描画先は `UnpaintedFormat`
/// - 後: その描画先のもの @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps)
pub fn canvas_of<T: Targets + ?Sized>(targets: &mut T, this: u32) -> Result<Canvas, D2d1Case> {
    let held = target(targets, this)?;
    if held.format.order().is_none() {
        return Err(D2d1Case::UnpaintedFormat);
    }
    Ok(held.canvas())
}

/// 描画先 `this` に、描く命令を順に足す。
///
/// # 契約
/// - 拒む: 描画先でなければ `NotObject`、[`Target::add`] の拒む命令
/// - 後: `steps` が、溜めた命令の終わりにある @test(sake_d2d1_core::paints::tests::clearing_and_filling_queue_steps)
pub fn queued<T: Targets + ?Sized>(targets: &mut T, this: u32, steps: impl IntoIterator<Item = Step>) -> Result<(), D2d1Case> {
    let held = target(targets, this)?;
    for step in steps {
        held.add(step)?;
    }
    Ok(())
}

/// 描画先 `this` に、描く先の上の升目から組んだ命令 `plan` を積む。
fn paint(painting: &mut dyn Painting, this: u32, plan: impl FnOnce(&dyn Painting, &Canvas) -> Result<Vec<Step>, D2d1Case>) -> Result<Answer, Halt> {
    let canvas = canvas_of(painting, this).map_err(refused)?;
    let steps = plan(painting, &canvas).map_err(refused)?;
    queued(painting, this, steps).map_err(refused)?;
    DONE
}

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
    record(painting, this, list, (shape, color))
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

/// 番地 `from` の `WORDS` 個の数を読んで、描けるなら `true` と数を返す。
fn drawn<const WORDS: usize>(painter: &mut Painter<'_>, this: u32, from: Va, used: u32) -> Result<Option<[Real; WORDS]>, Halt> {
    given(&[from])?;
    let values = words::<WORDS>(&mut painter.guest, from)?.map(Real::from_bits);
    Ok(ready(painter.painting, this, Some(used)).map_err(refused)?.then_some(values))
}

/// 描画先と、そこへ描く図形の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    /// 描画先。
    pub target: u32,
    /// 図形。
    pub geometry: u32,
}

/// 描画先と同じ工場の図形なら返す。違えば D2DERR_WRONG_FACTORY、閉じていない道は D2DERR_WRONG_STATE を覚えて `None`。
///
/// # 契約
/// - 拒む: 図形か描画先でない
/// - 後: 上の通り @test(sake_d2d1_core::paints::tests::foreign_and_open_shapes_are_recorded) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn drawable_shape<T: Painting + ?Sized>(painting: &mut T, Shaped { target: this, geometry }: Shaped) -> Result<Option<Figure>, D2d1Case> {
    let (factory, figure) = painting.figure(geometry)?;
    let held = target(painting, this)?;
    let foreign = factory != held.factory;
    if foreign || figure.is_none() {
        held.record(if foreign { WRONG_FACTORY } else { WRONG_STATE });
        return Ok(None);
    }
    Ok(figure)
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
        return record(painter.painting, this.0, list, (Shape::Whole, blend::solid([red, green, blue, alpha], Real::ONE)));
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
