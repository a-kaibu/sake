//! 三角形の画素ごとのテクスチャの座標 (kikizake の opengl の tex-tri-*・tex-persp-*・tex-open-*、Windows 実機)。

use sake_geom::Point;
use crate::number::{narrow, real};
use crate::shape::fill::{Ordered, Post, Row, Rows, Ties, Tilt};
use crate::shape::grid::{Spot, Sub, pixels};
use crate::shape::smooth::single;
use crate::texture::cloth::{Coords, Slopes};

/// 歩いている行と、その描き始めの値。
#[derive(Clone, Copy, Debug)]
struct Line {
    /// 行。
    row: Row,
    /// 描き始めの値。
    value: f32,
}

/// 三角形の上で平らに変わる一つの値。奥行きと同じ道を、単精度のまま歩く。
#[derive(Debug)]
struct Strand {
    /// 残りの行。
    rows: Rows,
    /// 一画素あたりの変わり方。
    tilt: Tilt,
    /// 今の行と、その描き始めの値。
    row: Option<Line>,
    /// 今の列。
    column: i64,
    /// 今の列の値。
    value: f32,
}

impl Strand {
    /// 角 `spots` で値 `values` になるもの。
    ///
    /// # 契約
    /// - 拒む: 描く行の無い三角形は `None`
    /// - 後: まだどの行にもいない @test(strands_walk_down_the_left_edge)
    fn new([a, b, c]: [Spot; 3], [p, q, r]: [f32; 3], ties: Ties) -> Option<Strand> {
        let post = |spot: Spot, depth: f32| Post { spot, depth };
        let shape = Ordered::new([post(a, p), post(b, q), post(c, r)]);
        Some(Strand { rows: Rows::new(&shape, ties)?, tilt: Tilt::of(&shape), row: None, column: 0, value: 0.0 })
    }

    /// 行 `next` の描き始めの値。
    ///
    /// # 契約
    /// - 後: 左の辺が替わった行は平面の値、続く行は前の行の値に、辺の進む画素の数の分の違いを足した値 @test(strands_walk_down_the_left_edge)
    fn enter(&self, next: &Row) -> f32 {
        let (Tilt { across, up }, upper) = (self.tilt, next.left.upper);
        let followed = self.row.as_ref().filter(|line| line.row.left.upper.spot.y == upper.spot.y);
        if let Some(line) = followed {
            let whole = next.left.step / 4_194_304;
            let outer = -up + across * single(whole);
            let carry = next.first.saturating_sub(line.row.first).saturating_sub(whole);
            return line.value + if carry == 0 { outer } else { outer + across * single(carry) };
        }
        let right = pixels(Sub::center(next.first).past(upper.spot.x));
        let above = pixels(Sub::center(next.y).past(upper.spot.y));
        (across * right + upper.depth) + up * above
    }

    /// 窓の画素 (`x`, `y`) の値。行は上から下、列は左から右の順に尋ねる。
    ///
    /// # 契約
    /// - 後: 行の描き始めの値に、一画素ずつ違いを足した値 @test(strands_walk_down_the_left_edge)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> f32)]
    fn at(&mut self, x: u32, y: u32) -> f32 {
        while self.row.as_ref().is_none_or(|line| line.row.y > i64::from(y)) {
            let Some(next) = self.rows.advance() else { return self.value };
            let value = self.enter(&next);
            (self.row, self.column, self.value) = (Some(Line { row: next, value }), next.first, value);
        }
        while self.column < i64::from(x) {
            self.value += self.tilt.across;
            self.column = self.column.saturating_add(1);
        }
        self.value
    }
}

/// 三角形の、割る前のテクスチャの座標。
#[derive(Debug)]
pub struct Loom {
    /// 横。
    s: Strand,
    /// 縦。
    t: Strand,
    /// 割る数。
    q: Strand,
}

impl Loom {
    /// 角 `spots` で、切り取りの座標の割る数で割った座標 (横・縦・割る数) が `coords` になるもの。
    ///
    /// # 契約
    /// - 拒む: 描く行の無い三角形は `None`
    /// - 後: 座標ごとの平面 @test(strands_walk_down_the_left_edge)
    #[must_use]
    pub fn new((spots, ties): ([Spot; 3], Ties), [[s0, t0, q0], [s1, t1, q1], [s2, t2, q2]]: [[f32; 3]; 3]) -> Option<Loom> {
        Some(Loom { s: Strand::new(spots, [s0, s1, s2], ties)?, t: Strand::new(spots, [t0, t1, t2], ties)?, q: Strand::new(spots, [q0, q1, q2], ties)? })
    }

    /// 三つの平面の傾き。
    ///
    /// # 契約
    /// - 後: 準備で決まる右と上の画素への変わり方 @test(strands_walk_down_the_left_edge)
    #[must_use]
    pub(crate) fn slopes(&self) -> Slopes {
        let [s, t, q] = [&self.s, &self.t, &self.q].map(|strand| strand.tilt);
        Slopes { across: [s.across, t.across, q.across], up: [s.up, t.up, q.up] }
    }

    /// 窓の画素 (`x`, `y`) の座標と、隣の画素との違い。行は上から下、列は左から右の順に尋ねる。
    ///
    /// # 契約
    /// - 後: 三つの平面の値 @test(strands_walk_down_the_left_edge)
    #[flux_rs::spec(fn(&mut Self, Point<u32>) -> Coords)]
    pub fn at(&mut self, Point { x, y }: Point<u32>) -> Coords {
        let (s, t, q) = (self.s.tilt, self.t.tilt, self.q.tilt);
        Coords { at: [self.s.at(x, y), self.t.at(x, y), self.q.at(x, y)], across: [s.across, t.across, q.across], up: [s.up, t.up, q.up], direct: false }
    }
}

/// 単位 1 のテクスチャの座標の、窓の上の平面。横・縦・割る数は、窓の画素の一次式。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sheeted {
    /// 値を決めた角の、窓の画素の座標。
    origin: [f32; 2],
    /// その角の横・縦・割る数。
    at: [f32; 3],
    /// 右の画素への変わり方。
    across: [f32; 3],
    /// 上の画素への変わり方。
    up: [f32; 3],
}

/// 角の窓の画素の座標。
fn placed(spot: Spot) -> [f32; 2] {
    let pixels = |sub: i64| narrow(real(sub)) / 256.0;
    [pixels(spot.x.0), pixels(spot.y.0)]
}

impl Sheeted {
    /// どこでも座標が `coords` (横・縦・割る数) の平面。
    ///
    /// # 契約
    /// - 後: 変わらない @test(sake-gl shape::loom::tests::sheets_pass_through_their_corners)
    #[must_use]
    pub const fn still([s, t, _, q]: [f32; 4]) -> Sheeted {
        Sheeted { origin: [0.0; 2], at: [s, t, q], across: [0.0; 3], up: [0.0; 3] }
    }

    /// 二つの角を結ぶ線の上で、角の値を通る平面。
    ///
    /// # 契約
    /// - 後: 線に沿った一次式。長さの無い線は初めの角の値 @test(sake-gl shape::loom::tests::sheets_pass_through_their_corners)
    #[must_use]
    pub fn along([from, to]: [Spot; 2], [first, second]: [[f32; 3]; 2]) -> Sheeted {
        let ([x0, y0], [x1, y1]) = (placed(from), placed(to));
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length = dx * dx + dy * dy;
        let share = if length == 0.0 { [0.0; 2] } else { [dx / length, dy / length] };
        let change: [f32; 3] = core::array::from_fn(|index| part(second, index) - part(first, index));
        let [across, up] = share.map(|share| change.map(|change| change * share));
        Sheeted { origin: [x0, y0], at: first, across, up }
    }

    /// 三つの角の値を通る平面。
    ///
    /// # 契約
    /// - 後: 三つの角で角の値になる。面積の無い三角形は初めの角の値 @test(sake-gl shape::loom::tests::sheets_pass_through_their_corners)
    #[must_use]
    pub fn across([a, b, c]: [Spot; 3], [first, second, third]: [[f32; 3]; 3]) -> Sheeted {
        let ([x0, y0], [x1, y1], [x2, y2]) = (placed(a), placed(b), placed(c));
        let ([u0, v0], [u1, v1]) = ([x1 - x0, y1 - y0], [x2 - x0, y2 - y0]);
        let area = u0 * v1 - u1 * v0;
        let inverse = if area == 0.0 { 0.0 } else { 1.0 / area };
        let change = |to: [f32; 3]| -> [f32; 3] { core::array::from_fn(|index| part(to, index) - part(first, index)) };
        let (near, far) = (change(second), change(third));
        let slope = |one: f32, other: f32| -> [f32; 3] { core::array::from_fn(|index| (part(near, index) * one - part(far, index) * other) * inverse) };
        Sheeted { origin: [x0, y0], at: first, across: slope(v1, v0), up: slope(-u1, -u0) }
    }

    /// 窓の画素 (`x`, `y`) の中心の座標。
    ///
    /// # 契約
    /// - 後: 平面の値と傾き @test(sake-gl shape::loom::tests::sheets_pass_through_their_corners)
    #[must_use]
    pub fn at(&self, Point { x, y }: Point<u32>) -> Coords {
        let [x0, y0] = self.origin;
        let (dx, dy) = (narrow(real(i64::from(x))) + 0.5 - x0, narrow(real(i64::from(y))) + 0.5 - y0);
        let at = core::array::from_fn(|index| part(self.at, index) + part(self.across, index) * dx + part(self.up, index) * dy);
        Coords { at, across: self.across, up: self.up, direct: false }
    }
}

/// 組の `index` 番の値 (3 つの外は三つ目)。
const fn part([first, second, third]: [f32; 3], index: usize) -> f32 {
    match index {
        0 => first,
        1 => second,
        _ => third,
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Point;
    use proptest::prelude::*;

    use super::{Loom, Sheeted};
    use crate::shape::grid::{Spot, Sub};
    use crate::shape::fill::Ties;

    proptest! {
        #[test]
        fn sheets_pass_through_their_corners(corners in [(0u8..64, 0u8..64), (0u8..64, 0u8..64), (0u8..64, 0u8..64)], values in [0u8..16, 0u8..16, 0u8..16]) {
            // 画素の中心の角。
            let spots = corners.map(|(x, y)| Spot { x: Sub(i64::from(x).saturating_mul(256).saturating_add(128)), y: Sub(i64::from(y).saturating_mul(256).saturating_add(128)) });
            let coords = values.map(|value| [f32::from(value), 0.0, 1.0]);
            let pixel = |(x, y): (u8, u8)| Point { x: u32::from(x), y: u32::from(y) };
            let [a, b, c] = corners;
            let out = |to: (u8, u8)| [f32::from(to.0) - f32::from(a.0), f32::from(to.1) - f32::from(a.1)];
            let ([u0, v0], [u1, v1]) = (out(b), out(c));
            let flat = u0 * v1 == u1 * v0;
            let sheet = Sheeted::across(spots, coords);
            for (corner, want) in corners.into_iter().zip(coords) {
                let [s, _, q] = sheet.at(pixel(corner)).at;
                prop_assert!(flat || (s - want[0]).abs() < 0.01 && (q - 1.0).abs() < 0.01);
            }
            let line = Sheeted::along([spots[0], spots[1]], [coords[0], coords[1]]);
            let [first, ..] = line.at(pixel(a)).at;
            prop_assert!((first - coords[0][0]).abs() < 0.01);
            let [end, ..] = line.at(pixel(b)).at;
            prop_assert!(a == b || (end - coords[1][0]).abs() < 0.01);
            let still = Sheeted::still([3.0, 4.0, 5.0, 2.0]).at(pixel(c));
            prop_assert_eq!((still.at, still.across), ([3.0, 4.0, 2.0], [0.0; 3]));
        }
    }

    #[test]
    fn strands_walk_down_the_left_edge() {
        let spot = |x: i64, y: i64| Spot { x: Sub(x), y: Sub(y) };
        let spots = [spot(0, 0), spot(1024, 0), spot(0, 1024)];
        let mut loom = Loom::new((spots, Ties::Generic), [[0.0, 0.0, 1.0], [4.0, 0.0, 1.0], [0.0, 8.0, 1.0]]).unwrap();
        assert_eq!([(0, 3), (0, 1), (2, 1), (1, 0)].map(|(x, y)| loom.at(Point { x, y }).at), [[0.5, 7.0, 1.0], [0.5, 3.0, 1.0], [2.5, 3.0, 1.0], [1.5, 1.0, 1.0]]);
        let coords = loom.at(Point { x: 1, y: 0 });
        assert_eq!((coords.across, coords.up), ([1.0, 0.0, 0.0], [0.0, 2.0, 0.0]));
        assert!(Loom::new(([spot(0, 0), spot(256, 0), spot(512, 0)], Ties::Generic), [[0.0; 3]; 3]).is_none());
    }
}
