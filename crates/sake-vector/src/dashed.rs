//! 点線の縁の輪郭 (guest/d2dstroke.golden の dash.* の行)。

use super::chord::{Course, Cycle, Edge, edges, normal};
use super::cover::bounds;
use super::dash::{Ruler, Span};
use super::figure::{Contour, Kind, Outline};
use super::marks::{Rim, Run};
use super::matrix::Matrix;
use super::pen::{Directed, Cap, Pen, Stretch, Way};
use super::rail::{Join, Rails, spot};
use super::stroke::Stroke;
use super::widen::Look;
use crate::Refusal;
use crate::real::{Double, Real};
use self::tracer::Tracer;

mod tracer;
pub use tracer::{dashed};

#[cfg(test)]
mod tests;

/// 点線の書式。
#[derive(Clone, Debug)]
pub struct Dashes {
    /// 点と間の長さ (線の太さの倍数)。
    lengths: Vec<Real>,
    /// ずれ。
    offset: Real,
}

impl Dashes {
    /// 書式 `stroke` の点線。
    ///
    /// # 契約
    /// - 拒む: 実線の書式なら `None`
    /// - 後: 点と間の長さとずれ @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn of(stroke: &Stroke) -> Option<Dashes> {
        let lengths: Vec<Real> = stroke.dashes.iter().copied().map(Real::from_bits).collect();
        (!lengths.is_empty()).then_some(Dashes { lengths, offset: stroke.offset })
    }

    /// 種類 `course` の輪郭を、点線でなく実線で引くか。
    ///
    /// # 契約
    /// - 後: 長さに NaN があるか、つぶれた長方形でなくて長さが全て 0 なら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn solid(&self, course: Course) -> bool {
        self.lengths.iter().any(|length| !length.equals(*length)) || (!matches!(course, Course::Line | Course::Point) && self.lengths.iter().all(|length| length.is_zero()))
    }

    /// 太さ `width` の線の点と間の長さ。偶数の並びにする。
    ///
    /// # 契約
    /// - 後: 太さを掛けた大きさの並び。奇数なら二度並べる @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn measured(&self, width: Real) -> Vec<Double> {
        let width = Double::of(width.abs());
        let mut lengths: Vec<Double> = self.lengths.iter().map(|length| Double::of(length.abs()) * width).collect();
        if lengths.len() & 1 == 1 {
            lengths.extend_from_within(..);
        }
        lengths
    }
}

/// 長方形 `rect` の点線の種類。
///
/// # 契約
/// - 後: 幅と高さの一方が無ければ [`Course::Line`]、両方無ければ [`Course::Point`] @test(sake::guests d2dstroke::the_default_host_matches_windows)
const fn folded([left, top, right, bottom]: [Real; 4]) -> Course {
    match (left.equals(right), top.equals(bottom)) {
        (true, true) => Course::Point,
        (false, false) => Course::Rectangle,
        _ => Course::Line,
    }
}

/// 作った形 `outline` を変換 `stages` (内側から順) で移した輪郭と、点線の種類。
///
/// # 契約
/// - 後: 向きを変えずに伸ばした長方形は長方形のまま。つぶれた長方形を縦か横の向きに一度だけ変換した物は、縁を並べ直した長方形 @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn coursed(outline: &Outline, stages: &[Matrix]) -> (Outline, Course) {
    let placed = stages.iter().fold(outline.clone(), |outline, matrix| outline.through(*matrix));
    let rect = match outline.kind {
        Kind::Rectangle(rect) => rect,
        Kind::Round(..) => return (placed, Course::Round),
        Kind::Path | Kind::Segment => return (placed, Course::Path),
    };
    let course = folded(rect);
    if let [matrix] = stages && course != Course::Point && super::cover::upright(*matrix) {
        let rect = bounds(*matrix, rect);
        return (Outline::rectangle(rect), folded(rect));
    }
    let kept = stages.iter().all(|[xx, xy, yx, yy, _, _]| {
        let diagonal = xy.is_zero() && yx.is_zero();
        (diagonal && Real::ZERO.below(*xx) && Real::ZERO.below(*yy)) || (course == Course::Point && (diagonal || (xx.is_zero() && yy.is_zero())))
    });
    (placed, if kept { course } else { Course::Path })
}

/// 四つの点 `points` を辺の向き `ways` でつないだ、つぶれた長方形の縁。`sides` なら辺も引く。
///
/// # 契約
/// - 後: 四つの角を回って閉じた輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
fn sided(pen: &Pen, points: [Way; 4], ways: [Way; 4], (join, sides): (Join, bool)) -> Contour {
    let ([p, q, r, s], [first, second, third, fourth]) = (points, ways);
    let mut rails = Rails::new(pen, p, pen.aim(first));
    let [right, left] = rails.starts();
    for (point, from, to) in [(q, first, second), (r, second, third), (s, third, fourth), (p, fourth, first)] {
        if sides {
            rails.straight(pen, point);
        }
        rails.corner(pen, [from, to], join);
    }
    rails.contour(&[Stretch::Line(left)], &[Stretch::Line(right)])
}

/// 位置 `phase` が、点と間 `lengths` の点の中か。
///
/// # 契約
/// - 後: 始めの位置か、点の始めより後で終わりまでなら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub(super) fn starts_inked(lengths: &[Double], phase: Double) -> bool {
    let mut start = Double::ZERO;
    phase.equals(Double::ZERO) || lengths.iter().enumerate().any(|(index, length)| {
        let from = start;
        start = start + *length;
        index & 1 == 0 && from.below(phase) && phase.at_most(start)
    })
}

/// 幅も高さも無い長方形の点 `at` の縁。
///
/// # 契約
/// - 後: 四つの角を横と縦の向きで回る輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub(super) fn dotted(pen: &Pen, at: Way, look: (Join, bool)) -> Contour {
    let (zero, one) = (Double::ZERO, Double::ONE);
    sided(pen, [at; 4], [Way { x: one, y: zero }, Way { x: zero, y: one }, Way { x: -one, y: zero }, Way { x: zero, y: -one }], look)
}

/// 幅か高さの一方が無い長方形 `contour` の、点と間の長さが全て 0 の点線の縁。
///
/// # 契約
/// - 拒む: 線が三つの長方形でなければ `None`
/// - 後: 長さの無い辺も直角の向きで回る輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub(super) fn lined(pen: &Pen, contour: &Contour, matrix: Matrix, join: Join) -> Option<Contour> {
    let [a, b, c] = contour.pieces.as_slice() else { return None };
    let points = [contour.start, a.last(), b.last(), c.last()].map(|point| Way::straight(matrix, point));
    let [p, q, r, s] = points;
    let ways = [(p, q, 0), (q, r, 1), (r, s, 2), (s, p, 3)].map(|(from, to, side)| {
        let way = to - from;
        if way.meets(Way::NONE) { normal(matrix, side) } else { way }
    });
    Some(sided(pen, points, ways, (join, true)))
}

/// 続けて引く線と、その上に置いた点。
#[derive(Clone, Debug)]
pub(super) struct Thread {
    /// 線の輪郭と端。
    run: Run,
    /// 点線の位置を持つ線。
    edges: Vec<Edge>,
    /// 点。
    spans: Vec<Span>,
}

/// 閉じた輪郭の始めの点の、つながり方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Seam<'a> {
    /// 始めの点から始まる線。
    head: Option<&'a Edge>,
    /// 始めの点から点が始まるか。
    starts: bool,
    /// 最後の点が始めの点を越えるか。
    joins: bool,
}

impl<'a> Seam<'a> {
    /// 一つの輪郭の線の並び `threads` の、始めの点のつながり方。
    ///
    /// # 契約
    /// - 後: 始めの線の並びの始めの点と、最後の線の並びの最後の点から決める @test(sake::guests d2ddash::the_default_host_matches_windows)
    fn of(threads: &'a [Thread]) -> Seam<'a> {
        let (first, last) = (threads.first(), threads.last());
        Seam {
            head: first.and_then(|thread| thread.edges.first()),
            starts: first.and_then(|thread| thread.spans.first()).is_some_and(|span| span.starts),
            joins: last.and_then(|thread| thread.spans.last()).is_some_and(|span| span.joins),
        }
    }
}

impl Thread {
    /// 種類 `course` の線 `run` に、行列 `matrix` の後で、一回り `cycle` の点と間 `lengths` を置く。
    ///
    /// # 契約
    /// - 拒む: 大きさが有限でない線は `WideDrawing`、多過ぎる点は `LongDashes`
    /// - 後: 線の始めから順の点。長さの無い閉じた輪郭では、始めの点をまたぐ点だけ @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn new(run: Run, (course, matrix): (Course, Matrix), (lengths, cycle): (&[Double], Cycle)) -> Result<Thread, Refusal> {
        let edges = edges(&run.contour, course, matrix, cycle)?;
        let still = run.contour.closed && edges.last().is_none_or(|last| last.to.equals(Double::ZERO));
        let closed = run.contour.closed || run.rims.ends_with(&[Rim::Seam]);
        let mut spans = Ruler { edges: &edges, cycle, closed: closed && !still }.spans(lengths)?;
        if still {
            spans.retain(|span| span.starts);
            if let Some(span) = spans.first_mut() {
                span.joins = true;
            }
        }
        Ok(Thread { run, edges, spans })
    }

    /// 点を太らせた縁の輪郭。`seam` は輪郭の始めの点のつながり方。
    ///
    /// # 契約
    /// - 後: 点ごとの輪郭と、始めの端の輪郭。線の無い輪郭は、始めが点なら端の形だけ。形は [`Run::still`] @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn strung(&self, (pen, matrix, join): (&Pen, Matrix, Join), seam: Seam<'_>, look: Look) -> Vec<Contour> {
        let Thread { run: Run { contour, rims }, edges, spans } = self;
        let ([start, end], [begin, finish], cap) = (*rims, look.caps, look.dash);
        let starts = spans.first().is_some_and(|span| span.starts);
        let (Some(first), Some(last)) = (edges.first(), edges.last()) else {
            if contour.pieces.is_empty() || !starts {
                return Vec::new();
            }
            let [xx, xy, ..] = matrix;
            let tangent = Way { x: Double::of(xx), y: Double::of(xy) };
            return vec![spot(pen, Way::straight(matrix, contour.start), tangent, self.run.still(look.caps, cap))];
        };
        let closed = contour.closed || end == Rim::Seam;
        let tracer = Tracer { pen, edges, join, closed, head: seam.head };
        let mut made: Vec<Contour> = spans.iter().filter_map(|span| {
            let end = if span.joins && seam.starts {
                Cap::Flat
            } else if !closed && span.to == last.to && !span.before_tail {
                end.cap(finish, cap)
            } else {
                cap
            };
            tracer.trace(span, [if span.starts { Cap::Flat } else { cap }, end])
        }).collect();
        let caps = if contour.closed { [if seam.joins { Cap::Flat } else { cap }, Cap::Flat] } else { [start.cap(begin, cap), cap] };
        let [begin, _] = caps;
        if starts && begin != Cap::Flat {
            made.push(spot(pen, first.start, first.entry(), caps));
        }
        made
    }
}
