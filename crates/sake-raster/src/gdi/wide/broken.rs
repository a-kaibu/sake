//! 破線の太いペン: 通り道を点灯の区間に切る (guest/gdiwidedash.golden)。
use sake_num::{Absent, OrAbsent};

use super::Cap;
use super::track::{Stop, Track, Way};
use crate::gdi::styled::UserRuns;

/// 太いペンの破線の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// PS_DASH。
    Dash,
    /// PS_DOT。
    Dot,
    /// PS_DASHDOT。
    DashDot,
    /// PS_DASHDOTDOT。
    DashDotDot,
    /// PS_USERSTYLE。長さは画素。
    User(UserRuns),
}

impl Broken {
    /// 太さ `width` 画素、端の形 `cap` のペンの、点灯から始まる一周の長さ (28.4)。
    ///
    /// 決まった模様は太さを単位に数え、端が出るキャップでは点灯を 1 単位縮めて消灯を延ばす。利用者の模様は画素で数える。
    pub(super) fn cycle(&self, width: u32, cap: Cap) -> Vec<u64> {
        let units: &[u64] = match *self {
            Broken::Dash => &[3, 1],
            Broken::Dot => &[1, 1],
            Broken::DashDot => &[3, 1, 1, 1],
            Broken::DashDotDot => &[3, 1, 1, 1, 1, 1],
            Broken::User(runs) => return runs.cycle(16),
        };
        let unit = u64::from(width).saturating_mul(16);
        let shift = u64::from(cap != Cap::Flat);
        units.iter().enumerate().map(|(index, &run)| {
            let run = if index % 2 == 0 { run.saturating_sub(shift) } else { run.saturating_add(shift) };
            run.saturating_mul(unit)
        }).collect()
    }
}

/// 破線に切れない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uncut {
    /// 帯の数が [`MOST_RUNS`] を越える。
    TooMany,
    /// 長さの刻みを細かくすると、切る点が変わる。Windows がどちらへ丸めるかは、長さの測り方の細部で決まる。
    Undecided,
}

/// 一つの点灯の区間をなぞる通り道。
pub(super) struct Dash {
    /// 区間の通り道。
    pub(super) track: Track,
    /// 閉じた通り道の終わりと始まりをつないだ点の番号。
    pub(super) seam: Option<usize>,
}

/// 一つの点灯の区間。
struct Piece {
    /// 区間の通り道。
    track: Track,
    /// 通り道の終わりで点灯が切れたか。
    cut: bool,
}

/// 長さの刻み: 画素の 1/65536 (28.4 の 1 単位の 1/4096)。
const FINE: i128 = 1 << 12;

/// [`FINE`] の切り捨てに依らない点かを確かめる、細かい刻み: 画素の 1/4294967296。
const FINER: i128 = 1 << 28;

/// 通り道の上の長さの測り。長さは `fine` の刻み。
struct Ruler<'a> {
    /// 測る通り道。
    track: &'a Track,
    /// 28.4 の 1 単位を分ける数。
    fine: i128,
    /// 各線の始まりまでの長さと、その線の長さ。
    spans: Vec<(i128, i128)>,
    /// 全体の長さ。
    length: i128,
}

/// 線の長さ。差の各成分を画素へ切り下げてから測り、刻みへ切り捨てる。
fn measure(chord: (i128, i128), fine: i128) -> i128 {
    let whole = |delta: i128| delta.div_euclid(16).saturating_mul(16).saturating_mul(fine);
    let (x, y) = (whole(chord.0), whole(chord.1));
    x.saturating_mul(x).saturating_add(y.saturating_mul(y)).isqrt()
}

impl<'a> Ruler<'a> {
    /// `track` の、刻み `fine` の測り。
    fn new(track: &'a Track, fine: i128) -> Ruler<'a> {
        let mut spans = Vec::with_capacity(track.ways.len());
        let mut length = 0i128;
        for way in &track.ways {
            let span = measure(way.chord, fine);
            spans.push((length, span));
            length = length.saturating_add(span);
        }
        Ruler { track, fine, spans, length }
    }

    /// 線 `index` の始まりの点から長さ `at` の所までの点。点は実際の線の上に、測った長さの比で置く。線が無ければ `None`。
    fn point(&self, index: usize, at: i128) -> Option<Stop> {
        let (from, way) = (self.track.stops.get(index)?, self.track.ways.get(index)?);
        let &(start, span) = self.spans.get(index)?;
        let part = at.saturating_sub(start);
        let along = |from: i128, chord: i128| {
            let step = chord.saturating_mul(part);
            // 最も近い整数へ (真ん中は 0 から遠い側へ)。
            let size = step.saturating_abs().saturating_mul(2).saturating_add(span).checked_div(span.saturating_mul(2)).absent(Absent::DividedByZero, 0);
            from.saturating_add(size.saturating_mul(step.signum()))
        };
        Some(Stop { at: (along(from.at.0, way.chord.0), along(from.at.1, way.chord.1)), smooth: false })
    }

    /// 長さ `from` から `to` までの通り道。`from` が点にあれば出る線から、`to` が点にあれば入る線まで。
    fn piece(&self, from: i128, to: i128) -> Option<Piece> {
        let mut index = self.spans.partition_point(|&(start, _)| start <= from).checked_sub(1)?;
        let end = to.min(self.length);
        let mut stops = vec![self.point(index, from)?];
        let mut ways: Vec<Way> = Vec::new();
        while let Some(&(next, _)) = self.spans.get(index.saturating_add(1)) {
            if next >= end {
                break;
            }
            ways.push(*self.track.ways.get(index)?);
            index = index.saturating_add(1);
            stops.push(*self.track.stops.get(index)?);
        }
        ways.push(*self.track.ways.get(index)?);
        stops.push(self.point(index, end)?);
        Some(Piece { track: Track { stops, ways }, cut: to > self.length })
    }

    /// 一周の長さ `cycle` の点灯の帯ごとの通り道。帯の数が [`MOST_RUNS`] を越えれば `None`。
    fn pieces(&self, cycle: &[u64]) -> Option<Vec<Piece>> {
        let mut pieces = Vec::new();
        let mut from = 0u64;
        let mut runs = (0u64..).zip(cycle.iter().cycle());
        let period = cycle.iter().fold(0u64, |sum, &run| sum.saturating_add(run));
        while period > 0 && i128::from(from).saturating_mul(self.fine) < self.length {
            let Some((index, &run)) = runs.next() else { break };
            if index >= MOST_RUNS {
                return None;
            }
            let to = from.saturating_add(run);
            if index % 2 == 0 {
                pieces.extend(self.piece(i128::from(from).saturating_mul(self.fine), i128::from(to).saturating_mul(self.fine)));
            }
            from = to;
        }
        Some(pieces)
    }
}

/// 一つの輪郭を切る点灯と消灯の帯の数の限り。
pub(super) const MOST_RUNS: u64 = 1 << 17;

/// 通り道 `track` を一周の長さ `cycle` の点灯の区間に切る。
///
/// 閉じた通り道で終わりの区間が切れたときは始まりの区間とつなぎ、最初に置く。全体が一つの点灯に入れば閉じたまま返す。帯の数が [`MOST_RUNS`] を
/// 越えるか、長さの刻みを [`FINER`] にすると切る点が変われば [`Uncut`]。
pub(super) fn cut(track: &Track, cycle: &[u64]) -> Result<Vec<Dash>, Uncut> {
    let Some(mut pieces) = Ruler::new(track, FINE).pieces(cycle) else { return Err(Uncut::TooMany) };
    let Some(finer) = Ruler::new(track, FINER).pieces(cycle) else { return Err(Uncut::TooMany) };
    if !pieces.iter().map(|piece| (&piece.track.stops, piece.cut)).eq(finer.iter().map(|piece| (&piece.track.stops, piece.cut))) {
        return Err(Uncut::Undecided);
    }
    let mut seam = None;
    if track.round() && pieces.last().is_some_and(|piece| piece.cut) {
        if pieces.len() == 1 {
            return Ok(vec![Dash { track: track.clone(), seam: None }]);
        }
        if let (Some(mut last), Some(first), Some(&start)) = (pieces.pop(), pieces.first_mut(), track.stops.first()) {
            last.track.stops.pop();
            seam = Some(last.track.stops.len());
            last.track.stops.push(start);
            last.track.stops.extend(first.track.stops.iter().skip(1));
            last.track.ways.append(&mut first.track.ways);
            first.track = last.track;
        }
    }
    let mut dashes: Vec<Dash> = pieces.into_iter().map(|piece| Dash { track: piece.track, seam: None }).collect();
    if let Some(first) = dashes.first_mut() {
        first.seam = seam;
    }
    Ok(dashes)
}

#[cfg(test)]
mod tests;
