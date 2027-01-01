//! `GdipDrawCurve`・`GdipDrawClosedCurve`・`GdipFillClosedCurve` の仲間。点を通る曲線の枠線と塗り。張りを渡さないと 0.5。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::spline::{Spline, Stretch};
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, GpBrush, GpGraphics, GpPen, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::objects::{Listed, rows};
use crate::paint::State;
use crate::paint::calls::{Order, drawing};
use crate::paint::curves::curve;
use crate::paint::filled::Source;

/// 曲線の形。
#[derive(Clone, Copy)]
enum Form {
    /// 開いた曲線。区間が無ければ点の全て。
    Open(Option<Stretch>),
    /// 閉じた曲線。
    Closed,
}

/// ゲストの点の並びの読み方。
#[derive(Clone, Copy)]
struct Points {
    at: Va,
    count: i32,
    real: fn(u32) -> Real,
    tension: Real,
    form: Form,
}

/// 張りを渡さない呼び出しの張り。
const HALF: Real = Real::HALF;

/// 点を通る曲線のベジエの点と種類。
fn nodes(state: &mut State<'_>, (graphics, tool): (u32, u32), points: Points) -> Result<Result<Vec<(Point, u8)>, Status>, Halt> {
    let Points { at, count, real, tension, form } = points;
    let count = match (Listed { graphics, tool, at, count }).items() {
        Ok(count) => count,
        Err(status) => return Ok(Err(status)),
    };
    let read: Vec<Point> = rows(&mut state.image.guest, at, count)?.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect();
    let spline = Spline { points: &read, tension };
    let (made, closed) = match form {
        Form::Open(stretch) => (stretch.or_else(|| Stretch::whole(read.len())).and_then(|stretch| spline.open(stretch)), false),
        Form::Closed => (spline.closed(), true),
    };
    let Some(made) = made else { return Ok(Err(Status::InvalidParameter)) };
    let last = made.len().wrapping_sub(1);
    Ok(Ok(made.into_iter().enumerate().map(|(index, at)| (at, match index { 0 => 0, index if closed && index == last => 0x83, _ => 3 })).collect()))
}

/// ペンで曲線を引く注文。
fn drawn(state: &mut State<'_>, (graphics, pen): (u32, u32), points: Points) -> Result<Result<Order, Status>, Halt> {
    Ok(match nodes(state, (graphics, pen), points)? {
        Ok(nodes) => curve(graphics, pen, nodes),
        Err(status) => Err(status),
    })
}

/// 筆で閉じた曲線の中を塗る注文。`fill` は塗りの決まりの番号。
fn filled(state: &mut State<'_>, (graphics, brush): (u32, u32), points: Points, fill: u32) -> Result<Result<Order, Status>, Halt> {
    // 1 点か 2 点の塗りは、何も塗らずに Ok (guest/gdipcrvd.golden)
    if graphics != 0 && brush != 0 && points.at.get() != 0 && (1..3).contains(&points.count) {
        return Ok(Ok(Order::Path { graphics, brush, path: Source::Made { fill, nodes: Vec::new() } }));
    }
    Ok(match nodes(state, (graphics, brush), points)? {
        Ok(nodes) => {
            let nodes = nodes.into_iter().map(|(at, kind)| ([at.x, at.y], kind)).collect();
            Ok(Order::Path { graphics, brush, path: Source::Made { fill, nodes } })
        }
        Err(status) => Err(status),
    })
}

drawing! {
    /// `GdipDrawCurve`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurve((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension: HALF, form: Form::Open(None) })
}

drawing! {
    /// `GdipDrawCurve2`。
    ///
    /// # 契約
    /// - 後: 開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurve2((GpGraphics, GpPen, Va, DataLength, Real)) = |state, (graphics, pen, at, count, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension, form: Form::Open(None) })
}

drawing! {
    /// `GdipDrawCurve3`。
    ///
    /// # 契約
    /// - 後: 点の一部を通る開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurve3((GpGraphics, GpPen, Va, DataLength, Number, Number, Real)) = |state, (graphics, pen, at, count, offset, segments, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension, form: Form::Open(Some(Stretch { offset: offset.0.cast_signed(), segments: segments.0.cast_signed() })) })
}

drawing! {
    /// `GdipDrawClosedCurve`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の閉じた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawClosedCurve((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension: HALF, form: Form::Closed })
}

drawing! {
    /// `GdipDrawClosedCurve2`。
    ///
    /// # 契約
    /// - 後: 閉じた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawClosedCurve2((GpGraphics, GpPen, Va, DataLength, Real)) = |state, (graphics, pen, at, count, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension, form: Form::Closed })
}

drawing! {
    /// `GdipFillClosedCurve`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の閉じた曲線の中を交互の塗りで塗る @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    FillClosedCurve((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| filled(state, (graphics.0, brush.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension: HALF, form: Form::Closed }, 0)
}

drawing! {
    /// `GdipFillClosedCurve2`。
    ///
    /// # 契約
    /// - 後: 閉じた曲線の中を塗る @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    FillClosedCurve2((GpGraphics, GpBrush, Va, DataLength, Real, Number)) = |state, (graphics, brush, at, count, tension, fill)| filled(state, (graphics.0, brush.0), Points { at, count: count.0.cast_signed(), real: Real::from_bits, tension, form: Form::Closed }, fill.0)
}

drawing! {
    /// `GdipDrawCurveI`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurveI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension: HALF, form: Form::Open(None) })
}

drawing! {
    /// `GdipDrawCurve2I`。
    ///
    /// # 契約
    /// - 後: 開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurve2I((GpGraphics, GpPen, Va, DataLength, Real)) = |state, (graphics, pen, at, count, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension, form: Form::Open(None) })
}

drawing! {
    /// `GdipDrawCurve3I`。
    ///
    /// # 契約
    /// - 後: 点の一部を通る開いた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawCurve3I((GpGraphics, GpPen, Va, DataLength, Number, Number, Real)) = |state, (graphics, pen, at, count, offset, segments, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension, form: Form::Open(Some(Stretch { offset: offset.0.cast_signed(), segments: segments.0.cast_signed() })) })
}

drawing! {
    /// `GdipDrawClosedCurveI`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の閉じた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawClosedCurveI((GpGraphics, GpPen, Va, DataLength)) = |state, (graphics, pen, at, count)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension: HALF, form: Form::Closed })
}

drawing! {
    /// `GdipDrawClosedCurve2I`。
    ///
    /// # 契約
    /// - 後: 閉じた曲線を引く @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    DrawClosedCurve2I((GpGraphics, GpPen, Va, DataLength, Real)) = |state, (graphics, pen, at, count, tension)| drawn(state, (graphics.0, pen.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension, form: Form::Closed })
}

drawing! {
    /// `GdipFillClosedCurveI`。
    ///
    /// # 契約
    /// - 後: 張り 0.5 の閉じた曲線の中を交互の塗りで塗る @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    FillClosedCurveI((GpGraphics, GpBrush, Va, DataLength)) = |state, (graphics, brush, at, count)| filled(state, (graphics.0, brush.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension: HALF, form: Form::Closed }, 0)
}

drawing! {
    /// `GdipFillClosedCurve2I`。
    ///
    /// # 契約
    /// - 後: 閉じた曲線の中を塗る @test(sake::guests gdipcrvd::the_default_host_matches_windows)
    FillClosedCurve2I((GpGraphics, GpBrush, Va, DataLength, Real, Number)) = |state, (graphics, brush, at, count, tension, fill)| filled(state, (graphics.0, brush.0), Points { at, count: count.0.cast_signed(), real: |word| Real::from_int(word.cast_signed()), tension, form: Form::Closed }, fill.0)
}
