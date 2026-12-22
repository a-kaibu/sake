//! 描く形の覆う割合と、行列の向きの証明。

use super::*;

/// 全ての要素のビット列: まっすぐな行列は、斜めの要素か対角の要素のどちらかの組が、符号を問わず 0。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_upright_matrices() {
    let bits: [u32; 4] = kani::any();
    let [xx, xy, yx, yy] = [Real::from_bits(bits[0]), Real::from_bits(bits[1]), Real::from_bits(bits[2]), Real::from_bits(bits[3])];
    let zero = |at: usize| bits[at] << 1 == 0;
    assert!(upright([xx, xy, yx, yy, Real::ONE, Real::ONE]) == ((zero(1) && zero(2)) || (zero(0) && zero(3))));
}

/// 整数の部分だけに切り上げられる大きさの全ての数: 値以上の最小の整数。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_rounds_up() {
    let value = Real::from_bits(kani::any());
    kani::assume(value.abs().below(Real::of(8_388_608.0)));
    let whole = raised(value);
    assert!(value.at_most(Real::from_int(whole)) && Real::from_int(whole - 1).below(value));
}

/// 画素の境目の縁は、どちらの描き方でもその境目の点になる。画素の近くの全ての縁と画素について、範囲の外の画素は 0、点の全てが中なら 255、
/// 点が一つでも中なら 0 より大きく、割合は点の数だけで決まる。
#[kani::proof]
#[kani::unwind(17)]
fn d2d_cover_levels() {
    let (whole, smooth): (i8, bool) = (kani::any(), kani::any());
    let edge = Real::from_int(i32::from(whole));
    let samples = if smooth { SAMPLES } else { 1 };
    assert!(Cover::new([edge; 4], smooth) == Cover { edges: [i32::from(whole) * samples; 4], samples });

    let edges: [i8; 4] = kani::any();
    kani::assume(edges.iter().all(|edge| (-8..=32).contains(edge)));
    let cover = Cover { edges: edges.map(i32::from), samples };
    let (x, y): (u8, u8) = (kani::any(), kani::any());
    kani::assume(x < 5 && y < 5);
    let level = cover.level(u32::from(x), u32::from(y));
    let inside = |at: u8, first: i8, last: i8| {
        let start = i32::from(at) * samples;
        (i32::from(last).min(start + samples) - i32::from(first).max(start)).max(0)
    };
    let points = inside(x, edges[0], edges[2]) * inside(y, edges[1], edges[3]);
    let Area { left, top, right, bottom } = cover.area();
    if points != 0 {
        assert!(level > 0 && (left..right).contains(&u32::from(x)) && (top..bottom).contains(&u32::from(y)));
    } else {
        assert!(level == 0);
    }
    assert!((level == 255) == (points == samples * samples));
}
