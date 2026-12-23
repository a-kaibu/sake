//! 滑らかな形の座標と角の順の Kani の証明。

use super::{BIAS_WHOLE, Place, biased, by_row, unbiased};

/// 三つの角は一度ずつ、上の行から並ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_sorted() {
    let rows: [f32; 3] = kani::any();
    kani::assume(!rows[0].is_nan() && !rows[1].is_nan() && !rows[2].is_nan());
    let [(a, p), (b, q), (c, r)] = by_row([(1u8, Place { x: 0.0, y: rows[0] }), (2, Place { x: 0.0, y: rows[1] }), (4, Place { x: 0.0, y: rows[2] })]);
    assert!(p.y <= q.y && q.y <= r.y);
    assert!(a | b | c == 7 && a != b && b != c && a != c);
}

/// 数を足した列は元の列に戻り、面の外の列は戻らない。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_biased() {
    let (low, high, at): (u32, u32, i64) = kani::any();
    kani::assume(low < high);
    let range = biased(low, high);
    assert!(unbiased(range.start) == Some(low) && unbiased(range.end) == Some(high));
    let inside = unbiased(at).is_some_and(|column| low <= column && column < high);
    assert!(range.contains(&at) == inside);
    assert!(at >= BIAS_WHOLE || unbiased(at).is_none());
}
