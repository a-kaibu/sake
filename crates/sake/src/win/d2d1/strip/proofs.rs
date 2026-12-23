//! 帯の向きと、対角線の上の遠い点の証明。

use super::*;

/// 全ての点: 向きを二度入れ替えれば元の点。遠い点が無ければ対角線は無く、一つなら横と縦の大きさが同じとき、二つなら同じ向きの対角線のときだけある。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_strips_hold_points() {
    let [a, b, c, d]: [i8; 4] = kani::any();
    let real = |at: i8| Real::from_int(i32::from(at));
    let (first, second, down) = ([real(a), real(b)], [real(c), real(d)], kani::any());
    assert!(turned(turned(first, down), down) == first && turned(first, true) == [real(b), real(a)] && turned(first, false) == first);
    let far = |x: i8, y: i8| x.unsigned_abs() >= 64 || y.unsigned_abs() >= 64;
    let level = |x: i8, y: i8| x.unsigned_abs() == y.unsigned_abs();
    let expected = match (far(a, b), far(c, d)) {
        (false, false) => false,
        (true, false) => level(a, b),
        (false, true) => level(c, d),
        (true, true) => level(a, b) && level(c, d) && ((a < 0) == (b < 0)) == ((c < 0) == (d < 0)),
    };
    assert!(diagonal(&[first, second], Real::of(64.0)) == expected);
}
