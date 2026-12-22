//! 線を太らせるペンの形と、ペンの上の向きの計算。
//!
//! ペンは、線の太さの円を変換した円か楕円で、塗る先の画素の座標に置く。計算は倍精度 (guest/d2dstroke.golden の trace.* と ring.* の行)。

use core::ops::{Add, Neg, Sub};

use super::cover::moved;
use super::figure::{Piece, Point};
use super::matrix::Matrix;
use crate::win::cases::D2d1Case;
use crate::win::real::{Double, Real};

/// 曲線と線の離れ方の限り (画素)。
pub(super) const LOOSE: Double = Double::exact(0.25);
/// 半分。
pub(super) const HALF: Double = Double::exact(0.5);
/// 4 / 3。
const THIRDS: Double = Double::exact(4.0 / 3.0);
/// 割れるほど大きいと見る比。
pub(super) const TINY: Double = Double::exact(1e-6);
/// ペンが無いと見る太さの二乗。
const VANISHED: Double = Double::exact(0.001 * 0.001);

/// 塗る先の画素の座標の、点か向き。
pub(super) type Way = crate::win::geom::Point<Double>;

impl Add for Way {
    type Output = Way;
    fn add(self, other: Way) -> Way {
        Way { x: self.x + other.x, y: self.y + other.y }
    }
}

impl Sub for Way {
    type Output = Way;
    fn sub(self, other: Way) -> Way {
        Way { x: self.x - other.x, y: self.y - other.y }
    }
}

impl Neg for Way {
    type Output = Way;
    fn neg(self) -> Way {
        self.times(-Double::ONE)
    }
}

impl Way {
    /// 原点。
    pub(super) const NONE: Way = Way { x: Double::ZERO, y: Double::ZERO };

    /// `by` 倍。
    ///
    /// # 契約
    /// - 後: 両方の向きを `by` 倍した向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn times(self, by: Double) -> Way {
        Way { x: self.x * by, y: self.y * by }
    }

    /// 内積。
    ///
    /// # 契約
    /// - 後: 横の積と縦の積の和 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn along(self, other: Way) -> Double {
        self.x * other.x + self.y * other.y
    }

    /// 外積。
    ///
    /// # 契約
    /// - 後: 自身から `other` への回り方が時計回り (縦は下向き) なら正 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn across(self, other: Way) -> Double {
        self.x * other.y - self.y * other.x
    }

    /// 同じ点か。
    ///
    /// # 契約
    /// - 後: 横も縦も同じ値なら `true`
    pub(super) const fn meets(self, other: Way) -> bool {
        self.x.equals(other.x) && self.y.equals(other.y)
    }

    /// 単精度の点。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の数の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn point(self) -> Point {
        [self.x.real(), self.y.real()]
    }

    /// 点 `point` を行列 `matrix` で、倍精度で移した点。直線の端に使う。
    ///
    /// # 契約
    /// - 後: 行列を掛けて移動を足した点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 6], [Real; 2]) -> Way)]
    pub(super) fn straight(matrix: Matrix, point: Point) -> Way {
        let ([xx, xy, yx, yy, dx, dy], [x, y]) = (matrix.map(Double::of), point.map(Double::of));
        Way { x: (xx * x + yx * y) + dx, y: (xy * x + yy * y) + dy }
    }

    /// 点 `point` を行列 `matrix` で、単精度で移した点。曲線の点に使う。
    ///
    /// # 契約
    /// - 後: [`moved`] の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 6], [Real; 2]) -> Way)]
    pub(super) fn bent(matrix: Matrix, point: Point) -> Way {
        let [x, y] = moved(matrix, point).map(Double::of);
        Way { x, y }
    }
}

/// 太らせた線の縁の一つの線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stretch {
    /// 点までの直線。
    Line(Way),
    /// 二つの点に引かれて、終わりの点までの三次のベジェ。
    Curve([Way; 3]),
}

impl Stretch {
    /// 終わりの点。
    ///
    /// # 契約
    /// - 後: 続く線の始めの点
    pub(super) const fn end(&self) -> Way {
        match self {
            Stretch::Line(to) | Stretch::Curve([_, _, to]) => *to,
        }
    }

    /// 単精度の輪郭の線。
    ///
    /// # 契約
    /// - 後: 点ごとに [`Way::point`] の線 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn piece(&self) -> Piece {
        match self {
            Stretch::Line(to) => Piece::Line(to.point()),
            Stretch::Curve(points) => Piece::Curve(points.map(Way::point)),
        }
    }
}

/// 端の形 (D2D1_CAP_STYLE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cap {
    /// 端で切る。
    Flat,
    /// 太さの半分だけ伸ばす。
    Square,
    /// 半円。
    Round,
    /// 三角。
    Triangle,
}

impl Cap {
    /// 番号 `style` の形。
    ///
    /// # 契約
    /// - 前: `style` は書式が受けた 3 までの番号 @caller
    /// - 後: 番号の形 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (3 からは三角)
    #[flux_rs::spec(fn(u32) -> Cap)]
    pub(super) const fn known(style: u32) -> Cap {
        match style {
            0 => Cap::Flat,
            1 => Cap::Square,
            2 => Cap::Round,
            _ => Cap::Triangle,
        }
    }

    /// 端の点 `centre` で、縁の点 `from` から `to` へ、向き `outward` に張り出す線。
    ///
    /// # 契約
    /// - 後: 最後の点が `to` の線 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(Self, Way, [Way; 2], Way) -> Vec<Stretch>)]
    pub(super) fn lines(self, centre: Way, [from, to]: [Way; 2], outward: Way) -> Vec<Stretch> {
        let tip = centre + outward;
        match self {
            Cap::Flat => vec![Stretch::Line(to)],
            Cap::Square => vec![Stretch::Line(from + outward), Stretch::Line(to + outward), Stretch::Line(to)],
            Cap::Triangle => vec![Stretch::Line(tip), Stretch::Line(to)],
            Cap::Round => {
                let (one, two, four) = (Double::ONE, Double::exact(2.0), Double::exact(4.0));
                let reach = four * (two.root() - one) / Double::exact(3.0);
                let along = outward.times(reach);
                let (before, after) = (tip + (from - centre).times(reach), tip + (to - centre).times(reach));
                vec![Stretch::Curve([from + along, before, tip]), Stretch::Curve([after, to + along, to])]
            }
        }
    }
}

/// ペンの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nib {
    /// 円。向きは塗る先の座標のまま。
    Circle,
    /// 単位円を行列で移した楕円と、その逆の行列。向きは単位円の座標。
    Ellipse([Double; 4], [Double; 4]),
}

/// 線を太らせるペン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pen {
    /// 向きの長さ (円なら太さの半分)。
    pub(super) radius: Double,
    /// これより小さい内積の向きの変わり方は、弧で丸める。
    pub(super) refine: Double,
    /// 形。
    nib: Nib,
}

/// 向き `way` を、2 x 2 の行列で移した向き。
///
/// # 契約
/// - 後: 横どうしの積と縦どうしの積の和 @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(Way, [Double; 4]) -> Way)]
fn through(Way { x, y }: Way, [xx, xy, yx, yy]: [Double; 4]) -> Way {
    Way { x: x * xx + y * yx, y: y * yy + x * xy }
}

impl Pen {
    /// 変換 `matrix` の後の、太さ `width` のペン。
    ///
    /// # 契約
    /// - 拒む: 大きさが有限でなければ `WideDrawing`
    /// - 後: 太さの半分の円を移したペン。見えないほど細いかつぶれていれば `None` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 6], Real) -> Result<Option<Pen>, D2d1Case>)]
    pub(super) fn new([xx, xy, yx, yy, _, _]: Matrix, width: Real) -> Result<Option<Pen>, D2d1Case> {
        let half = width.abs() * Real::HALF;
        let [xx, xy, yx, yy] = [xx, xy, yx, yy].map(|value| half * value);
        let widest = if xy.is_zero() && yx.is_zero() {
            xx.abs().larger(yy.abs())
        } else {
            let (first, mixed, second) = (xx * xx + xy * xy, xx * yx + yy * xy, yy * yy + yx * yx);
            let spread = ((mixed * Real::of(4.0)) * mixed + (first - second) * (first - second)).root();
            ((spread + (second + first)) * Real::HALF).root()
        };
        let held = [xx, xy, yx, yy].map(Double::of);
        let [a, b, c, d] = held;
        let one = Double::ONE;
        let (radius, nib) = if a.equals(d) && b.equals(-c) {
            let square = b * b + a * a;
            if !VANISHED.at_most(square) {
                return Ok(None);
            }
            (square.root(), Nib::Circle)
        } else {
            let square = (b * b + a * a) + (d * d + c * c);
            let area = d * a - b * c;
            if !VANISHED.at_most(square) || !VANISHED.at_most(area.abs()) {
                return Ok(None);
            }
            let (a, b, area) = if area.below(Double::ZERO) { (-a, -b, -area) } else { (a, b, area) };
            let unit = one / area;
            (one, Nib::Ellipse([a, b, c, d], [d * unit, (-b) * unit, (-c) * unit, unit * a]))
        };
        if !radius.is_finite() {
            return Err(D2d1Case::WideDrawing);
        }
        let (square, widest) = (radius * radius, Double::of(widest));
        let refine = if widest.below(LOOSE) {
            square * Double::exact(-2.0)
        } else {
            let share = one - LOOSE / widest;
            square * ((share + share) * share - one)
        };
        Ok(Some(Pen { radius, refine, nib }))
    }

    /// 塗る先の向き `tangent` の、ペンの上の向き。
    ///
    /// # 契約
    /// - 後: ペンの座標で、長さが [`Pen::radius`] の向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn aim(&self, tangent: Way) -> Way {
        let way = match self.nib {
            Nib::Circle => tangent,
            Nib::Ellipse(_, inverse) => through(tangent, inverse),
        };
        way.times(self.radius / (way.y * way.y + way.x * way.x).root())
    }

    /// ペンの上の向き `aim` を、塗る先の座標に移した向き。
    ///
    /// # 契約
    /// - 後: ペンの中心から縁までの向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn ahead(&self, aim: Way) -> Way {
        match self.nib {
            Nib::Circle => aim,
            Nib::Ellipse(matrix, _) => through(aim, matrix),
        }
    }

    /// ペンの上の向き `aim` を四分の一回して、塗る先の座標に移した向き。
    ///
    /// # 契約
    /// - 後: ペンの中心から右の縁までの向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn beside(&self, aim: Way) -> Way {
        self.ahead(Way { x: -aim.y, y: aim.x })
    }
}

/// 半径 `radius` の円の、角の半分の余弦の二乗が `half` の弧を表すベジェの、引く点までの距離 (半径の倍数)。
///
/// # 契約
/// - 後: 角の四分の一の正接の 4/3。角が無ければ 0 @test(sake::guests d2dstroke::the_default_host_matches_windows)
fn reach(radius: Double, half: Double) -> Double {
    let rest = radius * radius - half;
    if half.below(Double::ZERO) || !Double::ZERO.below(rest) {
        return Double::ZERO;
    }
    let (sine, size) = (rest.root(), (radius - half.root()) * THIRDS);
    if size.at_most(sine * TINY) { Double::ZERO } else { size / sine }
}

/// 円の上の弧の両端。
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    /// 始めと終わりの点。
    pub(super) ends: [Way; 2],
    /// 始めと終わりの、ペンの上の向き。
    pub(super) aims: [Way; 2],
}

impl Turn {
    /// ペン `pen` の中心 `centre` の周りの弧。`right` なら右の縁の回り方。
    ///
    /// # 契約
    /// - 後: 曲がり方が小さければ直線、四分の一周までなら一つ、他は二つのベジェ @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn arc(&self, pen: &Pen, centre: Way, right: bool) -> Vec<Stretch> {
        let ([first, last], [from, to]) = (self.ends, self.aims);
        let (turn, square) = (from.along(to), pen.radius * pen.radius);
        if pen.refine.below(turn) {
            return vec![Stretch::Line(last)];
        }
        if Double::ZERO.at_most(turn) {
            let reach = reach(pen.radius, (square + turn) * HALF);
            return vec![Stretch::Curve([first + pen.ahead(from).times(reach), last - pen.ahead(to).times(reach), last])];
        }
        let (real, imaginary) = (from.x * to.x - from.y * to.y, to.x * from.y + from.x * to.y);
        let sign = if Double::ZERO.below(imaginary) { Double::ONE } else { -Double::ONE };
        let middle = Way { x: ((square + real) * HALF).abs().root(), y: ((square - real) * HALF).abs().root() * sign };
        let side = if right { (-to.y) * middle.x + to.x * middle.y } else { to.y * middle.x + (-to.x) * middle.y };
        let middle = if side.below(Double::ZERO) { Way { x: -middle.x, y: -middle.y } } else { middle };
        let reach = reach(pen.radius, ((middle.x * to.x + middle.y * to.y).abs() + square) * HALF);
        let top = centre + pen.ahead(if right { Way { x: -middle.y, y: middle.x } } else { Way { x: middle.y, y: -middle.x } });
        let along = pen.ahead(middle).times(reach);
        vec![
            Stretch::Curve([first + pen.ahead(from).times(reach), top - along, top]),
            Stretch::Curve([top + along, last - pen.ahead(to).times(reach), last]),
        ]
    }
}
