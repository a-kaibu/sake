//! 三角形の画素ごとのテクスチャの座標 (kikizake の opengl の tex-tri-*・tex-persp-*・tex-open-*、Windows 実機)。

use sake_geom::Point;
use crate::shape::fill::{Ordered, Post, Row, Rows, Tilt};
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
    fn new([a, b, c]: [Spot; 3], [p, q, r]: [f32; 3]) -> Option<Strand> {
        let post = |spot: Spot, depth: f32| Post { spot, depth };
        let shape = Ordered::new([post(a, p), post(b, q), post(c, r)]);
        Some(Strand { rows: Rows::new(&shape)?, tilt: Tilt::of(&shape), row: None, column: 0, value: 0.0 })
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
    pub fn new(spots: [Spot; 3], [[s0, t0, q0], [s1, t1, q1], [s2, t2, q2]]: [[f32; 3]; 3]) -> Option<Loom> {
        Some(Loom { s: Strand::new(spots, [s0, s1, s2])?, t: Strand::new(spots, [t0, t1, t2])?, q: Strand::new(spots, [q0, q1, q2])? })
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

#[cfg(test)]
mod tests {
    use sake_geom::Point;
    use super::Loom;
    use crate::shape::grid::{Spot, Sub};

    #[test]
    fn strands_walk_down_the_left_edge() {
        let spot = |x: i64, y: i64| Spot { x: Sub(x), y: Sub(y) };
        let spots = [spot(0, 0), spot(1024, 0), spot(0, 1024)];
        let mut loom = Loom::new(spots, [[0.0, 0.0, 1.0], [4.0, 0.0, 1.0], [0.0, 8.0, 1.0]]).unwrap();
        assert_eq!([(0, 3), (0, 1), (2, 1), (1, 0)].map(|(x, y)| loom.at(Point { x, y }).at), [[0.5, 7.0, 1.0], [0.5, 3.0, 1.0], [2.5, 3.0, 1.0], [1.5, 1.0, 1.0]]);
        let coords = loom.at(Point { x: 1, y: 0 });
        assert_eq!((coords.across, coords.up), ([1.0, 0.0, 0.0], [0.0, 2.0, 0.0]));
        assert!(Loom::new([spot(0, 0), spot(256, 0), spot(512, 0)], [[0.0; 3]; 3]).is_none());
    }
}
