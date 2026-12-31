//! `GdipFillPolygon`・`GdipFillPolygonI`・`GdipFillPolygon2`・`GdipFillPolygon2I`。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::Reach;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::polygon;
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, EnumNumber, GpBrush, GpGraphics};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::rows;
use crate::paint::calls::{Order, Prepared, drawing, prepared};
use crate::paint::{Canvas, Drawn, State, cover_with};

/// 塗る多角形。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Polygon {
    graphics: u32,
    brush: u32,
    /// 点の x と y。
    points: Vec<[Real; 2]>,
    /// 交わりの偶奇で内を決めるか。
    alternate: bool,
}

/// 呼び出しの、点の並びと塗り方。
struct Given {
    graphics: u32,
    brush: u32,
    at: Va,
    count: i32,
    /// `FillModeAlternate` は 0、`FillModeWinding` は 1。
    mode: u32,
    /// 点の値を単精度の数に直す。
    real: fn(u32) -> Real,
}

/// 点を読んで、塗るものにする。
///
/// # 契約
/// - 後: 描く先か筆が NULL、数が 0、塗り方が 1 より大きいなら InvalidParameter。数が負なら OutOfMemory。他は点の並び
///   (NULL なら読み取りの違反) @test(sake::guests gdippolye::the_default_host_matches_windows)
fn parse(state: &mut State<'_>, given: Given) -> Result<Result<Order, Status>, Halt> {
    let Given { graphics, brush, at, count, mode, real } = given;
    if graphics == 0 || brush == 0 || count == 0 || mode > 1 {
        return Ok(Err(Status::InvalidParameter));
    }
    let Ok(count) = usize::try_from(count) else { return Ok(Err(Status::OutOfMemory)) };
    let points = rows(&mut state.image.guest, at, count)?.into_iter().map(|[x, y]| [real(x), real(y)]).collect();
    Ok(Ok(Order::Polygon(Polygon { graphics, brush, points, alternate: mode == 0 })))
}

impl Polygon {
    /// 多角形を塗る。
    pub(super) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        shaped(state, (self.graphics, self.brush), |world, dots, smoothing| {
            let corners: Vec<Point> = self.points.iter().map(|&[x, y]| device(world, dots, Point { x, y })).collect();
            polygon(&corners, self.alternate, smoothing)
        })
    }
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

drawing! {
    /// `GdipFillPolygon(描く先, 筆, 点, 数, 塗り方)`。
    ///
    /// # 契約
    /// - 後: 点が NULL なら InvalidParameter、他は [`parse`] の答え @test(sake::guests gdippoly::the_default_host_matches_windows) @test(sake::guests gdippolye::the_default_host_matches_windows)
    FillPolygon((GpGraphics, GpBrush, Va, DataLength, EnumNumber)) = |state, (graphics, brush, at, count, mode)| {
        if at.get() == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        parse(state, Given { graphics: graphics.0, brush: brush.0, at, count: count.0.cast_signed(), mode: mode.0, real: Real::from_bits })
    }
}

drawing! {
    /// `GdipFillPolygon2(描く先, 筆, 点, 数)`。塗り方は交わりの偶奇。
    ///
    /// # 契約
    /// - 後: 点が NULL なら InvalidParameter、他は [`parse`] の答え @test(sake::guests gdippolye::the_default_host_matches_windows)
    FillPolygon2((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| {
        if at.get() == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        parse(state, Given { graphics: graphics.0, brush: brush.0, at, count: count.0.cast_signed(), mode: 0, real: Real::from_bits })
    }
}

drawing! {
    /// `GdipFillPolygonI(描く先, 筆, 点, 数, 塗り方)`。
    ///
    /// # 契約
    /// - 後: 整数の点の [`parse`] の答え (NULL は読み取りの違反) @test(sake::guests gdippoly::the_default_host_matches_windows)
    FillPolygonI((GpGraphics, GpBrush, Va, DataLength, EnumNumber)) = |state, (graphics, brush, at, count, mode)| {
        parse(state, Given { graphics: graphics.0, brush: brush.0, at, count: count.0.cast_signed(), mode: mode.0, real: |word| Real::from_int(word.cast_signed()) })
    }
}

drawing! {
    /// `GdipFillPolygon2I(描く先, 筆, 点, 数)`。
    ///
    /// # 契約
    /// - 後: 整数の点の [`parse`] の答え (塗り方は交わりの偶奇) @test(sake::guests gdippolye::the_default_host_matches_windows)
    FillPolygon2I((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| {
        parse(state, Given { graphics: graphics.0, brush: brush.0, at, count: count.0.cast_signed(), mode: 0, real: |word| Real::from_int(word.cast_signed()) })
    }
}
