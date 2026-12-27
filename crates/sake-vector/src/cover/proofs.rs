//! 描く形の覆う割合と、行列の向きの証明。

use sake_geom::Point;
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

/// 画素の境目の全ての縁: どちらの描き方でも、その境目の点になる。
#[kani::proof]
#[kani::unwind(17)]
fn d2d_cover_edges() {
    let whole: i8 = kani::any();
    let edge = Real::from_int(i32::from(whole));
    for (smooth, samples) in [(true, SAMPLES), (false, 1)] {
        assert!(Cover::new([edge; 4], smooth) == Cover { edges: [i32::from(whole) * samples; 4], samples });
    }
}

/// 点を分けた長方形 `edges` の、一画素に `samples` 個の点を置いたときの範囲と割合。
fn covers(edges: [i32; 4], samples: i32, [x, y]: [u32; 2]) {
    let cover = Cover { edges, samples };
    let level = cover.level(Point { x, y });
    let inside = |at: u32, first: i32, last: i32| (0..samples).filter(|point| (first..last).contains(&(at.cast_signed() * samples + point))).count();
    let (across, down) = (inside(x, edges[0], edges[2]), inside(y, edges[1], edges[3]));
    let Area { left, top, right, bottom } = cover.area();
    if across != 0 && down != 0 {
        assert!(level > 0 && (left..right).contains(&x) && (top..bottom).contains(&y));
    } else {
        assert!(level == 0);
    }
    let all = samples.cast_unsigned() as usize;
    assert!((level == 255) == (across == all && down == all));
}

/// 画素の近くの全ての縁と画素: 点が一つでも中なら範囲に入って 0 より大きく、一つも無ければ 0、全てなら 255。
#[kani::proof]
#[kani::unwind(10)]
fn d2d_cover_levels() {
    let edges: [i8; 4] = kani::any();
    kani::assume(edges.iter().all(|edge| (-4..=20).contains(edge)));
    let (x, y): (u8, u8) = (kani::any(), kani::any());
    kani::assume(x < 3 && y < 3);
    let place = [u32::from(x), u32::from(y)];
    if kani::any() {
        covers(edges.map(i32::from), SAMPLES, place);
    } else {
        covers(edges.map(i32::from), 1, place);
    }
}
