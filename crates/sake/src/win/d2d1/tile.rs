//! 斜めの長方形の縁の線を、滑らかにせずに塗る三角形 (guest/d2dstroke.golden の frame.transform の行)。
//!
//! 縁の線の八つの長方形を二つずつの三角形に分け、描画先の範囲を -1 から 1 とする単精度の座標に移して範囲で切り、1/256 画素の格子に置く。
//! 三角形は一つずつ重ねる。

use super::cover::{Edges, moved};
use super::flat::Mark;
use super::form::count;
use super::matrix::Matrix;
use crate::win::real::{Double, Real};

#[cfg(kani)]
mod proofs;

/// 1/256 画素の格子の、画素の真ん中。
const MIDDLE: i32 = 128;

/// 範囲で切る途中の、三角形の角。
#[derive(Clone, Copy, Debug)]
struct Vertex {
    /// 位置 (横、縦)。
    at: [Real; 2],
    /// 左、右、上、下の端からの距離。外なら負。
    rests: [Real; 4],
}

impl Vertex {
    /// 位置 `at` の角。
    ///
    /// # 契約
    /// - 後: 端が -1 と 1 の範囲での距離を持つ角 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 2]) -> Vertex)]
    fn new([x, y]: [Real; 2]) -> Vertex {
        let one = Real::ONE;
        Vertex { at: [x, y], rests: [one + x, one - x, one + y, one - y] }
    }

    /// 端からの距離のうち `side` が選ぶもの。
    ///
    /// # 契約
    /// - 後: 左、右、上、下のどれかの距離
    const fn rest(&self, side: Side) -> Real {
        let [left, right, top, bottom] = self.rests;
        match side {
            Side::Left => left,
            Side::Right => right,
            Side::Top => top,
            Side::Bottom => bottom,
        }
    }

    /// 端 `side` の中の角から、外の角 `outside` への線が端を横切る角。
    ///
    /// # 契約
    /// - 後: 差は単精度、割合は倍精度で計算し、一度だけ丸めた角 @test(sake::guests d2dedge::the_default_host_matches_windows)
    fn cut(&self, outside: &Vertex, side: Side) -> Vertex {
        let (held, lost) = (self.rest(side), outside.rest(side));
        let (share, whole) = (Double::of(held), Double::of(held - lost));
        let between = |from: Real, to: Real| (Double::of(from) + Double::of(to - from) * share / whole).real();
        let ([x, y], [across, down]) = (self.at, outside.at);
        let ([a, b, c, d], [e, f, g, h]) = (self.rests, outside.rests);
        Vertex { at: [between(x, across), between(y, down)], rests: [between(a, e), between(b, f), between(c, g), between(d, h)] }
    }
}

/// 描画先の範囲の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// 左。
    Left,
    /// 右。
    Right,
    /// 上。
    Top,
    /// 下。
    Bottom,
}

/// 三角形 `corners` の、範囲の中の部分の角。
///
/// # 契約
/// - 後: 四つの端で順に切った多角形。中に無ければ空 @test(sake::guests d2dedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([[Real; 2]; 3]) -> Vec<[Real; 2]>)]
fn viewed(corners: [[Real; 2]; 3]) -> Vec<[Real; 2]> {
    let mut polygon: Vec<Vertex> = corners.map(Vertex::new).to_vec();
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        let inside = |vertex: &Vertex| Real::ZERO.at_most(vertex.rest(side));
        let mut kept = Vec::new();
        for (from, to) in polygon.iter().cycle().skip(polygon.len().saturating_sub(1)).zip(&polygon) {
            match (inside(from), inside(to)) {
                (true, false) => kept.push(from.cut(to, side)),
                (false, true) => kept.push(to.cut(from, side)),
                (true, true) | (false, false) => {}
            }
            if inside(to) {
                kept.push(*to);
            }
        }
        polygon = kept;
    }
    polygon.into_iter().map(|vertex| vertex.at.map(|at| at.larger(-Real::ONE).smaller(Real::ONE))).collect()
}

/// 点 `a`、`b`、`c` の回り方。
///
/// # 契約
/// - 後: 三角形の面積の二倍。縦が下向きの座標で時計回りなら正 @kani(d2d_tile_turns)
///
/// 篩型で絞らない: 点はどの値でも (64 ビットで計算する)
#[flux_rs::spec(fn([i32; 2], [i32; 2], [i32; 2]) -> i64)]
fn winding([x, y]: Mark, [a, b]: Mark, [c, d]: Mark) -> i64 {
    let run = |to: i32, from: i32| i64::from(to).saturating_sub(i64::from(from));
    run(a, x).saturating_mul(run(d, y)).saturating_sub(run(b, y).saturating_mul(run(c, x)))
}

/// 長方形の並び `tiles` を行列 `matrix` で移して、幅と高さが `pixels` の描画先の 1/256 画素の格子に置いた三角形。
///
/// # 契約
/// - 後: 塗る順の三角形。丸めて裏返るかつぶれた三角形は無い @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&[[Real; 4]], [Real; 6], [u32; 2]) -> Vec<Vec<[i32; 2]>>)]
pub(super) fn triangles(tiles: &[Edges], matrix: Matrix, pixels: [u32; 2]) -> Vec<Vec<Mark>> {
    let [xx, xy, yx, yy, _, _] = matrix;
    let turned = Real::ZERO.below(xx * yy - xy * yx);
    let sizes = pixels.map(count);
    let along = |at: [Real; 2], change: fn(Real, Real) -> Real| {
        let ([x, y], [width, height]) = (at, sizes);
        [change(x, width), change(y, height)]
    };
    let mark = |at: [Real; 2]| {
        let [x, y] = along(at, |at, size| at * (size * Real::HALF) + size * Real::HALF);
        [x, y].map(|at| (at * Real::of(256.0)).nearest().saturating_sub(MIDDLE))
    };
    let mut made = Vec::new();
    for [left, top, right, bottom] in tiles {
        let place = |x: Real, y: Real| along(moved(matrix, [x, y]), |at, size| at * (Real::of(2.0) / size) - Real::ONE);
        let [a, b, c, d] = [place(*left, *top), place(*right, *top), place(*right, *bottom), place(*left, *bottom)];
        for corners in [[a, b, d], [b, c, d]] {
            let beyond = corners.iter().flatten().any(|at| Real::ONE.below(at.abs()));
            let polygon = if beyond { viewed(corners) } else { corners.to_vec() };
            let marks: Vec<Mark> = polygon.into_iter().map(mark).collect();
            let Some(origin) = marks.first() else { continue };
            for (from, to) in marks.iter().skip(1).zip(marks.iter().skip(2)) {
                let area = winding(*origin, *from, *to);
                if area != 0 && (area > 0) == turned {
                    made.push(vec![*origin, *from, *to]);
                }
            }
        }
    }
    made
}
