//! `GdipDrawLine`・`GdipDrawLines`・`GdipDrawPolygon`・`GdipDrawRectangle`・`GdipDrawRectangles` と整数の版。
//! 1.5 画素以下のペンの枠線は、辺ごとの線を順に引いた画素になる。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::{cosmetic, moved_ends, outlined, reached, stroke, under};
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, Extent, GpGraphics, GpPen};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::{held, rows};
use crate::paint::calls::{Order, drawing};
use crate::paint::{Drawn, State, canvas_of, cover_with};
use sake_gdiplus_rules::brush::Brush;

/// ペンで引く線分の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Lines {
    graphics: u32,
    pen: u32,
    /// 図形 (折れ線や長方形) ごとの線分。線分は始めの x, y と終わりの x, y。一つの図形の重なる画素は一度だけ塗り、
    /// 図形どうしは順に重ねる (guest/gdipoutlf.golden)。
    figures: Vec<Vec<[Real; 4]>>,
}

impl Lines {
    /// 線分を順に引く。
    pub(super) fn run(&self, state: &mut State<'_>) -> Result<Drawn, Halt> {
        let held_graphics = match held(state.image.graphics, self.graphics)? {
            Ok(found) => found.clone(),
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let pen = match held(state.pens, self.pen)? {
            Ok(found) => *found,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let world = held_graphics.placing();
        let dots = held_graphics.page.dots();
        let nib = pen.nib(dots);
        if self.figures.iter().flatten().count() > 1 && !cosmetic(nib, &world) {
            return Err(Halt::Refused(GdiplusCase::WidePath.into()));
        }
        let how = (dots, held_graphics.smoothing);
        let canvas = match canvas_of(state, &held_graphics)? {
            Ok(canvas) => canvas,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        for segments in &self.figures {
            let mut places = Vec::new();
            for &[x1, y1, x2, y2] in segments {
                let ends = [Point { x: x1, y: y1 }, Point { x: x2, y: y2 }];
                // 縦横が同じ拡大の下の線は、端を移して太さを拡大したペンの線と同じ画素になる (guest/gdipzoom.golden)
                let (place, block) = match world.uniform() {
                    Some((scale, shift)) => {
                        let ends = moved_ends(ends, (scale, shift));
                        let nib = nib.magnified(scale);
                        (stroke(ends, nib, how, canvas.size), reached(ends, nib, dots))
                    }
                    None => under(ends, nib, &world, how, canvas.size),
                };
                // 一画素のペンの線は、切り抜きの端を横切ると切らないときと違う画素になる (guest/gdipclip.c)
                if !canvas.held.seen().leaves_whole(block) {
                    return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into()));
                }
                places.push(place);
            }
            for place in outlined(places) {
                match cover_with(state, &canvas, &Brush::Solid { color: pen.color() }, place)? {
                    Drawn::Done(Status::Ok) => {}
                    other @ (Drawn::Done(_) | Drawn::Split(_)) => return Ok(other),
                }
            }
        }
        Ok(Drawn::Done(Status::Ok))
    }
}

/// 点の並びを結ぶ線分。`closed` なら終わりから始めへも結ぶ (点が 2 つなら 1 本)。
fn joined(points: &[[Real; 2]], closed: bool) -> Vec<[Real; 4]> {
    let closing = points.last().zip(points.first()).filter(|_| closed && points.len() > 2);
    points
        .windows(2)
        .filter_map(|pair| Some([*pair.first()?, *pair.get(1)?]))
        .chain(closing.map(|(last, first)| [*last, *first]))
        .map(|[[x1, y1], [x2, y2]]| [x1, y1, x2, y2])
        .collect()
}

/// 長方形 (x, y, 幅, 高さ) の四つの辺。幅か高さが正でなければ無い。
fn sides([x, y, width, height]: [Real; 4]) -> Vec<[Real; 4]> {
    if !(Real::ZERO.below(width) && Real::ZERO.below(height)) {
        return Vec::new();
    }
    let (right, bottom) = (x + width, y + height);
    joined(&[[x, y], [right, y], [right, bottom], [x, bottom]], true)
}

/// 点の並びの呼び出し。
struct Given {
    graphics: u32,
    pen: u32,
    at: Va,
    count: i32,
    /// 点や長方形の値を単精度の数に直す。
    real: fn(u32) -> Real,
}

impl Given {
    const fn missing(&self) -> bool {
        self.graphics == 0 || self.pen == 0 || self.at.get() == 0
    }

    const fn order(&self, figures: Vec<Vec<[Real; 4]>>) -> Order {
        Order::Lines(Lines { graphics: self.graphics, pen: self.pen, figures })
    }
}

/// 点の並びを読んで、結ぶ線分にする。
///
/// # 契約
/// - 後: 描く先かペンか点が NULL なら InvalidParameter、数が負なら OutOfMemory、2 より少なければ InvalidParameter
///   @test(sake::guests gdipoutlf::the_default_host_matches_windows)
fn parse_points(state: &mut State<'_>, given: &Given, closed: bool) -> Result<Result<Order, Status>, Halt> {
    if given.missing() {
        return Ok(Err(Status::InvalidParameter));
    }
    let Ok(count) = usize::try_from(given.count) else { return Ok(Err(Status::OutOfMemory)) };
    if count < 2 {
        return Ok(Err(Status::InvalidParameter));
    }
    let real = given.real;
    let points: Vec<[Real; 2]> = rows(&mut state.image.guest, given.at, count)?.into_iter().map(|[x, y]| [real(x), real(y)]).collect();
    Ok(Ok(given.order(vec![joined(&points, closed)])))
}

/// 長方形の並びを読んで、辺の線分にする。
///
/// # 契約
/// - 後: 描く先かペンか並びが NULL か、数が 1 より少なければ InvalidParameter @test(sake::guests gdipoutlf::the_default_host_matches_windows)
fn parse_rects(state: &mut State<'_>, given: &Given) -> Result<Result<Order, Status>, Halt> {
    let Ok(count) = usize::try_from(given.count) else { return Ok(Err(Status::InvalidParameter)) };
    if given.missing() || count == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    let real = given.real;
    let figures = rows(&mut state.image.guest, given.at, count)?.into_iter().map(|rect: [u32; 4]| sides(rect.map(real))).collect();
    Ok(Ok(given.order(figures)))
}

fn whole(word: u32) -> Real {
    Real::from_int(word.cast_signed())
}

drawing! {
    /// `GdipDrawLine(描く先, ペン, 始めの x, 始めの y, 終わりの x, 終わりの y)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL なら InvalidParameter。他はペンの色で線を引く @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawLine((GpGraphics, GpPen, Real, Real, Real, Real)) = |_, (graphics, pen, x1, y1, x2, y2)| Ok(Ok(Order::Lines(Lines { graphics: graphics.0, pen: pen.0, figures: vec![vec![[x1, y1, x2, y2]]] })))
}

drawing! {
    /// `GdipDrawLineI`。[`DrawLine`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の端の [`DrawLine`] の答え @test(sake::guests gdipdraw::the_default_host_matches_windows) @test(sake_gdiplus_core::paint::tests::a_fill_colors_the_pixels_of_an_image)
    DrawLineI((GpGraphics, GpPen, Coord, Coord, Coord, Coord)) = |_, (graphics, pen, x1, y1, x2, y2)| Ok(Ok(Order::Lines(Lines { graphics: graphics.0, pen: pen.0, figures: vec![vec![[x1.0, y1.0, x2.0, y2.0].map(Real::from_int)]] })))
}

drawing! {
    /// `GdipDrawLines(描く先, ペン, 点, 数)`。
    ///
    /// # 契約
    /// - 後: 開いた折れ線の [`parse_points`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawLines((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_points(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: Real::from_bits }, false)
    }
}

drawing! {
    /// `GdipDrawLinesI`。[`DrawLines`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の点の [`parse_points`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawLinesI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_points(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: whole }, false)
    }
}

drawing! {
    /// `GdipDrawPolygon(描く先, ペン, 点, 数)`。
    ///
    /// # 契約
    /// - 後: 閉じた折れ線の [`parse_points`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawPolygon((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_points(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: Real::from_bits }, true)
    }
}

drawing! {
    /// `GdipDrawPolygonI`。[`DrawPolygon`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の点の [`parse_points`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawPolygonI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_points(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: whole }, true)
    }
}

drawing! {
    /// `GdipDrawRectangle(描く先, ペン, 左, 上, 幅, 高さ)`。
    ///
    /// # 契約
    /// - 後: 描く先かペンが NULL なら InvalidParameter。他は四つの辺を引く @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawRectangle((GpGraphics, GpPen, Real, Real, Real, Real)) = |_, (graphics, pen, x, y, width, height)| {
        Ok(Ok(Order::Lines(Lines { graphics: graphics.0, pen: pen.0, figures: vec![sides([x, y, width, height])] })))
    }
}

drawing! {
    /// `GdipDrawRectangleI`。[`DrawRectangle`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`DrawRectangle`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawRectangleI((GpGraphics, GpPen, Coord, Coord, Extent, Extent)) = |_, (graphics, pen, x, y, width, height)| {
        Ok(Ok(Order::Lines(Lines { graphics: graphics.0, pen: pen.0, figures: vec![sides([x.0, y.0, width.0, height.0].map(Real::from_int))] })))
    }
}

drawing! {
    /// `GdipDrawRectangles(描く先, ペン, 長方形, 数)`。
    ///
    /// # 契約
    /// - 後: [`parse_rects`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawRectangles((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_rects(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: Real::from_bits })
    }
}

drawing! {
    /// `GdipDrawRectanglesI`。[`DrawRectangles`] の整数の版。
    ///
    /// # 契約
    /// - 後: 整数の長方形の [`parse_rects`] の答え @test(sake::guests gdipoutlf::the_default_host_matches_windows)
    DrawRectanglesI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| {
        parse_rects(state, &Given { graphics: graphics.0, pen: pen.0, at, count: count.0.cast_signed(), real: whole })
    }
}
