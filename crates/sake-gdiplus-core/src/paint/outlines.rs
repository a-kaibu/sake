//! `GdipDrawLine`・`GdipDrawLines`・`GdipDrawPolygon`・`GdipDrawRectangle`・`GdipDrawRectangles` と整数の版。
//! 1.5 画素以下のペンの枠線は、辺ごとの線を順に引いた画素になる。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::clip::Block;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::Reach;
use sake_gdiplus_rules::pen::Pen;
use sake_gdiplus_rules::pen::dash::Dash;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::{Nib, banded, cosmetic, moved_ends, outlined, reached, stroke, under, wide};
use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, Extent, GpGraphics, GpPen};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::objects::{held, rows};
use crate::paint::calls::{Order, drawing};
use crate::paint::dashes::{dashed, dashing};
use crate::paint::{Canvas, Drawn, State, canvas_of, cover_with};
use sake_gdiplus_rules::brush::Brush;

/// 枠線を引く描く先とペン。
pub(super) struct Stroking {
    pub(super) smoothing: u32,
    pub(super) color: u32,
    pub(super) nib: Nib,
    pub(super) world: Matrix,
    pub(super) dots: Real,
    pub(super) canvas: Canvas,
    /// 点線と太さ (点線のペンだけ)。
    pub(super) dashes: Option<(Dash, Real)>,
    /// 分けて塗る帯 (分け方を持つ太いペンだけ)。
    pub(super) bands: Option<Vec<[Real; 2]>>,
}

/// 描く先とペンのハンドルを引き、描く絵を用意する。角のある枠線 (`cornered`) は一画素のペンだけを受け取る。
pub(super) fn stroking(state: &State<'_>, (graphics, pen): (u32, u32), cornered: bool) -> Result<Result<Stroking, Status>, Halt> {
    let graphics = match held(state.image.graphics, graphics)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let pen = match held(state.pens, pen)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(Err(status)),
    };
    let (world, dots) = (graphics.drawing(), graphics.page.dots());
    let nib = pen.nib(dots);
    if cornered && !cosmetic(nib, &world) {
        return Err(Halt::Refused(GdiplusCase::WidePath.into()));
    }
    if !pen.ends.drawable(cosmetic(nib, &world)) {
        return Err(Halt::Refused(GdiplusCase::PenEnds.into()));
    }
    let canvas = match canvas_of(state, &graphics)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    let dashes = dashing(&pen, (nib, &world, dots), graphics.smoothing)?;
    let bands = banding(&pen, (nib, &world, dots), cornered || dashes.is_some())?;
    Ok(Ok(Stroking { smoothing: graphics.smoothing, color: pen.color(), nib, world, dots, canvas, dashes, bands }))
}

/// 分け方を持つペン `pen` の塗る帯。分けないか、1.5 画素以下で分けずに引く線は `None`。
///
/// # 契約
/// - 拒む: 変換があるか、単位が画素でないか、`plain` でない (角のある図形か破線) なら `CompoundLines`
/// - 後: 上の帯 @test(sake::guests gdippca::the_default_host_matches_windows)
fn banding(pen: &Pen, (nib, world, dots): (Nib, &Matrix, Real), shaped: bool) -> Result<Option<Vec<[Real; 2]>>, Halt> {
    if pen.compound.marks().is_empty() {
        return Ok(None);
    }
    if shaped || !dots.equals(Real::ONE) || !world.uniform().is_some_and(|(scale, shift)| scale.equals(Real::ONE) && shift.x.is_zero() && shift.y.is_zero()) {
        return Err(Halt::Refused(GdiplusCase::CompoundLines.into()));
    }
    Ok(wide(nib).then(|| pen.compound.bands(nib.thickness)))
}

/// 一つの図形の線分の届く所 `places` を、重なる画素を一度だけ塗って引く。
pub(super) fn lay(state: &mut State<'_>, canvas: &Canvas, color: u32, places: Vec<(Reach, Block)>) -> Result<Drawn, Halt> {
    // 一画素のペンの線は、切り抜きの端を横切ると切らないときと違う画素になる (guest/gdipclip.c)
    let seen = canvas.held.seen();
    if places.iter().any(|(_, block)| !seen.leaves_whole(*block)) {
        return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into()));
    }
    for place in outlined(places.into_iter().map(|(place, _)| place).collect()) {
        match cover_with(state, canvas, &Brush::Solid { color }, place)? {
            Drawn::Done(Status::Ok) => {}
            other @ (Drawn::Done(_) | Drawn::Split(_)) => return Ok(other),
        }
    }
    Ok(Drawn::Done(Status::Ok))
}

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
        let Stroking { smoothing, color, nib, world, dots, canvas, dashes, bands } = match stroking(state, (self.graphics, self.pen), self.figures.iter().flatten().count() > 1)? {
            Ok(found) => found,
            Err(status) => return Ok(Drawn::Done(status)),
        };
        let how = (dots, smoothing);
        for segments in &self.figures {
            let nib = if segments.len() > 1 { nib.for_figure() } else { nib };
            let segments = match &dashes {
                Some((dash, width)) => dashed(segments, dash, *width)?,
                None => segments.clone(),
            };
            let places = segments.iter().map(|&[x1, y1, x2, y2]| {
                let ends = [Point { x: x1, y: y1 }, Point { x: x2, y: y2 }];
                if let Some(bands) = &bands {
                    return (banded(ends, nib, (bands, smoothing), canvas.size), reached(ends, nib, dots));
                }
                // 縦横が同じ拡大の下の線は、端を移して太さを拡大したペンの線と同じ画素になる (guest/gdipzoom.golden)
                match world.uniform() {
                    Some((scale, shift)) => {
                        let ends = moved_ends(ends, (scale, shift));
                        let nib = nib.magnified(scale);
                        (stroke(ends, nib, how, canvas.size), reached(ends, nib, dots))
                    }
                    None => under(ends, nib, &world, how, canvas.size),
                }
            });
            match lay(state, &canvas, color, places.collect())? {
                Drawn::Done(Status::Ok) => {}
                other @ (Drawn::Done(_) | Drawn::Split(_)) => return Ok(other),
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
