//! 点線を引く輪郭を、点線の位置を測れる線の並びにする計算 (guest/d2dstroke.golden の dash.* の行)。
//!
//! 位置は変換する前の長さで測る。曲線は分けた線の長さを、変換の逆で測る。

use super::figure::{Contour, Piece, same};
use super::matrix::Matrix;
use super::pen::Way;
use super::widen::{short, stations, tangents, tiny};
use crate::win::cases::D2d1Case;
use crate::win::real::{Double, Real};

/// 点と間の一回りの、最も短い長さ (単精度の 0.1)。
pub(super) const SHORTEST: Double = Double::from_bits(0x3FB9_9999_A000_0000);

/// 点線を引く輪郭の種類。長方形は短い辺も飛ばさない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Course {
    /// 道。
    Path,
    /// 角の丸い長方形か楕円。
    Round,
    /// 長方形。
    Rectangle,
    /// 幅か高さの一方が無い長方形。
    Line,
    /// 幅も高さも無い長方形。
    Point,
}

/// 曲線を分けた線の、曲線の中での役。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bend {
    /// 始めの点の曲線の向き。
    pub(super) entry: Way,
    /// 終わりの点の曲線の向き。
    pub(super) exit: Way,
    /// 曲線の始めの線か。
    pub(super) first: bool,
    /// 曲線の終わりの線か。
    pub(super) last: bool,
}

/// 輪郭の一本の線。
#[derive(Clone, Copy, Debug)]
struct Chord {
    /// 始めの点。
    start: Way,
    /// 終わりの点。
    finish: Way,
    /// 変換する前の長さ。曲線には無い。
    source: Option<Double>,
    /// 曲線の役。
    curve: Option<Bend>,
    /// 長さの無い長方形の辺の向き。
    side: Option<Way>,
    /// 前の線を飛ばしたか。
    skipped: bool,
    /// 前の線との角を丸めるか。
    round: bool,
}

/// 点線の位置を持つ一本の線。
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    /// 始めの点。
    pub(super) start: Way,
    /// 終わりの点。
    pub(super) finish: Way,
    /// 塗る先の座標の向き。長さの無い線では、辺か曲線の向き。
    pub(super) tangent: Way,
    /// 始めの位置。
    pub(super) from: Double,
    /// 終わりの位置。
    pub(super) to: Double,
    /// 始めの位置と、曲線の長さで測った位置とのずれ。
    pub(super) slip: Double,
    /// 位置の 1 が進む、変換する前の長さ。
    pub(super) stride: Double,
    /// 点と間の長さの 1 が進む、変換する前の長さ。
    pub(super) unit: Double,
    /// 始めの点の、一回りの中の位置と回った数 (点と間の長さで測る)。
    pub(super) turn: [Double; 2],
    /// 変換する前の長さ 1 の向き。
    pub(super) direction: Way,
    /// 変換する前の長さ。
    pub(super) length: Double,
    /// 曲線の役。
    pub(super) curve: Option<Bend>,
    /// 曲線の始めからの長さ。
    pub(super) ahead: Double,
    /// 曲線の始めからの位置。
    pub(super) place: Double,
    /// 曲線の始めの、一回りの中の位置と回った数。
    pub(super) held: [Double; 2],
    /// 前の線を飛ばしたか。
    pub(super) skipped: bool,
    /// 前の線との角を丸めるか。
    pub(super) round: bool,
}

/// 点と間の一回りの長さと、始めの位置。
#[derive(Clone, Copy, Debug)]
pub(super) struct Cycle {
    /// 始めの位置。
    pub(super) phase: Double,
    /// 一回りの長さ。
    pub(super) period: Double,
    /// 短過ぎる一回りを [`SHORTEST`] まで伸ばす倍率。
    pub(super) scale: Double,
}

impl Edge {
    /// 位置 `at` の、始めの点からの長さ。
    ///
    /// # 契約
    /// - 後: 始めの点より前なら 0 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn distance(&self, at: Double) -> Double {
        if at.at_most(self.from) { Double::ZERO } else { (((at - self.from) - self.slip) * self.stride).larger(Double::ZERO) }
    }

    /// 始めの点から長さ `distance` の点。
    ///
    /// # 契約
    /// - 後: 向きの上の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn point_after(&self, distance: Double) -> Way {
        self.start + self.direction.times(distance)
    }

    /// 位置 `at` の点。`cut` は、もう測った長さ。
    ///
    /// # 契約
    /// - 後: 終わりの位置からは終わりの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn point(&self, at: Double, cut: Option<Double>) -> Way {
        if self.to.at_most(at) { self.finish } else { self.point_after(cut.unwrap_or_else(|| self.distance(at))) }
    }

    /// 曲線の役 `curve` の線の、始めの点から長さ `distance` の点の向き。
    ///
    /// # 契約
    /// - 後: 両端の向きを長さで分けた向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn heading_after(&self, curve: Bend, distance: Double) -> Way {
        let share = distance / ((self.ahead + self.length) - self.ahead);
        curve.exit.times(share) + curve.entry.times(Double::ONE - share)
    }

    /// 位置 `at` の点の向き。`cut` は、もう測った長さ。
    ///
    /// # 契約
    /// - 後: 直線は線の向き、曲線は [`Edge::heading_after`] の向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn heading(&self, at: Double, cut: Option<Double>) -> Way {
        match self.curve {
            None => self.direction,
            Some(curve) if self.to.at_most(at) => curve.exit,
            Some(curve) => self.heading_after(curve, cut.unwrap_or_else(|| self.distance(at))),
        }
    }

    /// 始めの点の向き。
    ///
    /// # 契約
    /// - 後: 曲線なら曲線の向き
    pub(super) fn entry(&self) -> Way {
        self.curve.map_or(self.tangent, |curve| curve.entry)
    }

    /// 終わりの点の向き。
    ///
    /// # 契約
    /// - 後: 曲線なら曲線の向き
    pub(super) fn exit(&self) -> Way {
        self.curve.map_or(self.tangent, |curve| curve.exit)
    }

    /// 直線か、曲線の終わりの線か。
    ///
    /// # 契約
    /// - 後: 終わりの点が輪郭の角なら `true`
    pub(super) fn turns(&self) -> bool {
        self.curve.is_none_or(|curve| curve.last)
    }

    /// 長さのある線か。
    ///
    /// # 契約
    /// - 後: 長さが 0 でなければ `true`
    pub(super) const fn advances(&self) -> bool {
        Double::ZERO.below(self.length)
    }
}

/// 行列 `matrix` で移した長方形の、`side` 番目の辺に直角の向き。
///
/// # 契約
/// - 後: 逆の行列の行の倍数 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[flux_rs::spec(fn([Real; 6], usize) -> Way)]
pub(super) fn normal([xx, xy, yx, yy, _, _]: Matrix, side: usize) -> Way {
    let [a, b, c, d] = [xx, xy, yx, yy].map(Double::of);
    match side & 3 {
        0 => Way { x: d, y: -c },
        1 => Way { x: -b, y: a },
        2 => Way { x: -d, y: c },
        _ => Way { x: b, y: -a },
    }
}

/// 輪郭を線に分ける途中。
#[derive(Clone, Debug)]
struct Walker {
    /// 分けた線。
    chords: Vec<Chord>,
    /// 変換する前の、今の点。
    source: [Real; 2],
    /// 塗る先の、今の点。
    at: Way,
    /// 前の線を飛ばしたか。
    skipped: bool,
    /// 今の線の、前の線との角を丸めるか。
    round: bool,
}

impl Walker {
    /// 種類 `course` の輪郭の `index` 番目の直線で、点 `to` へ進む。`own` は輪郭が持つ線か (閉じる線でない)。
    ///
    /// # 契約
    /// - 後: 飛ばさない線が一つ増える。長方形の長さの無い辺は、直角の向きを持つ線になる @test(sake::guests d2dstroke::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, Course, [Real; 6], [Real; 2], (usize, bool)))]
    fn line(&mut self, course: Course, matrix: Matrix, to: [Real; 2], (index, own): (usize, bool)) {
        let start = self.at;
        if same(self.source, to) {
            if !matches!(course, Course::Rectangle | Course::Line) {
                self.skipped |= course != Course::Round && own;
                return;
            }
            let [xx, xy, yx, yy, _, _] = matrix.map(Double::of);
            let flipped = course == Course::Rectangle && (xx * yy - xy * yx).below(Double::ZERO);
            let side = normal(matrix, index);
            let side = if flipped { -side } else { side };
            if !side.meets(Way::NONE) {
                self.chords.push(Chord { start, finish: start, source: Some(Double::ZERO), curve: None, side: Some(side), skipped: false, round: self.round });
            }
            return;
        }
        let finish = Way::straight(matrix, to);
        let dropped = match course {
            Course::Rectangle | Course::Line | Course::Point => start.meets(finish),
            Course::Path | Course::Round => short(start, finish),
        };
        if dropped {
            self.skipped |= course != Course::Round;
            return;
        }
        let ([x, y], [across, down]) = (self.source.map(Double::of), to.map(Double::of));
        let run = Way { x: across - x, y: down - y };
        self.chords.push(Chord { start, finish, source: Some(run.along(run).root()), curve: None, side: None, skipped: self.skipped, round: self.round });
        (self.source, self.at, self.skipped) = (to, finish, false);
    }

    /// 種類 `course` の輪郭の曲線 `points` を分けて進む。
    ///
    /// # 契約
    /// - 後: 分けた線が増える。戻る曲線の、進まない終わりは前の線に向きだけを残す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, Course, [Real; 6], [[Real; 2]; 3]))]
    fn curve(&mut self, course: Course, matrix: Matrix, points: [[Real; 2]; 3]) {
        let ends = points.map(|point| Way::bent(matrix, point));
        if tiny(self.at, ends) {
            self.skipped |= course != Course::Round;
            return;
        }
        let [mut entry, exit] = tangents(self.at, ends);
        let mut first = true;
        for (point, exit, last) in stations(self.at, ends, exit) {
            let still = point.meets(self.at);
            if !still || (first && last) {
                let curve = Some(Bend { entry, exit, first, last });
                self.chords.push(Chord { start: self.at, finish: point, source: None, curve, side: None, skipped: first && self.skipped, round: first && self.round });
            } else if last && let Some(curve) = self.chords.last_mut().and_then(|chord| chord.curve.as_mut()) {
                (curve.exit, curve.last) = (exit, true);
            }
            if !still {
                (self.at, entry, first) = (point, exit, false);
            }
        }
        let [_, _, end] = points;
        (self.source, self.skipped) = (end, false);
    }
}

/// 種類 `course` の輪郭 `contour` を行列 `matrix` で移した線の並び。
///
/// # 契約
/// - 後: 短い線と曲線を飛ばした並び。閉じた輪郭は閉じる線も持つ @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&Contour, Course, [Real; 6]) -> Vec<Chord>)]
fn chords(contour: &Contour, course: Course, matrix: Matrix) -> Vec<Chord> {
    let mut walker = Walker { chords: Vec::new(), source: contour.start, at: Way::straight(matrix, contour.start), skipped: false, round: false };
    for (index, piece) in contour.pieces.iter().enumerate() {
        walker.round = contour.mark(index).round;
        match piece {
            Piece::Line(to) => walker.line(course, matrix, *to, (index, true)),
            Piece::Curve(points) => walker.curve(course, matrix, *points),
        }
    }
    if contour.closed {
        walker.round = contour.mark(contour.pieces.len()).round;
        walker.line(course, matrix, contour.start, (contour.pieces.len(), false));
    }
    let Walker { mut chords, skipped, .. } = walker;
    if contour.closed && skipped && chords.iter().all(|chord| chord.start.meets(chord.finish)) && let Some(head) = chords.first_mut() {
        head.skipped = true;
    }
    chords
}

/// 一回りの中の位置 `phase` から `distance` 進んだ位置と、回った数。`end` は一回りの終わりの位置。
///
/// # 契約
/// - 後: 終わりに届かなければ 0 回り @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(Double, Double, Double, Double) -> [Double; 2])]
pub(super) fn advanced(phase: Double, distance: Double, period: Double, end: Double) -> [Double; 2] {
    let left = end - phase;
    if distance.below(left) {
        return [phase + distance, Double::ZERO];
    }
    let turns = Double::ONE + ((distance - left) / period).floored();
    [(distance - turns * period) + phase, turns]
}

/// 種類 `course` の輪郭 `contour` の、行列 `matrix` の後の線に、一回り `cycle` の点線の位置を付けた並び。
///
/// # 契約
/// - 拒む: 位置が進まないか有限でない線は `WideDrawing`
/// - 後: 位置が 0 から始まり、線ごとに進む並び @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&Contour, Course, [Real; 6], Cycle) -> Result<Vec<Edge>, D2d1Case>)]
pub(super) fn edges(contour: &Contour, course: Course, matrix: Matrix, cycle: Cycle) -> Result<Vec<Edge>, D2d1Case> {
    let (zero, one) = (Double::ZERO, Double::ONE);
    let [a, b, c, d, _, _] = matrix.map(Double::of);
    let unit = one / (d * a - b * c);
    let [a, b, c, d] = [d * unit, (-b) * unit, (-c) * unit, a * unit];
    let (xx, xy, yy) = (a * a + b * b, Double::exact(2.0) * (a * c + b * d), c * c + d * d);
    let period = cycle.period.larger(SHORTEST);
    let end = period - cycle.phase * cycle.scale;
    let (mut at, mut actual, mut source_phase, mut turn) = (zero, [zero; 2], zero, [zero; 2]);
    let (mut place, mut ahead, mut pattern) = (zero, zero, zero);
    let mut edges = Vec::new();
    for Chord { start, finish, source, curve, side, skipped, round } in chords(contour, course, matrix) {
        let tangent = finish - start;
        let still = Edge { start, finish, tangent, from: at, to: at, slip: zero, stride: one, unit: one, turn, direction: tangent, length: zero, curve, ahead, place, held: actual, skipped, round };
        if start.meets(finish) && let Some(tangent) = side.or_else(|| curve.map(|curve| curve.entry)) {
            edges.push(Edge { tangent, direction: tangent, ..still });
            continue;
        }
        let Way { x, y } = tangent;
        let length = (xx * x * x + xy * x * y + yy * y * y).root();
        let known = source.unwrap_or(length);
        let stretch = tangent.along(tangent).root() / known;
        let unit = (SHORTEST / (cycle.period * stretch)).larger(one);
        let stride = unit / cycle.scale;
        let distance = known / stride;
        let to = at + distance;
        if !(at.below(to) && to.is_finite() && zero.below(length) && length.is_finite()) {
            return Err(D2d1Case::WideDrawing);
        }
        let [phase, turns] = actual;
        let slip = phase - source_phase;
        let slip = if !(period * Double::exact(0.5)).below(slip.abs()) {
            slip
        } else if slip.below(zero) {
            slip + period
        } else {
            slip - period
        };
        let edge = Edge { to, slip, stride, unit, direction: tangent.times(one / length), length, ..still };
        edges.push(edge);
        place = place + length / stride;
        ahead = ahead + length;
        pattern = pattern + length * (one / unit);
        if edge.turns() {
            let [next, more] = advanced(phase, place, period, end);
            actual = [next, turns + more];
            let [held, turned] = turn;
            let [next, more] = advanced(held, pattern, cycle.period, cycle.period - cycle.phase);
            turn = [next, turned + more];
            let [next, _] = advanced(source_phase, if source.is_some() { distance } else { place }, period, end);
            source_phase = next;
            (pattern, place, ahead) = (zero, zero, zero);
        }
        at = to;
    }
    Ok(edges)
}
