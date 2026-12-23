//! 楕円の弧と二次のベジェを、三次のベジェに直す。
//!
//! 弧は、傾きを戻して半径で割った単位円の上で一つから四つに等分し、等分ごとに円に近い三次のベジェにする
//! (guest/d2dgeom.golden の curve.arc と curve.quadratic の行)。

use super::figure::{Piece, Point};
use super::matrix::{Matrix, sine_cosine};
use super::cover::moved;
use crate::win::real::{Real, heading};

/// 長さと半径の比を 0 と見なす大きさの二乗。
const TINY: Real = Real::of(1e-12);
/// 傾きを 0 と見なす大きさ。
const LEVEL: Real = Real::of(1e-6);

/// 弧の記述。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Arc {
    /// 終わりの点。
    pub(super) end: Point,
    /// 横と縦の半径。
    pub(super) radii: Point,
    /// 楕円の傾き (度)。
    pub(super) angle: Real,
    /// 時計回りに進むか。
    pub(super) clockwise: bool,
    /// 半周より大きい方を通るか。
    pub(super) large: bool,
}

/// 単位円の上の弧。
#[derive(Clone, Copy, Debug)]
struct Turn {
    /// 始めと終わりの点。
    ends: [Point; 2],
    /// 等分の数。
    parts: u8,
    /// 等分の一つの角の (cos, sin)。
    part: Point,
}

/// 点 `a` と `b` の内積と外積。
///
/// # 契約
/// - 後: 内積と外積 @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 2], [Real; 2]) -> (Real, Real))]
fn products([ax, ay]: Point, [bx, by]: Point) -> (Real, Real) {
    (ax * bx + ay * by, ax * by - ay * bx)
}

impl Turn {
    /// 始めと終わりの点 `ends` を、向き `clockwise` で、`large` なら大きい方を通る弧。
    ///
    /// # 契約
    /// - 後: 四分の一周ごとに一つの等分 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([[Real; 2]; 2], bool, bool) -> Turn)]
    fn new(ends: [Point; 2], clockwise: bool, large: bool) -> Turn {
        let [from, to] = ends;
        let (cosine, sine) = products(from, to);
        let parts = match (cosine.below(Real::ZERO), large) {
            (false, false) => return Turn { ends, parts: 1, part: [cosine, sine] },
            (true, false) => 2,
            (true, true) => 3,
            (false, true) => 4,
        };
        let (angle, whole) = (heading(cosine, sine), Real::of(360.0));
        let angle = match clockwise {
            true if angle.below(Real::ZERO) => angle + whole,
            false if Real::ZERO.below(angle) => angle - whole,
            _ => angle,
        };
        let (sine, cosine) = sine_cosine(angle / Real::from_int(i32::from(parts)));
        Turn { ends, parts, part: [cosine, sine] }
    }

    /// 円に近い三次のベジェの、引く点までの距離。
    ///
    /// # 契約
    /// - 後: 等分の角の四分の一の正接の 4/3。角が無ければ 0 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self) -> Real)]
    fn reach(&self) -> Real {
        let [cosine, _] = self.part;
        let middle = Real::HALF * (Real::ONE + cosine);
        let rest = Real::ONE - middle;
        if middle.below(Real::ZERO) || !Real::ZERO.below(rest) {
            return Real::ZERO;
        }
        (Real::ONE - middle.root()) * Real::of(4.0) / Real::of(3.0) / rest.root()
    }

    /// 単位円から弧の楕円への行列 `ellipse` で移した、等分ごとのベジェ。最後の点は `end`。
    ///
    /// # 契約
    /// - 後: 等分の数だけのベジェ @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, [Real; 6], bool, [Real; 2]) -> Vec<Piece>)]
    fn curves(&self, ellipse: Matrix, clockwise: bool, end: Point) -> Vec<Piece> {
        let reach = if clockwise { self.reach() } else { -self.reach() };
        let ahead = |[x, y]: Point| [-(reach * y), reach * x];
        let ([mut from, last], [cosine, sine]) = (self.ends, self.part);
        (1..=self.parts).map(|part| {
            let [x, y] = from;
            let to = if part == self.parts { last } else { [x * cosine - y * sine, x * sine + y * cosine] };
            let ([along, down], [back, up], [far, low]) = (ahead(from), ahead(to), to);
            from = to;
            let point = if part == self.parts { end } else { moved(ellipse, to) };
            Piece::Curve([moved(ellipse, [x + along, y + down]), moved(ellipse, [far - back, low - up]), point])
        }).collect()
    }
}

impl Arc {
    /// 点 `start` からの弧の線。
    ///
    /// # 契約
    /// - 後: 等分ごとのベジェ。始めと終わりが同じなら線は無く、どちらかの半径が 0 なら、引く点も終わりの点にあるベジェ。届かない半径は、届くまで両方を同じ割合で伸ばす @test(sake::guests d2dgeom::the_default_host_matches_windows) @test(sake::guests d2dedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, [Real; 2]) -> Vec<Piece>)]
    pub(super) fn pieces(&self, [left, top]: Point) -> Vec<Piece> {
        let ([right, bottom], [mut across, mut down]) = (self.end, self.radii.map(Real::abs));
        let (x, y) = (Real::HALF * (right - left), Real::HALF * (bottom - top));
        let chord = x * x + y * y;
        let short = |radius: Real| !(chord * TINY).below(radius * radius);
        if chord.below(TINY) {
            return Vec::new();
        }
        if short(across) || short(down) {
            return vec![Piece::Curve([self.end; 3])];
        }
        let (sine, cosine) = if self.angle.abs().below(LEVEL) { (Real::ZERO, Real::ONE) } else { sine_cosine(-self.angle) };
        let (x, y) = ((x * cosine - y * sine) / across, (x * sine + y * cosine) / down);
        let chord = x * x + y * y;
        let (x, y, [cx, cy]) = if Real::ONE.below(chord) {
            let grown = chord.root();
            (across, down) = (across * grown, down * grown);
            (x / grown, y / grown, [Real::ZERO; 2])
        } else {
            let away = ((Real::ONE - chord) / chord).root();
            (x, y, if self.large == self.clockwise { [away * y, -(away * x)] } else { [-(away * y), away * x] })
        };
        let (xx, xy, yx, yy) = (cosine * across, -(sine * across), sine * down, cosine * down);
        let centre = moved([xx, xy, yx, yy, Real::HALF * (right + left), Real::HALF * (bottom + top)], [cx, cy]);
        let [dx, dy] = centre;
        Turn::new([[-x - cx, -y - cy], [x - cx, y - cy]], self.clockwise, self.large).curves([xx, xy, yx, yy, dx, dy], self.clockwise, self.end)
    }
}

/// 点 `start` から、引く点 `pull` の二次のベジェで `end` へ行く線。
///
/// # 契約
/// - 後: 引く点を、両端から三分の二だけ寄せた三次のベジェ @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 2], [[Real; 2]; 2]) -> Piece)]
pub(super) fn raised_quadratic([x, y]: Point, [[px, py], [far, low]]: [Point; 2]) -> Piece {
    let share = Real::of(2.0) / Real::of(3.0);
    let near = |from: Real, pull: Real| from + (pull - from) * share;
    Piece::Curve([[near(x, px), near(y, py)], [near(far, px), near(low, py)], [far, low]])
}
