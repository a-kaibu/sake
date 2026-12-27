//! 太らせた線の左右の縁を、角と曲線の点ごとに伸ばす計算 (guest/d2dstroke.golden の style.* の行)。

use sake_num::{Absent, OrAbsent as _};

use super::figure::{Contour, Piece};
use super::pen::{Directed, Cap, HALF, Pen, Stretch, TINY, Turn, Way};
use crate::real::Double;

/// 向きが無いと見る長さの二乗。
const STILL: Double = Double::exact(1e-12);
/// 平行と見る、内積に対する外積の割合。
const PARALLEL: Double = Double::exact(1e-4);

/// 角の形 (D2D1_LINE_JOIN) と尖りの限り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// 尖らせ、限りを超えた先を切る。
    Miter(Double),
    /// 角を落とす。
    Bevel,
    /// 弧で丸める。
    Round,
    /// 尖らせ、限りを超えれば角を落とす。
    MiterOrBevel(Double),
}

impl Join {
    /// 線の旗で丸める (`round`) 角。
    ///
    /// # 契約
    /// - 後: 丸めるなら [`Join::Round`]、他は自身 @test(sake::guests d2ddash::the_default_host_matches_windows)
    #[must_use]
    pub const fn rounded(self, round: bool) -> Join {
        if round { Join::Round } else { self }
    }
}

/// 一本の縁。
#[derive(Clone, Debug)]
struct Rail {
    /// 始めの点。
    start: Way,
    /// 続く線。
    lines: Vec<Stretch>,
}

impl Rail {
    /// 終わりの点。
    fn end(&self) -> Way {
        self.lines.last().map(Stretch::end).absent(Absent::Empty, self.start)
    }

    /// 始めの線が直線なら、始めの点を `by` だけずらす。ずらしたら `true`。
    fn stretch_start(&mut self, by: Way) -> bool {
        let straight = matches!(self.lines.first(), Some(Stretch::Line(_)));
        if straight {
            self.start = self.start + by;
        }
        straight
    }

    /// 終わりの線が直線なら、終わりの点を `by` だけずらす。ずらしたら `true`。
    fn stretch_end(&mut self, by: Way) -> bool {
        match self.lines.last_mut() {
            Some(Stretch::Line(to)) => {
                *to = *to + by;
                true
            }
            Some(Stretch::Curve(_)) | None => false,
        }
    }

    /// 点の並び `points` への直線を足す。
    #[flux_rs::spec(fn(&mut Self, &[Way]))]
    fn line(&mut self, points: &[Way]) {
        self.lines.extend(points.iter().copied().map(Stretch::Line));
    }

    /// 終わりの点から始めの点まで、逆にたどる線。
    ///
    /// # 契約
    /// - 後: 並びが逆で、曲線の引く点も入れ替えた線 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn reversed(&self) -> Vec<Piece> {
        let starts = core::iter::once(self.start).chain(self.lines.iter().map(Stretch::end));
        let back = |(line, start): (&Stretch, Way)| match line {
            Stretch::Line(_) => Stretch::Line(start).piece(),
            Stretch::Curve([first, second, _]) => Stretch::Curve([*second, *first, start]).piece(),
        };
        let mut pieces: Vec<Piece> = self.lines.iter().zip(starts).map(back).collect();
        pieces.reverse();
        pieces
    }
}

/// 角で、縁の外側と内側に足す点。
#[derive(Clone, Copy, Debug)]
struct Corner {
    /// 入る線と出る線の向き。
    ways: [Way; 2],
    /// 向きの外積。
    turn: Double,
    /// 出る線の、ペンの上の向き。
    aim: Way,
    /// 角の外側の縁の、今の点と次の線の始めの点。
    outer: [Way; 2],
}

/// 太らせた線の左右の縁。
#[derive(Clone, Debug)]
pub struct Rails {
    /// 左の縁 (線からペンの向きを引いた側)。
    left: Rail,
    /// 右の縁。
    right: Rail,
    /// 最後に縁を置いた、ペンの上の向き。
    pub aim: Way,
    /// 線の上の点。
    pub at: Way,
}

impl Rails {
    /// 点 `at` で、ペン `pen` の向き `aim` から始まる縁。
    ///
    /// # 契約
    /// - 後: 左右の縁に点が一つずつある @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn new(pen: &Pen, at: Way, aim: Way) -> Rails {
        let beside = pen.beside(aim);
        let rail = |start: Way| Rail { start, lines: Vec::new() };
        Rails { left: rail(at - beside), right: rail(at + beside), aim, at }
    }

    /// 始めの右と左の点。
    #[must_use]
    pub const fn starts(&self) -> [Way; 2] {
        [self.right.start, self.left.start]
    }

    /// 終わりの左と右の点。
    #[must_use]
    pub fn ends(&self) -> [Way; 2] {
        [self.left.end(), self.right.end()]
    }

    /// 始めの端が角で始めの線が直線なら、端の角を別の点にせず、両方の縁の始めの点を `by` だけ伸ばす。
    ///
    /// # 契約
    /// - 後: 両方の縁を伸ばしたら `true` @test(sake::guests d2dfixed::the_default_host_matches_windows)
    pub fn square_start(&mut self, by: Way) -> bool {
        self.left.stretch_start(by) && self.right.stretch_start(by)
    }

    /// 終わりの端が角で終わりの線が直線なら、両方の縁の終わりの点を `by` だけ伸ばす。
    ///
    /// # 契約
    /// - 後: 両方の縁を伸ばしたら `true` @test(sake::guests d2dfixed::the_default_host_matches_windows)
    pub fn square_end(&mut self, by: Way) -> bool {
        self.left.stretch_end(by) && self.right.stretch_end(by)
    }

    /// 始めの端の線 `start` と、終わりの端の線 `finish` でつないだ輪郭。
    ///
    /// # 契約
    /// - 後: 右の縁の始めから、始めの端、左の縁、終わりの端、右の縁を逆にたどる輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn contour(&self, start: &[Stretch], finish: &[Stretch]) -> Contour {
        let mut pieces: Vec<Piece> = start.iter().chain(&self.left.lines).chain(finish).map(Stretch::piece).collect();
        pieces.extend(self.right.reversed());
        Contour { start: self.right.start.point(), pieces, marks: Vec::new(), closed: false, filled: true }
    }

    /// 両方の縁を、点 `to` の、向き `aim` の点まで伸ばす。
    ///
    /// # 契約
    /// - 後: 縁に点が一つずつ増える @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn extend(&mut self, pen: &Pen, to: Way, aim: Way) {
        let beside = pen.beside(aim);
        self.left.line(&[to - beside]);
        self.right.line(&[to + beside]);
        (self.aim, self.at) = (aim, to);
    }

    /// ペン `pen` の上の向きを変えずに、点 `to` まで直線の縁を足す。
    ///
    /// # 契約
    /// - 後: 左右に一つずつ足す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn straight(&mut self, pen: &Pen, to: Way) {
        let aim = self.aim;
        self.extend(pen, to, aim);
    }

    /// 今の点に、長さの無い直線の縁をもう一度足す。
    ///
    /// # 契約
    /// - 後: 左右に一つずつ足す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn rest(&mut self, pen: &Pen) {
        let at = self.at;
        self.straight(pen, at);
    }

    /// 真後ろへ折り返す角を足す。丸い角は足さない。
    ///
    /// # 契約
    /// - 後: 尖る角は限りまで伸ばし、落とす角は左右の点を入れ替える。足したら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn reverse(&mut self, pen: &Pen, join: Join) -> bool {
        let [left, right] = self.ends();
        match join {
            Join::Miter(limit) => {
                let ahead = pen.ahead(self.aim).times(limit.larger(Double::ONE));
                self.left.line(&[left + ahead, right + ahead, right]);
                self.right.line(&[right + ahead, left + ahead, left]);
                true
            }
            Join::Bevel | Join::MiterOrBevel(_) => {
                self.left.line(&[right]);
                self.right.line(&[left]);
                true
            }
            Join::Round => false,
        }
    }

    /// 向き `from` の線から `to` の線への角を足す。
    ///
    /// # 契約
    /// - 後: 外側の縁は角の形、内側の縁は線の上の点を通って、次の線の始めの点に着く。ほとんど真っ直ぐなら何も変えない @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Pen, [Way; 2], Join))]
    pub fn corner(&mut self, pen: &Pen, [from, to]: [Way; 2], join: Join) {
        let (aim, centre) = (pen.aim(to), self.at);
        let beside = pen.beside(aim);
        let next = [centre - beside, centre + beside];
        let (turn, along) = (from.across(to), from.along(to));
        let parallel = turn.abs().at_most(along.abs() * PARALLEL);
        if parallel && Double::ZERO.below(along) {
            return;
        }
        if parallel && self.reverse(pen, join) {
            self.aim = aim;
            return;
        }
        let bends_right = !parallel && Double::ZERO.below(turn);
        let [left, right] = next;
        let held = self.aim;
        let (outer, inner, [next, opposite]) = if bends_right { (&mut self.left, &mut self.right, [left, right]) } else { (&mut self.right, &mut self.left, [right, left]) };
        if join == Join::Round {
            let turn = Turn { ends: [outer.end(), next], aims: [held, aim] };
            outer.lines.extend(turn.arc(pen, centre, !bends_right));
        } else {
            let corner = Corner { ways: [from, to], turn, aim, outer: [outer.end(), next] };
            outer.lines.extend(corner.sharp(pen, held, join).into_iter().map(Stretch::Line));
        }
        inner.line(&[centre, opposite]);
        self.aim = aim;
    }

    /// 曲線を分けた点 `to` まで縁を伸ばす。`tangent` は点の向き、`last` は曲線の終わりか、`from` は前の点と向き。
    ///
    /// # 契約
    /// - 後: 次の点の前の向き。向きの変わり方がペンに対して急か、縁が後ろへ戻るなら、分けた線の向きで丸めた角を足す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Pen, (Way, Way, bool), [Way; 2]) -> Way)]
    pub fn curve(&mut self, pen: &Pen, (to, tangent, last): (Way, Way, bool), [before, incoming]: [Way; 2]) -> Way {
        let aim = if STILL.at_most(tangent.along(tangent)) { pen.aim(tangent) } else { self.aim };
        if pen.refine.at_most(aim.along(self.aim)) {
            let (beside, [left, right]) = (pen.beside(aim), self.ends());
            let (left, right) = ((to - beside) - left, (to + beside) - right);
            if Double::ZERO.below(right.y * left.y + right.x * left.x) {
                self.extend(pen, to, aim);
                return tangent;
            }
        }
        let chord = to - before;
        if !STILL.below(chord.along(chord)) {
            return incoming;
        }
        let straight = pen.aim(chord);
        self.pivot(pen, straight, before, [incoming, chord]);
        self.extend(pen, to, straight);
        if !last {
            return chord;
        }
        self.pivot(pen, aim, to, [chord, tangent]);
        tangent
    }

    /// 線の上の点 `centre` で、ペンの向きを `aim` へ回す。向きは `ways` の初めから次へ変わる。
    ///
    /// # 契約
    /// - 後: 外側の縁は弧、内側の縁は線の上の点を通る線、左の縁には内側のペンの扇形も足す @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Pen, Way, Way, [Way; 2]))]
    fn pivot(&mut self, pen: &Pen, aim: Way, centre: Way, [from, to]: [Way; 2]) {
        let (beside, held, [left, right]) = (pen.beside(aim), self.aim, self.ends());
        let (next_left, next_right) = (centre - beside, centre + beside);
        let aims = [held, aim];
        let pie = if Double::ZERO.below(from.across(to)) {
            self.left.lines.extend(Turn { ends: [left, next_left], aims }.arc(pen, centre, false));
            self.right.line(&[centre, next_right]);
            Turn { ends: [right, next_right], aims: [-held, -aim] }
        } else {
            self.right.lines.extend(Turn { ends: [right, next_right], aims }.arc(pen, centre, true));
            self.left.line(&[centre, next_left]);
            Turn { ends: [next_left, left], aims: [aim, held] }
        };
        let ([first, last], kept) = (pie.ends, self.left.end());
        self.left.line(&[first]);
        self.left.lines.extend(pie.arc(pen, centre, false));
        self.left.line(&[last, centre, first, kept]);
        (self.aim, self.at) = (aim, centre);
    }
}

impl Corner {
    /// 尖らせるか落とす角の、外側の縁の点。`held` は入る線の、ペンの上の向き。
    ///
    /// # 契約
    /// - 後: 限りに入る尖った角の点か、限りで切った二つの点か無しと、次の線の始めの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn sharp(&self, pen: &Pen, held: Way, join: Join) -> Vec<Way> {
        let Corner { ways: [from, to], turn, aim, outer: [at, next] } = *self;
        let limit = match join {
            Join::Miter(limit) | Join::MiterOrBevel(limit) => limit.larger(Double::ONE),
            Join::Bevel | Join::Round => return vec![next],
        };
        let zero = Double::ZERO;
        let (away, square) = (-aim.along(held), pen.radius * pen.radius);
        let gap = next - at;
        let (before, after) = (gap.across(to), gap.across(from));
        let crosses = if turn.below(zero) {
            before.below(zero) && zero.below(after) && turn.below(before * TINY)
        } else {
            zero.below(before) && after.below(zero) && (before * TINY).below(turn)
        };
        let tip = if crosses {
            let most = (square * limit) * limit;
            let fits = (most * away).at_most((most - (square + square)) * square);
            fits.then(|| at + from.times(before / turn))
        } else {
            away.below(zero).then_some(next)
        };
        let clipped = matches!(join, Join::Miter(_));
        let mut points: Vec<Way> = tip.into_iter().collect();
        let low = (square + away) * HALF;
        if tip.is_none() && clipped && zero.below(low) {
            let high = (square - away) * HALF;
            let high = if high.below(zero) { zero } else { high.root() };
            let (low, past) = (low.root(), (limit * pen.radius - high).larger(zero));
            if (past * TINY).below(low) {
                let past = past / low;
                points.extend([at + pen.ahead(held).times(past), next - pen.ahead(aim).times(past)]);
            }
        }
        // 限りの無い尖りを切ると、次の線の始めの点へは戻らない。
        if !clipped || limit.is_finite() || tip.is_some() {
            points.push(next);
        }
        points
    }
}

/// 動かない点 `at` に、向き `tangent` で始めと終わりの端の形 `caps` だけを描く輪郭。
///
/// # 契約
/// - 後: 二つの端をつないだ輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn spot(pen: &Pen, at: Way, tangent: Way, [start, finish]: [Cap; 2]) -> Contour {
    let rails = Rails::new(pen, at, pen.aim(tangent));
    let (ahead, [right, left]) = (pen.ahead(rails.aim), rails.starts());
    let mut lines = start.lines(at, [right, left], -ahead);
    lines.extend(finish.lines(at, [left, right], ahead));
    rails.contour(&lines, &[])
}
