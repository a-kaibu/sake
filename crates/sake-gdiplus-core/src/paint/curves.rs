//! `GdipDrawEllipse`・`GdipDrawBezier`・`GdipDrawBeziers`・`GdipDrawPath`。一画素のペンの曲線と道の枠線。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::ellipse_points;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::{Nib, is_bezier, placed_nib, reached, spent, stroke_to, traced};
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, Extent, GpGraphics, GpPath, GpPen};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::{held, rows};
use crate::paint::calls::{Order, drawing};
use crate::paint::outlines::{Stroking, lay, stroking};
use crate::paint::shaped::device;
use crate::paint::{Drawn, State};

/// ペンで枠線を引く曲線と道。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Curve {
    graphics: u32,
    pen: u32,
    /// ワールドの座標の点と種類。
    nodes: Vec<([Real; 2], u8)>,
}

impl Curve {
    /// 道全体を一つの形として引く。
    pub(super) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        let Stroking { smoothing, color, nib, world, dots, canvas } = match stroking(state, (self.graphics, self.pen), true)? {
            Ok(found) => found,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let moved: Vec<(Point, u8)> = self.nodes.iter().map(|&([x, y], kind)| (device(&world, dots, Point { x, y }), kind)).collect();
        let Some(segments) = traced(&moved) else { return Err(Halt::Refused(GdiplusCase::OddCorner.into())) };
        // ベジエを含む道は、不透明な粗い線でも形として塗る。画素をたどると実機と違う画素が出る (guest/gdipoutc.golden)
        let curved = self.nodes.iter().any(|&(_, kind)| is_bezier(kind));
        let placed = placed_nib(nib, &world);
        let nib = Nib { opaque: placed.opaque && !curved, ..placed };
        let places = spent(segments).into_iter().map(|(ends, cut)| (stroke_to(ends, nib, (Real::ONE, smoothing, cut), canvas.size), reached(ends, nib, Real::ONE)));
        lay(state, &canvas, color, places.collect())
    }
}

/// ペンの呼び出しの、描く先かペンが NULL か。
pub(super) fn curve(graphics: u32, pen: u32, nodes: impl IntoIterator<Item = (Point, u8)>) -> Result<Order, Status> {
    if graphics == 0 || pen == 0 {
        return Err(Status::InvalidParameter);
    }
    Ok(Order::Curve(Curve { graphics, pen, nodes: nodes.into_iter().map(|(at, kind)| ([at.x, at.y], kind)).collect() }))
}

drawing! {
    /// `GdipDrawEllipse(描く先, ペン, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL なら InvalidParameter。他は内接する楕円の枠線 @test(sake::guests gdipoutc::the_default_host_matches_windows)
    DrawEllipse((GpGraphics, GpPen, Real, Real, Real, Real)) = |_, (graphics, pen, x, y, width, height)| {
        let nodes = ellipse_points([x, y, width, height]).into_iter().enumerate();
        Ok(curve(graphics.0, pen.0, nodes.map(|(index, at)| (at, if index == 0 { 0 } else if index == 12 { 0x83 } else { 3 }))))
    }
}

drawing! {
    /// `GdipDrawEllipseI`。[`DrawEllipse`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`DrawEllipse`] の答え @test(sake::guests gdipoutc::the_default_host_matches_windows)
    DrawEllipseI((GpGraphics, GpPen, Coord, Coord, Extent, Extent)) = |_, (graphics, pen, x, y, width, height)| {
        let nodes = ellipse_points([x.0, y.0, width.0, height.0].map(Real::from_int)).into_iter().enumerate();
        Ok(curve(graphics.0, pen.0, nodes.map(|(index, at)| (at, if index == 0 { 0 } else if index == 12 { 0x83 } else { 3 }))))
    }
}

drawing! {
    /// `GdipDrawBezier(描く先, ペン, 始点, 制御点, 制御点, 終点)` (座標は x, y の順)。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL なら InvalidParameter。他は三次ベジエの線 @test(sake::guests gdipoutc::the_default_host_matches_windows)
    DrawBezier((GpGraphics, GpPen, Real, Real, Real, Real, Real, Real, Real, Real)) = |_, (graphics, pen, x1, y1, x2, y2, x3, y3, x4, y4)| {
        let points = [[x1, y1], [x2, y2], [x3, y3], [x4, y4]].into_iter().enumerate();
        Ok(curve(graphics.0, pen.0, points.map(|(index, [x, y])| (Point { x, y }, if index == 0 { 0 } else { 3 }))))
    }
}

drawing! {
    /// `GdipDrawPath(描く先, ペン, 道)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンか道が NULL なら InvalidParameter。他は道の図形の枠線 @test(sake::guests gdipoutc::the_default_host_matches_windows)
    DrawPath((GpGraphics, GpPen, GpPath)) = |state, (graphics, pen, path)| {
        if path.0 == 0 {
            return Ok(Err(Status::InvalidParameter));
        }
        let found = match held(state.paths, path.0)? {
            Ok(found) => found,
            Err(status) => return Ok(Err(status)),
        };
        Ok(curve(graphics.0, pen.0, found.nodes.iter().map(|node| (node.at, node.kind))))
    }
}

/// ゲストの点の並びを、ベジエの鎖として引く呼び出し。`real` は一つの座標の読み方。
fn chain(state: &mut State<'_>, (graphics, pen, at): (u32, u32, Va), count: i32, real: fn(u32) -> Real) -> Result<Result<Order, Status>, Halt> {
    let Ok(count) = usize::try_from(count) else { return Ok(Err(Status::InvalidParameter)) };
    if graphics == 0 || pen == 0 || at.get() == 0 || count == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    // 4 点より少ないと何も描かずに Ok (実機のとおり)
    if count < 4 {
        return Ok(curve(graphics, pen, []));
    }
    if count % 3 != 1 {
        return Ok(Err(Status::InvalidParameter));
    }
    let points = rows(&mut state.image.guest, at, count)?.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) });
    Ok(curve(graphics, pen, points.enumerate().map(|(index, point)| (point, if index == 0 { 0 } else { 3 }))))
}

drawing! {
    /// `GdipDrawBeziers(描く先, ペン, 点, 数)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンか点が NULL、数が 1 より少ないか 4 以上で 3n+1 でなければ InvalidParameter。3 以下は何も引かない。他は続きの三次ベジエ @test(sake::guests gdipbezs::the_default_host_matches_windows)
    DrawBeziers((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| chain(state, (graphics.0, pen.0, at), count.0.cast_signed(), Real::from_bits)
}

drawing! {
    /// `GdipDrawBeziersI`。[`DrawBeziers`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の点の [`DrawBeziers`] の答え @test(sake::guests gdipbezs::the_default_host_matches_windows)
    DrawBeziersI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| chain(state, (graphics.0, pen.0, at), count.0.cast_signed(), |word| Real::from_int(word.cast_signed()))
}
