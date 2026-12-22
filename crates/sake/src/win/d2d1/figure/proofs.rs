//! 線の点・長方形の縁の順・格子の点の証明。

use super::*;

/// 全てのビット列の点。
fn point() -> Point {
    [Real::from_bits(kani::any()), Real::from_bits(kani::any())]
}

/// 全ての点の直線と曲線: 点ごとの変え方は種類を保ち、全ての点に一度ずつ掛かり、終わりの点は並びの最後の点。
#[kani::proof]
#[kani::unwind(4)]
fn d2d_pieces_change_every_point() {
    let (first, second, to) = (point(), point(), point());
    let turned = |[x, y]: Point| [y, x.minus()];
    let line = Piece::Line(to);
    assert!(line.map(turned) == Piece::Line(turned(to)) && line.last() == to);
    let [only] = line.points() else { unreachable!() };
    assert!(*only == to);
    let curve = Piece::Curve([first, second, to]);
    assert!(curve.map(turned) == Piece::Curve([turned(first), turned(second), turned(to)]) && curve.last() == to);
    let [a, b, c] = curve.points() else { unreachable!() };
    assert!(*a == first && *b == second && *c == to);
}

/// NaN の無い全ての長方形: 並べた縁は小さい順で、どちらの縁も元の縁。点の比べ方は 0 の符号によらず、有限でない数と、限りより遠い数を見付ける。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_ordered_rectangles() {
    let ([left, top], [right, bottom]) = (point(), point());
    let whole = |at: Real| at.at_most(at);
    if whole(left) && whole(top) && whole(right) && whole(bottom) {
        let [a, b, c, d] = ordered([left, top, right, bottom]);
        assert!(a.at_most(c) && b.at_most(d));
        assert!((a.equals(left) && c.equals(right)) || (a.equals(right) && c.equals(left)));
        assert!((b.equals(top) && d.equals(bottom)) || (b.equals(bottom) && d.equals(top)));
    }
    assert!(same([left, top], [right, bottom]) == (left.equals(right) && top.equals(bottom)));
    assert!(same([Real::ZERO, left], [Real::ZERO.minus(), left]) == whole(left));
    assert!(finite(&[[left, top]]) == (left.is_finite() && top.is_finite()));
    assert!(beyond(&[[left, top]], right) == (right.below(left.abs()) || right.below(top.abs())));
}

/// 整数の縁の長方形と全ての半径: 辺の半分より大きい半径だけが辺の半分になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_radii_fit_sides() {
    let sides: [u8; 2] = kani::any();
    let [across, down] = sides.map(|side| Real::from_int(i32::from(side)));
    let radii = point();
    let [x, y] = fitting([Real::ZERO, Real::ZERO, across, down], radii);
    for (got, radius, side) in [(x, radii[0], across), (y, radii[1], down)] {
        let half = side * Real::HALF;
        assert!(got == if half.below(radius) { half } else { radius });
    }
}

/// 1/16 画素の格子の上の点と、その間の点: 格子の上の点は、画素ごとの決まりでは半画素引いた格子の点、引いてあればそのままの格子の点になり、滑らかな決まりの
/// 二つは同じ番号になる。間の点は次の格子の点と同じ。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_grid_points() {
    let whole: i16 = kani::any();
    let step = i32::from(whole);
    let at = Real::from_int(step) / GRID;
    let between = (Real::from_int(step) - Real::HALF) / GRID;
    let (first, second) = (Grid::Whole.mark([at, between]), Grid::Shifted.mark([at, between]));
    assert!(first == [step - 8; 2] && second == [step; 2]);
    assert!(Grid::Smooth.mark([at, between]) == [step - 1; 2] && Grid::SmoothCut.mark([at, between]) == [step - 1; 2]);
}
