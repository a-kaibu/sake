//! 図形の輪郭: 折れ線・矩形・楕円・丸い角の矩形・弧。点は 28.4 固定小数点。
//!
//! 図形の API は、パスの記録の間はこの輪郭をパスへ足し、他では同じ輪郭を塗ってなぞる (kikizake の GDI.PATH と GDI.SHAPE)。

use sake_save::Save;
use sake_num::{Absent, Clamped, OrAbsent as _};

use super::arc::{self, Reach, Turn};
use super::plane::{Boxing, Frame, Plane};
use super::bezier;
use crate::geom::{Point, Size};

/// 28.4 固定小数点の点。
pub type Spot = (i64, i64);

/// GetPath が渡す、32 ビットに収めた 28.4 固定小数点の点。画素の点 (`Point<i32>`) と取り違えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sixteenths(pub Point<i32>);

/// 画素の点の 28.4 固定小数点。GDI と同じく 32 ビットで折り返す (guest/mapbig.golden)。
#[must_use]
pub const fn whole(at: Point<i64>) -> Spot {
    (arc::wrap(at.x.wrapping_mul(16)), arc::wrap(at.y.wrapping_mul(16)))
}

/// 前の点から続く一筆。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Segment {
    /// 点までの直線。
    Line(Spot),
    /// 3 次のベジェの、制御点 2 つと終点。
    Curve([Spot; 3]),
}

impl Segment {
    /// 終わりの点。
    #[must_use]
    pub const fn end(&self) -> Spot {
        match self {
            Segment::Line(end) | Segment::Curve([_, _, end]) => *end,
        }
    }
}

/// 一続きの輪郭。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Figure {
    /// 始まりの点。
    pub start: Spot,
    /// 続く線と曲線。空なら点だけ。
    pub segments: Vec<Segment>,
    /// 終わりから始まりへ戻る線があるか。
    pub closed: bool,
}

impl Figure {
    /// 全ての点を、装置の画素で `by` だけずらした輪郭。
    ///
    /// # 契約
    /// - 後: 始まりと各一筆の点に `by` の 16 倍 (28.4) を足し、閉じるかは同じ @test(a_displaced_figure_moves_every_point)
    #[must_use]
    pub fn displaced(&self, by: Point<i32>) -> Figure {
        let moved = |(x, y): Spot| (x.saturating_add(i64::from(by.x).saturating_mul(16)), y.saturating_add(i64::from(by.y).saturating_mul(16)));
        let mut segments = Vec::with_capacity(self.segments.len());
        for segment in &self.segments {
            segments.push(match *segment {
                Segment::Line(end) => Segment::Line(moved(end)),
                Segment::Curve([first, second, end]) => Segment::Curve([moved(first), moved(second), moved(end)]),
            });
        }
        Figure { start: moved(self.start), segments, closed: self.closed }
    }
}

/// 派生では書かない: 組の `clone` を Flux の検査器が扱えず、止まる。
impl Clone for Figure {
    fn clone(&self) -> Figure {
        Figure { start: self.start, segments: self.segments.clone(), closed: self.closed }
    }
}

/// 弧の両端を決める、中心からの径の上の論理の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Between {
    /// 始まりの径の点。
    pub start: Point<i32>,
    /// 終わりの径の点。
    pub end: Point<i32>,
}

/// AngleArc の弧の角度 (度)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    /// 始まり。
    pub start: f32,
    /// 回る量。正は反時計回り。
    pub by: f32,
}

/// 弧の図形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slice {
    /// 弧だけ (Arc)。
    Arc,
    /// 弧と弦 (Chord)。
    Chord,
    /// 弧と中心への二本の線 (Pie)。
    Pie,
}

impl Figure {
    /// 点を順に結ぶ輪郭。点が無ければ `None`。
    #[must_use]
    pub fn polyline(points: &[Spot], closed: bool) -> Option<Figure> {
        let (&start, rest) = points.split_first()?;
        Some(Figure { start, segments: rest.iter().map(|&at| Segment::Line(at)).collect(), closed })
    }

    /// 最初の点から、3 点ごとのベジェを続ける輪郭 (PolyBezier)。3 に満たない端の点は使わない。点が無ければ `None`。
    #[must_use]
    pub fn bezier(points: &[Spot]) -> Option<Figure> {
        let (&start, rest) = points.split_first()?;
        Some(Figure { start, segments: curves(rest), closed: false })
    }

    /// Rectangle の輪郭。右上 (時計回りなら右下) の角から始まる。箱の取り方 ([`Reach`]) は効かない。
    #[must_use]
    pub fn rectangle(frame: &Frame) -> Figure {
        Figure { start: frame.edges.a, segments: [frame.edges.b, frame.edges.c, frame.edges.d].map(Segment::Line).into(), closed: true }
    }

    /// Ellipse の輪郭。右端の中ほどから始まる。28.4 で 32 ビットに折り返した大きさが無いか、箱が裏返れば `None`。
    #[must_use]
    pub fn ellipse(frame: &Frame) -> Option<Figure> {
        if frame.inverted() {
            return None;
        }
        let points = match frame.boxing {
            Boxing::Pixels(area, Reach::Framed, turn) => Vec::from(arc::ellipse_frame(area, turn)?),
            Boxing::Inside(ends, turn) => Vec::from(arc::ellipse_ends(ends, turn)),
            Boxing::Pixels(_, Reach::Filled, _) | Boxing::Mapped => arc::whole_ellipse(&frame.oval),
        };
        Figure::bezier(&points).map(|figure| Figure { closed: true, ..figure })
    }

    /// RoundRect の輪郭。`corner` は角の楕円の論理の幅と高さで、どちらかが 0 なら Rectangle の輪郭。箱が裏返れば `None`。
    #[must_use]
    pub fn round_rect(frame: &Frame, corner: Size<i32>) -> Option<Figure> {
        if corner.width == 0 || corner.height == 0 {
            return Some(Figure::rectangle(frame));
        }
        if frame.inverted() {
            return None;
        }
        let [first, second, third, fourth] = arc::round_corners(&frame.oval, frame.rect, corner);
        let (start, curve) = corner_curve(first);
        let mut segments = vec![curve];
        for corner in [second, third, fourth] {
            let (from, curve) = corner_curve(corner);
            segments.extend([Segment::Line(from), curve]);
        }
        Some(Figure { start, segments, closed: true })
    }

    /// 箱に入る楕円の、論理の径の二点の間の弧の輪郭。箱が裏返れば `None`。
    #[must_use]
    pub fn arc(frame: &Frame, Between { start, end }: Between, slice: Slice) -> Option<Figure> {
        if frame.inverted() {
            return None;
        }
        let controls = arc::arc_controls(&frame.oval, frame.rect, start, end);
        let mut figure = Figure::bezier(&controls)?;
        if slice == Slice::Pie {
            figure.segments.push(Segment::Line(frame.oval.center));
        }
        Some(Figure { closed: slice != Slice::Arc, ..figure })
    }

    /// 論理の中心 `center`、半径 `radius` の円の、`sweep` の弧の輪郭 (AngleArc)。
    /// 円の端が 32 ビットに入らなければ `None`。
    #[must_use]
    pub fn angle_arc(plane: &Plane, center: Point<i32>, radius: i64, Sweep { start, by: sweep }: Sweep) -> Option<Figure> {
        let (turn, start, sweep) = if sweep < 0.0 { (Turn::Clockwise, -start, -sweep) } else { (Turn::Counterclockwise, start, sweep) };
        Figure::bezier(&arc::angle_arc(&plane.circle(center, radius, turn)?.0, turn, start, sweep))
    }

    /// 終わりの点。
    #[must_use]
    pub fn end(&self) -> Spot {
        self.segments.last().map(Segment::end).absent(Absent::Empty, self.start)
    }

    /// 曲線を折れ線にした輪郭。
    ///
    /// # 契約
    /// - 後: 直線だけの輪郭。直線の図形なら変わらない @test(flattening_leaves_lines_alone)
    #[must_use]
    pub fn flattened(&self) -> Figure {
        let mut from = self.start;
        let mut segments = Vec::new();
        for segment in &self.segments {
            match *segment {
                Segment::Line(_) => segments.push(*segment),
                Segment::Curve([c1, c2, end]) => segments.extend(bezier::flatten([from, c1, c2, end]).into_iter().map(Segment::Line)),
            }
            from = segment.end();
        }
        Figure { start: self.start, segments, closed: self.closed }
    }

    /// 曲線を折れ線にした点の並び。閉じた輪郭なら始まりの点で終わる。
    ///
    /// # 契約
    /// - 後: 隣り合う点の間が、ペンでなぞる線 @test(flattening_leaves_lines_alone)
    #[must_use]
    pub fn outline(&self) -> Vec<Spot> {
        let mut outline = self.corners();
        outline.extend(self.closed.then_some(self.start));
        outline
    }

    /// 曲線を折れ線にした点の並び。閉じた輪郭でも、始まりの点は最初の一度だけ。
    #[must_use]
    pub fn corners(&self) -> Vec<Spot> {
        let flat = self.flattened();
        std::iter::once(flat.start).chain(flat.segments.iter().map(Segment::end)).collect()
    }

    /// 大きさ `i32` へ収めた点の並び。型の番号は GetPath のもの (PT_MOVETO 6、PT_LINETO 2、PT_BEZIERTO 4、閉じる点は 1 を足す)。
    pub(super) fn points(&self) -> Vec<(Sixteenths, u8)> {
        let small = |at: Spot| Sixteenths(Point { x: i32::clamped(at.0), y: i32::clamped(at.1) });
        let mut points = vec![(small(self.start), 6)];
        for segment in &self.segments {
            match *segment {
                Segment::Line(end) => points.push((small(end), 2)),
                Segment::Curve(spots) => points.extend(spots.map(|at| (small(at), 4))),
            }
        }
        if let (true, Some((_, kind))) = (self.closed, points.last_mut()) {
            *kind |= 1;
        }
        points
    }
}

/// ベジェの 4 点の、始まりの点と曲線。
const fn corner_curve([from, c1, c2, end]: [Spot; 4]) -> (Spot, Segment) {
    (from, Segment::Curve([c1, c2, end]))
}

/// 制御点 2 つと終点の組の並びの曲線。
fn curves(points: &[Spot]) -> Vec<Segment> {
    points.as_chunks::<3>().0.iter().map(|&spots| Segment::Curve(spots)).collect()
}

#[cfg(test)]
mod tests;
