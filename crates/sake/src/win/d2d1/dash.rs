//! 点線の点が、輪郭のどこからどこまでかを決める計算 (guest/d2dstroke.golden の dash.* の行)。

use super::chord::{Cycle, Edge, SHORTEST, advanced};
use crate::win::cases::D2d1Case;
use crate::win::real::{Double, Real};

/// 角と同じ位置と見る長さ。
const NEAR: Double = Double::exact(1e-6);
/// 一つの輪郭の点と間の数の限り。
const MOST: usize = 65_536;

/// 曲線の途中の、長さの無い点の、曲線の中での位置を測り直すための値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Dot {
    /// 回った数。
    turn: Double,
    /// 始めの位置。
    phase: Double,
    /// 一回りの長さ。
    period: Double,
}

/// 点線の一つの点。
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    /// 始めの位置。
    pub(super) from: Double,
    /// 終わりの位置。
    pub(super) to: Double,
    /// 始めと終わりの、線の始めの点からの長さ。
    pub(super) cuts: [Option<Double>; 2],
    /// 輪郭の始めの点から始まるか。
    pub(super) starts: bool,
    /// 閉じた輪郭の始めの点を越えて続くか。
    pub(super) joins: bool,
    /// 輪郭の終わりの点で終わるか。
    pub(super) ends: bool,
    /// 終わりの、長さの無い線の前で切れるか。
    pub(super) before_tail: bool,
    /// 曲線の途中の、長さの無い点か。
    pub(super) dot: Option<Dot>,
}

impl Dot {
    /// 線 `edge` の上の、始めと終わりの長さ。
    ///
    /// # 契約
    /// - 後: 前の回りの終わりと、次の回りの始めを、曲線の位置から測った二つの長さ @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, &Edge) -> [Double; 2])]
    pub(super) fn distances(&self, edge: &Edge) -> [Double; 2] {
        let [phase, turns] = edge.held;
        let turns = self.turn - turns;
        let end = -self.phase - phase;
        let begin = self.period - self.phase - phase;
        [begin + (turns - Double::ONE) * self.period, end + turns * self.period].map(|at| ((at - edge.place) * edge.stride).larger(Double::ZERO))
    }
}

/// ずれ `offset` を、一回り `period` の中の位置に直す。
///
/// # 契約
/// - 拒む: 一回りが 0 より大きくなければ `WideDrawing`
/// - 後: 一回りの中のずれはそのまま、他は単精度で余りを取った位置 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub(super) fn phase(period: Double, offset: Double) -> Result<Double, D2d1Case> {
    if !Double::ZERO.below(period) {
        return Err(D2d1Case::WideDrawing);
    }
    let within = |at: Double| Double::ZERO.at_most(at) && at.below(period);
    if within(offset) {
        return Ok(offset);
    }
    let (offset, cycle) = (offset.real(), period.real());
    if !cycle.is_finite() {
        return Ok(Double::ZERO);
    }
    let size = offset.abs();
    let rest = size - (size / cycle).through_int() * cycle;
    let wrapped = if offset.below(Real::ZERO) { cycle - rest } else { rest };
    let phase = Double::of(wrapped.larger(Real::ZERO).smaller(cycle));
    Ok(if within(phase) { phase } else { Double::ZERO })
}

/// 短過ぎる一回りの点と間を、線ごとに測りながら進む位置。
#[derive(Clone, Copy, Debug)]
struct Cursor {
    /// 今の線の番号。
    edge: usize,
    /// 今の線の始めの、一回りの中の位置と回った数。
    turn: [Double; 2],
}

impl Cursor {
    /// 回った数 `turn` の、一回りの中の `prefix` の終わりの位置と、線の始めの点からの長さ。
    ///
    /// # 契約
    /// - 後: 角と同じ位置なら角。輪郭の終わりより先なら無限に遠い位置 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, &[Edge], (Double, Double), Cycle) -> (Double, Option<Double>))]
    fn cut(&mut self, edges: &[Edge], (prefix, turn): (Double, Double), cycle: Cycle) -> (Double, Option<Double>) {
        while let Some(edge) = edges.get(self.edge) {
            if !edge.advances() {
                self.edge = self.edge.saturating_add(1);
                continue;
            }
            let [held, turns] = self.turn;
            let place = prefix - cycle.phase - held;
            let distance = (place + (turn - turns) * cycle.period) * edge.unit - edge.ahead;
            if edge.turns() && (distance - edge.length).abs().below(NEAR) {
                self.edge = self.edge.saturating_add(1);
                self.turn = [prefix - cycle.phase, turn];
                return (edge.to, None);
            }
            if distance.at_most(edge.length) {
                if edge.from.equals(Double::ZERO) && distance.below(Double::ZERO) {
                    return (distance / edge.stride, None);
                }
                let distance = distance.larger(Double::ZERO);
                let at = edge.from + distance / edge.stride;
                return (at, at.below(edge.to).then_some(distance));
            }
            if edge.turns() {
                let length = (edge.ahead + edge.length) * (Double::ONE / edge.unit);
                let [next, more] = advanced(held, length, cycle.period, cycle.period - cycle.phase);
                self.turn = [next, turns + more];
            }
            self.edge = self.edge.saturating_add(1);
        }
        (Double::ONE / Double::ZERO, None)
    }
}

/// 輪郭の線と、点と間の一回り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Ruler<'a> {
    /// 輪郭の線。
    pub(super) edges: &'a [Edge],
    /// 一回り。
    pub(super) cycle: Cycle,
    /// 始めの点へつながる輪郭か。
    pub(super) closed: bool,
}

/// 点と間を順にたどる途中。
#[derive(Clone, Debug)]
struct Progress {
    /// 今の始めの位置。
    from: Double,
    /// 始めの位置の、線の始めの点からの長さ。
    cut: Option<Double>,
    /// 角に合わせて足したずれ。
    moved: Double,
    /// 角から測り直す線。
    anew: Option<Edge>,
    /// 決めた点。
    spans: Vec<Span>,
}

/// 点か間の一つの終わり。
#[derive(Clone, Copy, Debug)]
struct Mark {
    /// 点と間の並びの番号。偶数は点。
    index: usize,
    /// 回った数。
    turn: Double,
    /// 一回りの中の終わりの位置。
    prefix: Double,
}

impl Ruler<'_> {
    /// 輪郭の長さ。
    ///
    /// # 契約
    /// - 後: 最後の線の終わりの位置。線が無ければ 0
    fn length(&self) -> Double {
        self.edges.last().map_or(Double::ZERO, |edge| edge.to)
    }

    /// 位置 `at` のすぐ近くの、輪郭の途中の角の位置。
    ///
    /// # 契約
    /// - 拒む: 近くに角が無ければ `None`
    /// - 後: 長さの差が [`NEAR`] より小さい角 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn corner(&self, at: Double) -> Option<Double> {
        let margin = self.edges.iter().map(|edge| NEAR / edge.stride).fold(NEAR, Double::larger);
        let first = self.edges.partition_point(|edge| edge.to.at_most(at - margin));
        let length = self.length();
        let edges = self.edges.get(first..).unwrap_or_default();
        let end = edges.partition_point(|edge| edge.to.below(at + margin) && edge.to.below(length));
        edges.iter().take(end)
            .find(|edge| edge.advances() && edge.turns() && ((edge.to - at).abs() * edge.stride).below(NEAR))
            .map(|edge| edge.to)
    }

    /// 直線の途中の位置 `at` の、線の始めの点からの長さを、点と間の長さで測り直す。
    ///
    /// # 契約
    /// - 拒む: 倍率の掛かる直線の途中でなければ `None`
    /// - 後: 回った数と位置から測った長さ @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn local(&self, at: Double, mark: Mark) -> Option<Double> {
        let Cycle { phase, period, scale } = self.cycle;
        let one = Double::ONE;
        let edge = self.edges.get(self.edges.partition_point(|edge| edge.to.at_most(at)))?;
        if edge.curve.is_some() || !edge.from.below(at) {
            return None;
        }
        if edge.stride != one {
            let [held, turns] = edge.turn;
            let place = mark.prefix - phase - held;
            return Some(((place + (mark.turn - turns) * period) * edge.unit).larger(Double::ZERO));
        }
        one.below(scale).then(|| {
            let start = edge.from * (one / scale);
            let turns = ((start + phase) / period).floored();
            let held = (start - turns * period) + phase;
            (((mark.prefix - held) + (mark.turn - turns) * period) * scale - edge.slip).larger(Double::ZERO)
        })
    }

    /// 点か間 `mark` の終わりの位置と、線の始めの点からの長さ。
    ///
    /// # 契約
    /// - 後: 角の近くなら角。角からは位置を測り直す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    /// - 変える: progress
    fn cut(&self, progress: &mut Progress, mark: Mark) -> (Double, Option<Double>) {
        let Cycle { phase, period, scale } = self.cycle;
        let period = period.larger(SHORTEST);
        let prefix = (mark.prefix * scale).smaller(period);
        let turned = if Double::ZERO.below(mark.turn) { mark.turn * period } else { Double::ZERO };
        let nominal = (prefix - phase * scale) + turned + progress.moved;
        let to = self.corner(nominal).map_or(nominal, |corner| {
            progress.moved = progress.moved + (corner - nominal);
            if mark.index & 1 == 0 || (self.closed && corner == nominal) {
                let next = self.edges.get(self.edges.partition_point(|edge| edge.to.at_most(corner)));
                progress.anew = next.filter(|edge| edge.curve.is_none() && edge.from == corner).copied();
            }
            corner
        });
        let cut = if to == nominal && progress.moved.equals(Double::ZERO) { self.local(to, mark) } else { None };
        let cut = cut.or_else(|| {
            let edge = progress.anew?;
            (edge.from.below(to) && to.below(edge.to)).then(|| (to - edge.from) * edge.stride)
        });
        (to, cut)
    }

    /// 終わりの位置 `to` が、輪郭の終わりの点と同じと見る近さか。`cut` は測り直した長さ。
    ///
    /// # 契約
    /// - 後: 輪郭の終わりとの差が [`NEAR`] より小さいか、最後の直線の長さに届けば `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn reaches(&self, to: Double, cut: Option<Double>) -> bool {
        let (zero, length) = (Double::ZERO, self.length());
        if (self.closed && to.equals(length)) || !zero.below(length) {
            return false;
        }
        let stride = self.edges.iter().rfind(|edge| edge.advances()).map_or(Double::ONE, |edge| edge.stride);
        let rest = (to - length) * stride;
        rest.abs().below(NEAR) || (rest.below(zero) && cut.is_none() && self.edges.last().is_some_and(|edge| {
            let shortfall = edge.length - (rest + (edge.to - edge.from) * stride);
            edge.curve.is_none() && edge.advances() && zero.at_most(shortfall) && shortfall.below(NEAR)
        }))
    }

    /// 輪郭の終わりの点で終わる、点か間の並びの `index` 番目。
    ///
    /// # 契約
    /// - 拒む: 閉じた輪郭か、長さの無い線で終わる輪郭か、もう終わりまで点のある輪郭の間なら `None`
    /// - 後: 点なら輪郭の終わりまでの点。間なら、終わりの点だけの長さの無い点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, &Progress, usize) -> Option<Span>)]
    fn last(&self, progress: &Progress, index: usize) -> Option<Span> {
        let (zero, length, from) = (Double::ZERO, self.length(), progress.from);
        let tail = self.edges.last().is_some_and(|edge| !edge.advances());
        let span = Span { from: length, to: length, cuts: [None; 2], starts: false, joins: false, ends: true, before_tail: false, dot: None };
        if index & 1 == 0 {
            return Some(Span { from: from.larger(zero).smaller(length), cuts: [progress.cut, None], starts: from.below(zero) || index == 0, before_tail: tail && from.below(length), ..span });
        }
        (!self.closed && !tail && progress.spans.last().is_none_or(|span| span.to.below(length))).then_some(span)
    }

    /// 点と間の長さ `lengths` (偶数の並び) を繰り返して輪郭に置いた、点の並び。
    ///
    /// # 契約
    /// - 拒む: 点と間が [`MOST`] 個で終わりに届かなければ `LongDashes`
    /// - 後: 輪郭の始めから順の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, &[Double]) -> Result<Vec<Span>, D2d1Case>)]
    pub(super) fn spans(&self, lengths: &[Double]) -> Result<Vec<Span>, D2d1Case> {
        let (zero, length) = (Double::ZERO, self.length());
        let Cycle { phase, scale, .. } = self.cycle;
        let mut cursor = self.edges.iter().any(|edge| Double::ONE.below(edge.unit)).then_some(Cursor { edge: 0, turn: [zero; 2] });
        let mut progress = Progress { from: -(phase * scale), cut: None, moved: zero, anew: None, spans: Vec::new() };
        let (mut turn, mut prefix) = (zero, zero);
        for (index, dash) in lengths.iter().cycle().take(MOST).enumerate() {
            let wraps = index > 0 && index.is_multiple_of(lengths.len());
            if wraps {
                (turn, prefix) = (turn + Double::ONE, zero);
            }
            prefix = prefix + *dash;
            let mark = Mark { index, turn, prefix };
            let (to, cut) = match &mut cursor {
                Some(cursor) => cursor.cut(self.edges, (prefix, turn), self.cycle),
                None => self.cut(&mut progress, mark),
            };
            if self.reaches(to, cut) {
                let last = self.last(&progress, index);
                progress.spans.extend(last);
                return Ok(progress.spans);
            }
            let from = progress.from;
            let done = self.closed || progress.spans.last().is_some_and(|span| length.at_most(span.to));
            if length.below(from) || (length.at_most(from) && done) {
                return Ok(progress.spans);
            }
            if index & 1 == 0 && zero.at_most(to) {
                let dot = (cursor.is_none() && wraps && dash.equals(zero)).then_some(Dot { turn, phase: phase * scale, period: self.cycle.period.larger(SHORTEST) });
                progress.spans.push(Span {
                    from: from.larger(zero),
                    to: to.smaller(length),
                    cuts: [progress.cut, cut],
                    starts: from.below(zero) || index == 0,
                    joins: self.closed && length.below(to),
                    ends: false,
                    before_tail: false,
                    dot,
                });
            }
            (progress.from, progress.cut) = (to, cut);
        }
        Err(D2d1Case::LongDashes)
    }
}
