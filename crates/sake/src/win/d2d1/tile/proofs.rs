//! 三角形の回り方の証明。

use super::*;

/// -8 から 7 までの全ての三点: 二点を入れ替えれば符号が変わり、回して始めの点を変えても同じ。時計回りの直角三角形は正。
#[kani::proof]
#[kani::unwind(7)]
fn d2d_tile_turns() {
    let points: [i8; 6] = kani::any();
    kani::assume(points.iter().all(|at| (-8..8).contains(at)));
    let [a, b, c, d, e, f] = points.map(i32::from);
    let ([p, q, r], turn) = ([[a, b], [c, d], [e, f]], winding([a, b], [c, d], [e, f]));
    assert!(winding(p, r, q) == -turn && winding(q, r, p) == turn);
    assert!(winding([a, b], [a + 1, b], [a, b + 1]) == 1);
}
