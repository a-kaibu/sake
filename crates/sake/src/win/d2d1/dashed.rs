//! 点線の縁の輪郭 (guest/d2dstroke.golden の dash.* の行)。

use super::chord::{Course, Cycle, Edge, SHORTEST, edges, normal};
use super::cover::bounds;
use super::dash::{Ruler, Span, phase};
use super::figure::{Contour, Kind, Outline};
use super::marks::{Rim, Run};
use super::matrix::Matrix;
use super::pen::{Cap, Pen, Stretch, Way};
use super::rail::{Join, Rails, spot};
use super::stroke::Stroke;
use super::widen::Look;
use crate::win::cases::D2d1Case;
use crate::win::real::{Double, Real};

/// 点線の書式。
#[derive(Clone, Debug)]
pub(super) struct Dashes {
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
    pub(super) fn of(stroke: &Stroke) -> Option<Dashes> {
        let lengths: Vec<Real> = stroke.dashes.iter().copied().map(Real::from_bits).collect();
        (!lengths.is_empty()).then_some(Dashes { lengths, offset: stroke.offset })
    }

    /// 種類 `course` の輪郭を、点線でなく実線で引くか。
    ///
    /// # 契約
    /// - 後: 長さに NaN があるか、つぶれた長方形でなくて長さが全て 0 なら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn solid(&self, course: Course) -> bool {
        self.lengths.iter().any(|length| !length.equals(*length)) || (!matches!(course, Course::Line | Course::Point) && self.lengths.iter().all(|length| length.is_zero()))
    }

    /// 太さ `width` の線の点と間の長さ。偶数の並びにする。
    ///
    /// # 契約
    /// - 後: 太さを掛けた大きさの並び。奇数なら二度並べる @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, Real) -> Vec<Double>)]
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
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([Real; 4]) -> Course)]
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
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Outline, &[[Real; 6]]) -> (Outline, Course))]
pub(super) fn coursed(outline: &Outline, stages: &[Matrix]) -> (Outline, Course) {
    let placed = stages.iter().fold(outline.clone(), |outline, matrix| outline.through(*matrix));
    let rect = match outline.kind {
        Kind::Rectangle(rect) => rect,
        Kind::Round(..) => return (placed, Course::Round),
        Kind::Path => return (placed, Course::Path),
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
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&Pen, [Way; 4], [Way; 4], (Join, bool)) -> Contour)]
fn sided(pen: &Pen, points: [Way; 4], ways: [Way; 4], (join, sides): (Join, bool)) -> Contour {
    let ([p, q, r, s], [first, second, third, fourth]) = (points, ways);
    let mut rails = Rails::new(pen, p, pen.aim(first));
    let [right, left] = rails.starts();
    for (point, from, to) in [(q, first, second), (r, second, third), (s, third, fourth), (p, fourth, first)] {
        if sides {
            rails.extend(pen, point, rails.aim);
        }
        rails.corner(pen, [from, to], join);
    }
    rails.contour(&[Stretch::Line(left)], &[Stretch::Line(right)])
}

/// 点線を引く途中の、変わらない値。
#[derive(Clone, Copy, Debug)]
struct Tracer<'a> {
    /// ペン。
    pen: &'a Pen,
    /// 輪郭の線。
    edges: &'a [Edge],
    /// 角。
    join: Join,
    /// 始めの点へつながる線か。
    closed: bool,
    /// 始めの点から始まる線。
    head: Option<&'a Edge>,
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
            if whole { edges.iter().rposition(Edge::advances).unwrap_or(first) } else { first }
        };
        let head = edges.get(first);
        let dot = span.dot.zip(head).filter(|(_, edge)| edge.curve.is_some() && edge.from.below(span.from) && span.from.below(edge.to));
        let last = edges.partition_point(|edge| edge.to.below(span.to)).min(most);
        let last = if self.seam(span, end) {
            most
        } else if span.starts && span.from.equals(zero) && span.to.equals(zero) && head.is_some_and(|edge| !edge.advances()) {
            edges.partition_point(|edge| edge.to.equals(zero)).min(most)
        } else if span.to.equals(end.to) && span.from.below(span.to) && !span.ends {
            let closing = edges.iter().skip(last.saturating_add(1)).take_while(|edge| {
                !edge.advances() && edge.to.equals(span.to) && (edge.curve.is_some() || span.joins)
            });
            last.saturating_add(closing.count())
        } else {
            last
        };
        Reach { first, last, dot: dot.map(|(dot, edge)| dot.distances(edge)) }
    }

    /// 長さの無い閉じた輪郭を、一周する点か。
    ///
    /// # 契約
    /// - 後: 閉じた輪郭の長さが 0 で、始めの点を越える点なら `true`
    const fn seam(&self, span: &Span, end: &Edge) -> bool {
        self.closed && end.to.equals(Double::ZERO) && span.joins
    }

    /// 前の線を飛ばした角の形。
    ///
    /// # 契約
    /// - 後: 旗で丸めない角は [`Look::after`] の角
    fn joint(&self, edge: &Edge) -> Join {
        Look::after(self.join.rounded(edge.round), edge.skipped)
    }

    /// 点 `span` の、始めの点とそこの向き。
    ///
    /// # 契約
    /// - 後: 線 `edge` の上の点と、端の形の向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Edge, &Span, Option<[Double; 2]>) -> (Way, Way))]
    fn begin(edge: &Edge, span: &Span, dot: Option<[Double; 2]>) -> (Way, Way) {
        let [cut, _] = span.cuts;
        let zero = Double::ZERO;
        if let (Some([from, _]), Some(curve)) = (dot, edge.curve) {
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
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Edge, &Span, Option<[Double; 2]>) -> (Way, Way))]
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
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, &Span, [Cap; 2]) -> Option<Contour>)]
    fn trace(&self, span: &Span, [begin, finish]: [Cap; 2]) -> Option<Contour> {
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
                        rails.extend(pen, point, rails.aim);
                    }
                    edge.tangent
                };
                from = [point, incoming];
            }
            let stops = span.to.below(end.to) || (self.closed && !span.joins) || span.before_tail;
            if stops && span.from.below(span.to) && self.edges.get(last).is_some_and(|edge| edge.curve.is_none() && edge.to == span.to) {
                rails.extend(pen, rails.at, rails.aim);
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
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn((&Outline, Course), [Real; 6], Real, (Look, &Dashes)) -> Result<Vec<Contour>, D2d1Case>)]
pub(super) fn dashed((outline, course): (&Outline, Course), matrix: Matrix, width: Real, (look, dashes): (Look, &Dashes)) -> Result<Vec<Contour>, D2d1Case> {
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

/// 位置 `phase` が、点と間 `lengths` の点の中か。
///
/// # 契約
/// - 後: 始めの位置か、点の始めより後で終わりまでなら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&[Double], Double) -> bool)]
fn starts_inked(lengths: &[Double], phase: Double) -> bool {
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
fn dotted(pen: &Pen, at: Way, look: (Join, bool)) -> Contour {
    let (zero, one) = (Double::ZERO, Double::ONE);
    sided(pen, [at; 4], [Way { x: one, y: zero }, Way { x: zero, y: one }, Way { x: -one, y: zero }, Way { x: zero, y: -one }], look)
}

/// 幅か高さの一方が無い長方形 `contour` の、点と間の長さが全て 0 の点線の縁。
///
/// # 契約
/// - 拒む: 線が三つの長方形でなければ `None`
/// - 後: 長さの無い辺も直角の向きで回る輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&Pen, &Contour, [Real; 6], Join) -> Option<Contour>)]
fn lined(pen: &Pen, contour: &Contour, matrix: Matrix, join: Join) -> Option<Contour> {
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
struct Thread {
    /// 線の輪郭と端。
    run: Run,
    /// 点線の位置を持つ線。
    edges: Vec<Edge>,
    /// 点。
    spans: Vec<Span>,
}

/// 閉じた輪郭の始めの点の、つながり方。
#[derive(Clone, Copy, Debug)]
struct Seam<'a> {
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
    ///
    /// 篩型で絞らない: 並びはどれでも (端を見るだけ)
    #[flux_rs::spec(fn(&[Thread]) -> Seam)]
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
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(Run, (Course, [Real; 6]), (&[Double], Cycle)) -> Result<Thread, D2d1Case>)]
    fn new(run: Run, (course, matrix): (Course, Matrix), (lengths, cycle): (&[Double], Cycle)) -> Result<Thread, D2d1Case> {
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
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, (&Pen, [Real; 6], Join), Seam, Look) -> Vec<Contour>)]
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
