//! 太いペンの通り道: 輪郭の点と、点の間を進む向き。
use super::Pt;
use super::pen::{add, opposite, plus};
use crate::gdi::bezier;
use crate::gdi::figure::{Figure, Segment, Spot};

/// 輪郭の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stop {
    /// 28.4 の点。
    pub(super) at: Pt,
    /// 曲線の途中の点か。
    pub(super) smooth: bool,
}

/// 太いペンの通り道。隣り合う点は離れている。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Track {
    /// 点。閉じた輪郭でも、始まりの点は最初の一度だけ。
    pub(super) stops: Vec<Stop>,
    /// 点から次の点へ進む向き。閉じた輪郭では、終わりの点から始まりの点への向きもある。
    pub(super) ways: Vec<Pt>,
}

/// 28.4 の点を広い整数で読む。
fn wide(at: Spot) -> Pt {
    (i128::from(at.0), i128::from(at.1))
}

/// `from` から `to` への向き。
const fn way(from: Pt, to: Pt) -> Pt {
    plus(to, opposite(from))
}

impl Track {
    /// 輪郭 `figure` の通り道。
    ///
    /// 曲線は折れ線にして、最初の線は曲線の始まりの接線の向き、最後の線は終わりの接線の向きに進むものとして扱う
    /// (guest/widenpath.golden)。長さの無い線は除く。
    pub(super) fn new(figure: &Figure) -> Track {
        let start = wide(figure.start);
        let mut track = Track { stops: vec![Stop { at: start, smooth: false }], ways: Vec::new() };
        let mut from = figure.start;
        for segment in &figure.segments {
            match *segment {
                Segment::Line(end) => track.reach(wide(end), None, false),
                Segment::Curve([first, second, end]) => {
                    let chords = bezier::flatten([from, first, second, end]);
                    let tangent = |from: Spot, others: [Spot; 3]| others.into_iter().find(|&other| other != from).map(|other| way(wide(from), wide(other)));
                    let entry = tangent(from, [first, second, end]);
                    let leave = tangent(end, [second, first, from]).map(opposite);
                    let last = chords.len().saturating_sub(1);
                    for (index, &at) in chords.iter().enumerate() {
                        let heading = if index == last { leave } else if index == 0 { entry } else { None };
                        track.reach(wide(at), heading, index != last);
                    }
                }
            }
            from = segment.end();
        }
        if figure.closed {
            match track.stops.last() {
                Some(last) if track.stops.len() > 1 && last.at == start => {
                    track.stops.pop();
                }
                Some(&last) if last.at != start => track.ways.push(way(last.at, start)),
                _ => {}
            }
        }
        track
    }

    /// 次の点まで進む。
    fn reach(&mut self, at: Pt, heading: Option<Pt>, smooth: bool) {
        let Some(last) = self.stops.last_mut() else { return };
        if last.at == at {
            last.smooth &= smooth;
            return;
        }
        let chord = way(last.at, at);
        self.ways.push(heading.unwrap_or(chord));
        self.stops.push(Stop { at, smooth });
    }

    /// 点の番号 `index` の、入る向きと出る向き。閉じた輪郭の始まりの点へは、終わりの点から入る。
    pub(super) fn turn(&self, index: usize) -> Option<(Pt, Pt)> {
        let before = index.checked_sub(1).or_else(|| self.ways.len().checked_sub(1))?;
        Some((*self.ways.get(before)?, *self.ways.get(index)?))
    }

    /// 点の数。
    pub(super) const fn len(&self) -> usize {
        self.stops.len()
    }

    /// 閉じた輪を成すか。
    pub(super) const fn round(&self) -> bool {
        self.stops.len() > 1 && self.ways.len() == self.stops.len()
    }
}

/// 折れ目の向き。0 はまっすぐ、負なら右が外側、正なら左が外側。
pub(super) const fn bend(before: Pt, after: Pt) -> i128 {
    let cross = super::pen::cross(before, after);
    if cross != 0 {
        return cross.signum();
    }
    if add(before.0.saturating_mul(after.0), before.1.saturating_mul(after.1)) >= 0 {
        return 0;
    }
    // 真後ろへ折り返すときの外側は、向きの象限で決まる。
    let mirrored = (before.0 >= 0) != (before.1 >= 0);
    let (across, down) = (before.0.saturating_abs(), before.1.saturating_abs());
    let steep = down > across || (down == across && before.1 > 0);
    if mirrored == steep { 1 } else { -1 }
}
