//! 三角形の辺と行。

use super::*;

/// 上から下へ歩く辺。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::shape) struct Edge {
    /// 上の端。
    pub(in crate::shape) upper: Post,
    /// 下の端の高さ。
    low: Sub,
    /// 一行下がるごとの横の動き (2 の -22 乗画素)。
    pub(in crate::shape) step: i64,
    /// 上の端より下の、最初の行の中心。
    first: Sub,
    /// そこでの横。
    start: i64,
}

impl Edge {
    /// 角 `upper` から、それより低い角 `lower` への辺。
    ///
    /// # 契約
    /// - 拒む: 同じ高さなら `None`
    /// - 後: 傾きは単精度の割り算を 2 の -22 乗画素に、最初の行での横は 1/256 画素に丸めたもの (ちょうど半分は偶数) @test(centers_right_of_the_left_edge_are_drawn)
    pub(in crate::shape) fn new(upper: Post, lower: Post) -> Option<Edge> {
        let (from, to) = (upper.spot, lower.spot);
        if from.y <= to.y {
            return None;
        }
        let slope = narrow(real(to.x.past(from.x))) / narrow(real(from.y.past(to.y)));
        let step = whole((f64::from(slope) * 4_194_304.0).round_ties_even());
        let first = under(from.y);
        let moved = from.y.past(first).saturating_mul(step.saturating_neg()) >> 8;
        let fine = (from.x.0 << FINE).saturating_sub(moved);
        Some(Edge { upper, low: to.y, step, first, start: divided(fine, 1 << FINE) << FINE })
    }

    /// 高さ `y` の行での横。
    ///
    /// # 契約
    /// - 後: 2 の -22 乗画素の横 @test(centers_right_of_the_left_edge_are_drawn)
    pub(in crate::shape) const fn at(&self, y: Sub) -> i64 {
        self.start.saturating_add((self.first.past(y) >> 8).saturating_mul(self.step))
    }
}

/// 高さ `y` より下の、最初の行の中心。
///
/// # 契約
/// - 後: `y` にある中心は含まない @test(centers_right_of_the_left_edge_are_drawn)
pub(in crate::shape) const fn under(y: Sub) -> Sub {
    Sub::center(y.0.saturating_sub(129) >> 8)
}

/// 横 `at` (2 の -22 乗画素) より右の、最初の列。
///
/// # 契約
/// - 後: 中心が `at` にある列は含まない @test(centers_right_of_the_left_edge_are_drawn)
pub(in crate::shape) const fn column(at: i64) -> i64 {
    ((at >> FINE).saturating_sub(128) >> 8).saturating_add(1)
}

/// 三角形の一行。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::shape) struct Row {
    /// 行 (下から)。
    pub(in crate::shape) y: i64,
    /// 最初の列。
    pub(in crate::shape) first: i64,
    /// 最後の列の次。
    pub(super) end: i64,
    /// 左の辺。
    pub(in crate::shape) left: Edge,
}

/// 三角形の行を上から並べたもの。
#[derive(Debug)]
pub(in crate::shape) struct Rows {
    /// 上から下への辺。
    long: Edge,
    /// 中の角を通る二つの辺。
    short: [Option<Edge>; 2],
    /// 中の角が左か。
    left: bool,
    /// 次の行の中心。
    next: Sub,
}

impl Rows {
    /// 三角形 `shape` の行。
    ///
    /// # 契約
    /// - 拒む: 面積が 0 なら `None`
    /// - 後: 上の角より下の、最初の行から始まる @test(centers_right_of_the_left_edge_are_drawn)
    pub(in crate::shape) fn new(shape: &Ordered) -> Option<Rows> {
        let turn = shape.turn();
        if turn == 0 {
            return None;
        }
        let long = Edge::new(shape.top, shape.bottom)?;
        Some(Rows { long, short: [Edge::new(shape.top, shape.middle), Edge::new(shape.middle, shape.bottom)], left: turn > 0, next: long.first })
    }

    /// 次の行。
    ///
    /// # 契約
    /// - 拒む: 下の角を過ぎたら `None`
    /// - 後: 下の角までの行を一つずつ。列は、左の辺より右で、右の辺までに中心のあるもの @test(centers_right_of_the_left_edge_are_drawn)
    pub(in crate::shape) fn advance(&mut self) -> Option<Row> {
        let y = self.next;
        if y < self.long.low {
            return None;
        }
        self.next = Sub(y.0.saturating_sub(256));
        let short = self.short.into_iter().flatten().find(|edge| edge.low <= y && y < edge.upper.spot.y)?;
        let (left, right) = if self.left { (short, self.long) } else { (self.long, short) };
        Some(Row { y: y.pixel(), first: column(left.at(y)), end: column(right.at(y)), left })
    }
}
