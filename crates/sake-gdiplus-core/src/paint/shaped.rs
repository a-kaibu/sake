//! 形を筆で塗る呼び出しの、描く先と筆の下準備と、装置の点。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::Reach;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::held;
use crate::paint::{Canvas, Drawn, State, canvas_of, cover_with};

/// 塗りに使う描く先と筆と絵。
pub(super) struct Prepared {
    /// 描く先の設定。
    pub graphics: Graphics,
    /// 描くのに使う変換の下の筆。
    pub brush: Brush,
    /// 描く絵。
    pub canvas: Canvas,
}

/// 描く先 `graphics` と筆 `brush` を引く。知らないものは状態の答え。
pub(super) fn prepared(state: &State<'_>, (graphics, brush): (u32, u32)) -> Result<Result<Prepared, Status>, Halt> {
    let graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let brush = match held(state.brushes, brush)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let canvas = match canvas_of(state, &graphics)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let world = graphics.placing();
    let brush = if world.is_identity() { brush } else { brush.under(&world) };
    Ok(Ok(Prepared { graphics, brush, canvas }))
}

/// 点 `at` を変換 `world` で移して、長さ 1 が `dots` 画素の装置の点にする。
pub(super) fn device(world: &Matrix, dots: Real, at: Point) -> Point {
    let moved = world.point(at);
    Point { x: moved.x * dots, y: moved.y * dots }
}

/// 筆 `brush` で、描く先 `graphics` に `place` の届く所を塗る。`place` は描くのに使う変換と画素の長さと縁の滑らかさから
/// 届く所を作り、測っていない点なら `None`。
pub(super) fn shaped(state: &mut State<'_>, (graphics, brush): (u32, u32), place: impl FnOnce(&Matrix, Real, u32) -> Option<Reach>) -> Result<Drawn, Halt> {
    let Prepared { graphics: held_graphics, brush, canvas } = match prepared(state, (graphics, brush))? {
        Ok(found) => found,
        Err(status) => return Ok(Drawn::Done(status)),
    };
    let world = held_graphics.placing();
    let Some(place) = place(&world, held_graphics.page.dots(), held_graphics.smoothing) else { return Err(Halt::Refused(GdiplusCase::OddCorner.into())) };
    cover_with(state, &Canvas { gdi_fill: false, ..canvas }, &brush, place)
}
