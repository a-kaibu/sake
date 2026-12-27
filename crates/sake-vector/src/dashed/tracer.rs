//! 破線の区切りをたどって、線の形を作る。

use sake_num::{Absent, OrAbsent as _};
use crate::chord::{Course, Cycle, Edge, SHORTEST};
use crate::dash::{Span, phase};
use crate::figure::{Contour, Outline};
use crate::matrix::Matrix;
use crate::pen::{Directed, Cap, Pen, Way};
use crate::rail::{Join, Rails};
use crate::widen::Look;
use crate::Refusal;
use crate::real::{Double, Real};
use super::{Dashes, Seam, Thread, dotted, lined, starts_inked};

/// 点線を引く途中の、変わらない値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Tracer<'a> {
    /// ペン。
    pub(super) pen: &'a Pen,
    /// 輪郭の線。
    pub(super) edges: &'a [Edge],
    /// 角。
    pub(super) join: Join,
    /// 始めの点へつながる線か。
    pub(super) closed: bool,
    /// 始めの点から始まる線。
    pub(super) head: Option<&'a Edge>,
}

/// 点の、始めの線と終わりの線と、長さの無い点の長さ。
#[derive(Clone, Copy, Debug)]
struct Reach {
    /// 始めの線の番号。
    first: usize,
    /// 終わりの線の番号。
    last: usize,
    /// 曲線の途中の長さの無い点の、始めと終わりの長さ。
    dot: Option<[Double; 2]>,
}

impl Tracer<'_> {
    /// 点 `span` の掛かる線。`end` は輪郭の最後の線。
    ///
    /// # 契約
    /// - 後: 始めの線から終わりの線まで。輪郭の端と同じ位置にある長さの無い線も入れる @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn reach(&self, span: &Span, end: &Edge) -> Reach {
        let (zero, edges) = (Double::ZERO, self.edges);
        let most = edges.len().saturating_sub(1);
        let first = if span.starts && span.from.equals(zero) {
            0
        } else {
            let first = edges.partition_point(|edge| edge.to.at_most(span.from)).min(most);
            let whole = span.ends && span.from.equals(end.to);
            if whole { edges.iter().rposition(Edge::advances).absent(Absent::NotFound, first) } else { first }
        };
        let head = edges.get(first);
        let dot = span.dot.zip(head).filter(|(_, edge)| edge.curve.is_some() && edge.from.below(span.from) && span.from.below(edge.to));
        let last = edges.partition_point(|edge| edge.to.below(span.to)).min(most);
        let last = if self.seam(span, end) {
            most
        } else if span.starts && span.from.equals(zero) && span.to.equals(zero) && head.is_some_and(|edge| !edge.advances()) {
            edges.partition_point(|edge| edge.to.equals(zero)).min(most)
        } else if span.to.equals(end.to) && span.from.below(span.to) && !span.ends {
            let (to, joins) = (span.to, span.joins);
            let closing = edges.iter().skip(last.saturating_add(1)).take_while(|edge| !edge.advances() && edge.to.equals(to) && (edge.curve.is_some() || joins));
            last.saturating_add(closing.count())
        } else {
            last
        };
        Reach { first, last, dot: dot.map(|(dot, edge)| dot.distances(edge)) }
    }

    /// 長さの無い閉じた輪郭を、一周する点か。
    const fn seam(&self, span: &Span, end: &Edge) -> bool {
        self.closed && end.to.equals(Double::ZERO) && span.joins
    }

    /// 前の線を飛ばした角の形。
    fn joint(&self, edge: &Edge) -> Join {
        Look::after(self.join.rounded(edge.round), edge.skipped)
    }

    /// 点 `span` の、始めの点とそこの向き。
    ///
    /// # 契約
    /// - 後: 線 `edge` の上の点と、端の形の向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn begin(edge: &Edge, span: &Span, dot: Option<[Double; 2]>) -> (Way, Way) {
        let [cut, _] = span.cuts;
        let zero = Double::ZERO;
        if let Some(curve) = edge.curve && let Some([from, _]) = dot {
            return (edge.point_after(from), edge.heading_after(curve, from));
        }
        let heading = if !edge.advances() {
            edge.entry()
        } else if span.from.equals(zero) && span.to.equals(zero) && edge.curve.is_none() && edge.stride != Double::ONE {
            edge.tangent
        } else {
            edge.heading(span.from, cut)
        };
        (edge.point(span.from, cut), heading)
    }

    /// 点 `span` の終わりの、線 `edge` の上の点とそこの向き。
    ///
    /// # 契約
    /// - 後: 終わりの位置より前で終わる線では、線の終わりの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn finish(edge: &Edge, span: &Span, dot: Option<[Double; 2]>) -> (Way, Way) {
        let [_, cut] = span.cuts;
        let to = dot.map(|[_, to]| to);
        match (to, edge.curve) {
            (Some(to), Some(curve)) => (edge.point_after(to), edge.heading_after(curve, to)),
            _ => (edge.point(span.to, cut), edge.heading(span.to, cut)),
        }
    }

    /// 点 `span` を、始めと終わりの端の形 `caps` で太らせた縁の輪郭。
    ///
    /// # 契約
    /// - 拒む: 線が一つも無ければ `None`
    /// - 後: 点を囲む輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn trace(&self, span: &Span, [begin, finish]: [Cap; 2]) -> Option<Contour> {
        let (pen, end) = (self.pen, self.edges.last()?);
        let Reach { first, last, dot } = self.reach(span, end);
        let head = self.edges.get(first)?;
        let (start, heading) = Self::begin(head, span, dot);
        let mut rails = Rails::new(pen, start, pen.aim(heading));
        let [right, left] = rails.starts();
        let cap = begin.lines(start, [right, left], -pen.ahead(rails.aim));
        let (mut tangent, mut from) = (head.entry(), [start, heading]);
        if span.from.below(end.to) || self.seam(span, end) {
            for (index, edge) in self.edges.iter().enumerate().skip(first).take(last.saturating_sub(first).saturating_add(1)) {
                let [previous, mut incoming] = from;
                if index != first && edge.curve.is_none_or(|curve| curve.first) {
                    rails.corner(pen, [tangent, edge.entry()], self.joint(edge));
                    incoming = edge.entry();
                }
                tangent = edge.exit();
                let (point, heading) = Self::finish(edge, span, dot);
                incoming = if let Some(curve) = edge.curve {
                    let incoming = if curve.first { pen.ahead(rails.aim) } else { incoming };
                    rails.curve(pen, (point, heading, curve.last || index == last), [previous, incoming])
                } else {
                    if edge.advances() {
                        rails.straight(pen, point);
                    }
                    edge.tangent
                };
                from = [point, incoming];
            }
            let stops = span.to.below(end.to) || (self.closed && !span.joins) || span.before_tail;
            if stops && span.from.below(span.to) && self.edges.get(last).is_some_and(|edge| edge.curve.is_none() && edge.to == span.to) {
                rails.rest(pen);
            }
        }
        if span.joins && let Some(head) = self.head {
            rails.corner(pen, [tangent, head.entry()], self.joint(head));
        }
        let tail = finish.lines(rails.at, rails.ends(), pen.ahead(rails.aim));
        Some(rails.contour(&cap, &tail))
    }
}

/// 種類 `course` の輪郭 `outline` を、行列 `matrix` の後で太さ `width` の点線 `dashes` にした、縁の輪郭。
///
/// # 契約
/// - 拒む: 大きさが有限でないペンと線は `WideDrawing`、多過ぎる点は `LongDashes`
/// - 後: 点ごとの輪郭と、始めの端の輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub fn dashed((outline, course): (&Outline, Course), matrix: Matrix, width: Real, (look, dashes): (Look, &Dashes)) -> Result<Vec<Contour>, Refusal> {
    let Some(pen) = Pen::new(matrix, width)? else { return Ok(Vec::new()) };
    let join = if course == Course::Round { Join::Round } else { look.join };
    let lengths = dashes.measured(width);
    let period = lengths.iter().fold(Double::ZERO, |sum, length| sum + *length);
    let still = period.equals(Double::ZERO);
    let phase = if still && matches!(course, Course::Line | Course::Point) { Double::ZERO } else { phase(period, Double::of(dashes.offset) * Double::of(width.abs()))? };
    if course == Course::Point {
        return Ok(if starts_inked(&lengths, phase) { outline.contours.iter().map(|contour| dotted(&pen, Way::straight(matrix, contour.start), (join, still))).collect() } else { Vec::new() });
    }
    if course == Course::Line && still {
        return Ok(outline.contours.iter().filter_map(|contour| lined(&pen, contour, matrix, join)).collect());
    }
    let cycle = Cycle { phase, period, scale: (SHORTEST / period).larger(Double::ONE) };
    let mut made = Vec::new();
    for contour in &outline.contours {
        let mut threads = Vec::new();
        for run in contour.runs() {
            threads.push(Thread::new(run, (course, matrix), (&lengths, cycle))?);
        }
        let seam = Seam::of(&threads);
        made.extend(threads.iter().flat_map(|thread| thread.strung((&pen, matrix, join), seam, look)));
    }
    Ok(made)
}
