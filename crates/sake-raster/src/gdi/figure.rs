//! 図形の輪郭: 折れ線・矩形・楕円・丸い角の矩形・弧。点は 28.4 固定小数点。
//!
//! 図形の API は、パスの記録の間はこの輪郭をパスへ足し、他では同じ輪郭を塗ってなぞる (kikizake の GDI.PATH と GDI.SHAPE)。

use sake_num::Clamped;

use super::arc::{self, Reach, Turn};
use super::bezier;
use super::region::Area;

/// 28.4 固定小数点の点。
pub type Spot = (i64, i64);

/// 画素の点の 28.4 固定小数点。
#[must_use]
pub const fn whole(at: (i64, i64)) -> Spot {
    (at.0.saturating_mul(16), at.1.saturating_mul(16))
}

/// 前の点から続く一筆。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Debug, PartialEq, Eq)]
pub struct Figure {
    /// 始まりの点。
    pub start: Spot,
    /// 続く線と曲線。空なら点だけ。
    pub segments: Vec<Segment>,
    /// 終わりから始まりへ戻る線があるか。
    pub closed: bool,
}

/// 派生では書かない: 組の `clone` を Flux の検査器が扱えず、止まる。
impl Clone for Figure {
    fn clone(&self) -> Figure {
        Figure { start: self.start, segments: self.segments.clone(), closed: self.closed }
    }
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

    /// Rectangle の輪郭: 右と下の縁を除いた矩形。右上 (時計回りなら右下) の角から始まる。
    #[must_use]
    pub fn rectangle(area: Area, turn: Turn) -> Figure {
        let (left, top) = whole((area.left, area.top));
        let (right, bottom) = whole((area.right.saturating_sub(1), area.bottom.saturating_sub(1)));
        let (first, last) = match turn {
            Turn::Counterclockwise => (top, bottom),
            Turn::Clockwise => (bottom, top),
        };
        Figure { start: (right, first), segments: vec![Segment::Line((left, first)), Segment::Line((left, last)), Segment::Line((right, last))], closed: true }
    }

    /// Ellipse の輪郭。右端の中ほどから始まる。大きさが無ければ `None`。
    #[must_use]
    pub fn ellipse(area: Area, turn: Turn, reach: Reach) -> Option<Figure> {
        let corners = [area.left, area.top, area.right, area.bottom];
        let points = match reach {
            Reach::Framed => Vec::from(arc::ellipse_frame(corners, turn)?),
            Reach::Filled => arc::unframed_ellipse(corners, turn),
        };
        Figure::bezier(&points).map(|figure| Figure { closed: true, ..figure })
    }

    /// RoundRect の輪郭。`corner` は角の楕円の幅と高さで、どちらかが 0 なら Rectangle の輪郭。
    #[must_use]
    pub fn round_rect(area: Area, corner: (i32, i32), turn: Turn, reach: Reach) -> Figure {
        if corner.0 == 0 || corner.1 == 0 {
            return Figure::rectangle(area, turn);
        }
        let [first, second, third, fourth] = arc::round_corners(reach, [area.left, area.top, area.right, area.bottom], corner, turn);
        let (start, curve) = corner_curve(first);
        let mut segments = vec![curve];
        for corner in [second, third, fourth] {
            let (from, curve) = corner_curve(corner);
            segments.extend([Segment::Line(from), curve]);
        }
        Figure { start, segments, closed: true }
    }

    /// 矩形に入る楕円の、径の点 `start` から `end` (画素) までの弧の輪郭。矩形が空なら `None`。
    #[must_use]
    pub fn arc(area: Area, (start, end): ((i64, i64), (i64, i64)), turn: Turn, reach: Reach, slice: Slice) -> Option<Figure> {
        if area.left >= area.right || area.top >= area.bottom {
            return None;
        }
        let found = arc::arc_geometry([area.left, area.top, area.right, area.bottom], start, end, turn, reach);
        let (&start, rest) = found.controls.split_first()?;
        let mut segments = curves(rest);
        if slice == Slice::Pie {
            segments.push(Segment::Line(found.center));
        }
        Some(Figure { start, segments, closed: slice != Slice::Arc })
    }

    /// 中心 `center` (画素)、半径 `radius` の円の、`start` 度から `sweep` 度の弧の輪郭 ([`arc::angle_arc`])。
    #[must_use]
    pub fn angle_arc(center: (i64, i64), radius: i64, start: f32, sweep: f32) -> Option<Figure> {
        Figure::bezier(&arc::angle_arc(center, radius, start, sweep)?)
    }

    /// 終わりの点。
    #[must_use]
    pub fn end(&self) -> Spot {
        self.segments.last().map_or(self.start, Segment::end)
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
    pub(super) fn points(&self) -> Vec<((i32, i32), u8)> {
        let small = |at: Spot| (i32::clamped(at.0), i32::clamped(at.1));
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
