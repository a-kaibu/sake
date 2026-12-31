//! 楕円の弧を三次ベジエにする (`GpPath::GetArcPoints`)。角は x 軸から時計回りの度で、楕円の縦横の比に合わせて直す。
//! gdiplus.dll の計算の順のまま、単精度と倍精度を使い分ける (guest/gdiparc.golden)。

use sake_vector::real::{Double, Real, bearing};

use crate::Point;
use crate::matrix::{Matrix, Order};

/// 倍精度の π と π/2。
const PI_WIDE: Double = Double::exact(core::f64::consts::PI);
const QUARTER_TURN_WIDE: Double = Double::exact(core::f64::consts::FRAC_PI_2);
/// 単精度の π、2π、π/2、π/4。
const PI: Real = Real::from_bits(0x4049_0fdb);
const TAU: Real = Real::from_bits(0x40c9_0fdb);
const QUARTER_TURN: Real = Real::from_bits(0x3fc9_0fdb);
const EIGHTH_TURN: Real = Real::from_bits(0x3f49_0fdb);
/// 1 周と半周の度。
const FULL: Real = Real::from_bits(0x43b4_0000);
const HALF_TURN_DEGREES: Real = Real::from_bits(0x4334_0000);
/// 四分の一周の度。
const RIGHT_DEGREES: Real = Real::from_bits(0x42b4_0000);
/// 四分の三周の度。
const THREE_RIGHT_DEGREES: Real = Real::from_bits(0x4387_0000);
/// 空とみなす幅と高さ (2^-23)。
const EMPTY: Real = Real::from_bits(0x3400_0000);
const THREE: Real = Real::from_bits(0x4040_0000);
const FOUR: Real = Real::from_bits(0x4080_0000);

/// 弧の、楕円を内接させる長方形と角。
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    /// x, y, 幅, 高さ。
    pub rect: [Real; 4],
    /// 始めの角 (度)。
    pub start: Real,
    /// 回る角 (度)。正なら時計回り。
    pub sweep: Real,
}

impl Arc {
    /// 回る角が 1 周以上か。
    ///
    /// # 契約
    /// - 後: 大きさが 360 以上か @proptest(sake_gdiplus_rules::path::tests::a_full_turn_closes_the_arc)
    #[must_use]
    pub const fn closes(&self) -> bool {
        !self.sweep.abs().below(FULL)
    }

    /// 弧を近似する、ベジエの 3n+1 点。幅か高さが空なら `None`、回らないか角が潰れれば空。
    ///
    /// # 契約
    /// - 拒む: 幅か高さが [`EMPTY`] 以下なら `None`
    /// - 後: 点の数は 0 か 3n+1 (n は 4 以下) @proptest(sake_gdiplus_rules::path::tests::an_arc_has_whole_beziers)
    #[must_use]
    pub fn points(&self) -> Option<Vec<Point>> {
        let [x, y, width, height] = self.rect;
        if width.at_most(EMPTY) || height.at_most(EMPTY) {
            return None;
        }
        let sweep = if FULL.below(self.sweep) { FULL } else if self.sweep.below(FULL.minus()) { FULL.minus() } else { self.sweep };
        if sweep.equals(Real::ZERO) {
            return Some(Vec::new());
        }
        let clockwise = Real::ZERO.below(sweep);
        let (mut start, mut rest) = normalized(self.start, sweep, (width, height));
        let (across, down) = (width * Real::HALF, height * Real::HALF);
        let center = Point { x: across + x, y: down + y };
        let placed = Matrix::IDENTITY.translated(center.x, center.y, Order::Prepend).scaled(across, down, Order::Prepend);
        let sign = if clockwise { Real::ONE } else { Real::ONE.minus() };
        let count = segments(rest);
        let mut points = Vec::new();
        for index in 0..count {
            let half = if QUARTER_TURN_WIDE.below(Double::of(rest)) { EIGHTH_TURN } else { rest * Real::HALF };
            let (sin, cos) = Double::of(half).sin_cos();
            let (sin, cos) = (sin.real(), cos.real());
            let middle = (sign * half + start) * HALF_TURN_DEGREES;
            let turned = placed.rotated((Double::of(middle) / PI_WIDE).real(), Order::Prepend);
            let side = if clockwise { sin } else { sin.minus() };
            let pull = (THREE - cos) * side / (cos * THREE + THREE);
            let near = (FOUR - cos) / THREE;
            let unit = [(cos, side.minus()), (near, pull.minus()), (near, pull), (cos, side)];
            let kept = if index.wrapping_add(1) == count { 4 } else { 3 };
            points.extend(unit.iter().take(kept).map(|&(x, y)| turned.point(Point { x, y })));
            start = start + sign * QUARTER_TURN;
            rest = rest - QUARTER_TURN;
        }
        Some(points)
    }
}

/// 回る角 `rest` (弧度、正) を四分の一周以下に分ける数。4 まで。
fn segments(rest: Real) -> usize {
    let wide = Double::of(rest);
    let mut count = 0usize;
    let mut covered = Double::ZERO;
    while count < 4 && covered.below(wide) {
        count = count.wrapping_add(1);
        covered = covered + QUARTER_TURN_WIDE;
    }
    count
}

/// 始めの角と回る角 (度、1 周以内) を、楕円の比に合わせた (始めの弧度, 回る弧度の大きさ) にする。
fn normalized(start: Real, sweep: Real, size: (Real, Real)) -> (Real, Real) {
    let end = start + sweep;
    let from = angle(start, size);
    let to = angle(end, size);
    if !sweep.abs().below(FULL) {
        return (from, TAU);
    }
    let turned = if Real::ZERO.below(sweep) { to - from } else { from - to };
    (from, if turned.below(Real::ZERO) { turned + TAU } else { turned })
}

/// 度の角を、幅と高さの比の楕円の上で同じ向きになる、単位の円の上の弧度にする。
fn angle(degrees: Real, (width, height): (Real, Real)) -> Real {
    let turn = modulo(degrees);
    let radians = |value: Real| (Double::of(value) * PI_WIDE / Double::of(HALF_TURN_DEGREES)).real();
    if width.equals(height) {
        return radians(turn);
    }
    let (quadrant, folded) = if turn.at_most(RIGHT_DEGREES) {
        (1u8, turn)
    } else if turn.at_most(HALF_TURN_DEGREES) {
        (2, HALF_TURN_DEGREES - turn)
    } else if turn.at_most(THREE_RIGHT_DEGREES) {
        (3, turn - HALF_TURN_DEGREES)
    } else {
        (4, FULL - turn)
    };
    let (sin, cos) = Double::of(radians(folded)).sin_cos();
    let found = bearing(cos * Double::of(height), sin * Double::of(width));
    match quadrant {
        1 => found,
        2 => PI - found,
        3 => found + PI,
        _ => TAU - found,
    }
}

/// 度の角を 0 から 360 に入れる (`GpModF`)。
fn modulo(degrees: Real) -> Real {
    let reduced = |value: Real| value - Real::from_int((value / FULL).floored()) * FULL;
    let turn = if Real::ZERO.below(degrees) {
        reduced(degrees)
    } else if degrees.below(Real::ZERO) {
        let back = reduced(degrees.minus());
        if Real::ZERO.below(back) { FULL - back } else { back }
    } else {
        Real::ZERO
    };
    if Real::ZERO.below(turn) && turn.at_most(FULL) { turn } else { Real::ZERO }
}
