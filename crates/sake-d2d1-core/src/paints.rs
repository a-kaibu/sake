//! 塗りと線の描き方 (Clear、Fill*、Draw*)。ブラシと図形を引くのは殻で、[`Painting`] で頼む。

use sake_vector::figure::Figure;
use sake_vector::image::{Image, Pixel};
use sake_vector::paint::{Canvas, Placed, Tint};
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_vector::stroke::Stroke;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::canvases::Target;
use crate::canvases::clips::{Targets, drawable};
use crate::References;
use crate::lists::Lists;
use crate::effects::Effect;
use crate::cases::{D2d1Case, WRONG_DOMAIN, WRONG_FACTORY};
use crate::drawing::{given, refused, words};

mod fills;
mod layers;
mod masks;
mod lines;
mod effects;
mod pictures;
mod showing;
mod rules;
#[cfg(test)]
pub(crate) mod tests;

pub use fills::{clear, fill_ellipse, fill_geometry, fill_rectangle, fill_rounded_rectangle};
pub use layers::push_layer;
pub use masks::{fill_context_opacity_mask, fill_opacity_mask};
pub use lines::{draw_ellipse, draw_geometry, draw_line, draw_rectangle, draw_rounded_rectangle};
pub use rules::{Renderer, draw_strikethrough, draw_underline};
pub use pictures::{draw_bitmap, draw_image, draw_interpolated_bitmap, pop_layer, spread};
pub use showing::{
    DrawBitmap, DrawEllipse, DrawGeometry, DrawImage, DrawInterpolatedBitmap, DrawLine, DrawRectangle, DrawRoundedRectangle, FillContextOpacityMask, FillEllipse, FillGeometry, FillOpacityMask, FillRectangle, FillRoundedRectangle, Showing,
};

/// D2DERR_INCOMPATIBLE_BRUSH_TYPES。
const INCOMPATIBLE_BRUSHES: u32 = 0x8899_0018;

/// 描画先と、描くのに使う物を引く。
pub trait Painting: Targets + References + Lists {
    /// 番地 `at` がエフェクトの出力の画像のポインタなら、そのエフェクト。
    fn output(&self, at: u32) -> Option<Effect>;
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
    /// 単色のブラシ `brush` の色と濃さ。
    ///
    /// # Errors
    ///
    /// 単色でないブラシは測っていない。
    fn tint(&self, brush: u32) -> Result<Tint, D2d1Case>;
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

    /// 番地 `bitmap` が、描く源にできない CPU で読むビットマップか。
    fn undrawable(&self, bitmap: u32) -> bool;
    /// `bitmap` が DXGI の面のビットマップで、描く前にその画素を読まなければならないか。描画先 `this` の描く先と同じ面は読まない。
    ///
    /// # Errors
    ///
    /// 面のビットマップでも、描けると測っていない。
    fn surfaced(&mut self, this: ComObject, bitmap: u32) -> Result<bool, D2d1Case>;
    /// 読んだ面の画素を捨てる。
    fn forget(&mut self);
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
pub(crate) fn target<T: Targets + ?Sized>(targets: &mut T, this: u32) -> Result<&mut Target, D2d1Case> {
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
