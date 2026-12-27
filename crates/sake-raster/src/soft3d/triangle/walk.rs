//! 三角形を行ごとに歩く。

use super::*;

/// 描いている行の残り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    /// 次の画素の列。
    pub(super) x: i64,
    pub(super) y: i64,
    /// 残りの画素の数。
    pub(super) left: i64,
    /// 次の画素の色 (8.8)。
    pub(super) sum: Values,
}

/// 三角形の歩み。[`Walk::span`] が帯を一つずつ返す。
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// 上の頂点から下の頂点への辺。
    pub(super) long: Edge,
    /// 上の台形と下の台形の、反対側の辺。行が無ければ `None`。
    pub(super) upper: Option<Edge>,
    pub(super) lower: Option<Edge>,
    /// 次の行、下の台形の最初の行、終わりの行。
    pub(super) y: i64,
    pub(super) middle: i64,
    pub(super) bottom: i64,
    /// 右から左へ塗るか (長い辺が右にある)。
    pub(super) back: bool,
    /// 行ごとに左右の端で切るか。
    pub(super) cut: bool,
    /// 塗る列の範囲。右は含まない。
    pub(super) left: i64,
    pub(super) right: i64,
    /// 一度に塗る画素の数の上限。
    pub(super) chunk: i64,
    /// 今の行の最初の画素の色 (8.8)。
    pub(super) sum: Values,
    /// 塗る向きの一画素、一行、長い辺に沿った一行 (小数部が溢れない行と溢れる行) の色の変化。
    pub(super) across: Values,
    pub(super) down: Values,
    pub(super) plain: Values,
    pub(super) carry: Values,
    /// 長い辺が描画先の外にあって、色を端の画素で数えている。
    pub(super) parked: bool,
    /// 左右の端で切らず、頂点の列の幅が [`NARROW`] 以下か。
    pub(super) narrow: bool,
    pub(super) row: Option<Row>,
}

/// 色の、横と縦の一画素ごとの変化。
pub(super) struct Slopes {
    pub(super) across: Values,
    pub(super) down: Values,
}

impl Slopes {
    /// 三つの頂点の色の平面。
    pub(super) fn new([top, middle, bottom]: &[Corner; 3], determinant: f32) -> Self {
        let inverse = divide(1.0, determinant);
        let (a, b) = ((middle.x - top.x) * inverse, (middle.y - top.y) * inverse);
        let (c, d) = ((bottom.x - top.x) * inverse, (bottom.y - top.y) * inverse);
        let first = middle.values.with(top.values, |value, top| value - top);
        let second = bottom.values.with(top.values, |value, top| value - top);
        Self { across: second.with(first, |second, first| b * second - d * first), down: first.with(second, |first, second| c * first - a * second) }
    }
}

impl Walk {
    /// 三角形 `corners` の歩み。どの値も平面で混ぜる。
    pub fn new(corners: [Corner; 3], extent: Extent) -> Result<Option<Self>, Beyond> {
        let order = sorted(corners);
        let [top, middle, bottom] = order;
        let determinant = (middle.y - top.y) * (bottom.x - top.x) - (bottom.y - top.y) * (middle.x - top.x);
        if determinant == 0.0 {
            return Ok(None);
        }
        let back = determinant > 0.0;
        let columns = [ceiling(top.x).ok_or(Beyond)?, ceiling(middle.x).ok_or(Beyond)?, ceiling(bottom.x).ok_or(Beyond)?];
        let [x0, x1, x2] = columns;
        let (left, right) = (x0.min(x1).min(x2), x0.max(x1).max(x2));
        let first = ceiling(top.y).ok_or(Beyond)?.max(extent.top);
        let end = ceiling(bottom.y).ok_or(Beyond)?.min(extent.bottom);
        let turn = ceiling(middle.y).ok_or(Beyond)?.max(extent.top).min(extent.bottom);
        if first >= end || left >= extent.right || right <= extent.left || right <= left {
            return Ok(None);
        }
        // 上の辺の行が描画先の上へ切れたときも、折れ目は最初の行より上へは行かない。
        let turn = turn.max(first).min(end);
        let slope = divide(bottom.x - top.x, bottom.y - top.y);
        let skipped = single(first).ok_or(Beyond)? - top.y;
        let moved = skipped * slope;
        let start = moved + top.x;
        let mut long = Edge::new(start, slope, first.checked_add(1).is_some_and(|next| next < end))?;
        let mut upper = if first < turn {
            let slope = (middle.x - top.x) / (middle.y - top.y);
            Some(Edge::new(slope * skipped + top.x, slope, first.checked_add(1).is_some_and(|next| next < turn))?)
        } else {
            None
        };
        let mut lower = if turn < end {
            let slope = (bottom.x - middle.x) / (bottom.y - middle.y);
            let skipped = single(turn).ok_or(Beyond)? - middle.y;
            Some(Edge::new(skipped * slope + middle.x, slope, turn.checked_add(1).is_some_and(|next| next < end))?)
        } else {
            None
        };
        if back {
            // 右から左へは、切り上げた列の一つ左から塗る。
            long.column = long.column.wrapping_sub(1);
            for edge in [&mut upper, &mut lower].into_iter().flatten() {
                edge.column = edge.column.wrapping_sub(1);
            }
        }
        let slopes = Slopes::new(&order, determinant);
        let across = slopes.across.with(Values::ZERO, |change, _| if back { -change } else { change });
        let chunk = if across.steepest() >= STEEP { 1 } else { CHUNK };
        let inside = left >= extent.left && right <= extent.right && right.checked_sub(left).is_some_and(|width| width <= chunk);
        let mut plain = slopes.down;
        plain.add_scaled(single(long.whole).ok_or(Beyond)?, slopes.across);
        let mut carry = plain;
        carry.add_scaled(if long.carried > long.whole { 1.0 } else { -1.0 }, slopes.across);
        let mut walk = Self { long, upper, lower, y: first, middle: turn, bottom: end, back, cut: !inside, left: extent.left, right: extent.right, chunk, sum: Values::ZERO, across, down: slopes.down, plain, carry, narrow: inside && right.checked_sub(left).is_some_and(|width| width <= NARROW), parked: false, row: None };
        walk.parked = walk.cut && walk.outside() > 0;
        // 最初の行の色は、長い辺の画素を描画先の端に止めた画素で取る。
        let anchor = if walk.outside() > 0 { walk.side() } else { long.column };
        let shift = (single(anchor).ok_or(Beyond)? - start) + moved;
        walk.sum = slopes.across.with(top.values, |across, value| shift * across + value).with(slopes.down, |sum, down| sum + skipped * down);
        Ok(Some(walk))
    }

    /// 描画先の左右の端で切らずに塗るか。
    #[must_use]
    pub const fn runs_on(&self) -> bool {
        !self.cut
    }

    /// 塗り始める側の端の列。
    pub(super) const fn side(&self) -> i64 {
        if self.back { self.right.wrapping_sub(1) } else { self.left }
    }

    /// 長い辺の画素が、塗り始める側の端からどれだけ外にあるか。
    pub(super) const fn outside(&self) -> i64 {
        if self.back { self.long.column.wrapping_sub(self.side()) } else { self.side().wrapping_sub(self.long.column) }
    }

    /// 次の帯。
    pub fn span(&mut self) -> Result<Option<Span>, Beyond> {
        loop {
            if let Some(row) = self.row {
                let span = self.piece(row)?;
                return Ok(Some(span));
            }
            if self.y >= self.bottom {
                return Ok(None);
            }
            self.start_row();
            if self.y >= self.bottom {
                return Ok(None);
            }
            self.advance()?;
        }
    }

    /// 行の残り `row` から帯を一つ取る。
    pub(super) fn piece(&mut self, row: Row) -> Result<Span, Beyond> {
        let length = if self.cut { row.left.min(self.chunk) } else { row.left };
        let left = row.left.wrapping_sub(length);
        let mut sum = row.sum;
        sum.add_scaled(single(self.chunk).ok_or(Beyond)?, self.across);
        let x = if self.back { row.x.wrapping_sub(length) } else { row.x.wrapping_add(length) };
        self.row = if left > 0 { Some(Row { x, y: row.y, left, sum }) } else { None };
        Ok(Span { x: row.x, y: row.y, length, back: self.back, start: row.sum, change: self.across, down: Some(Below { change: self.down, narrow: self.narrow }) })
    }

    /// 今の行 [`Walk::y`] の塗る範囲を [`Walk::row`] に置く。
    pub(super) fn start_row(&mut self) {
        let edge = if self.y < self.middle { self.upper } else { self.lower };
        let Some(edge) = edge else { return };
        let (mut from, mut to) = (self.long.column, edge.column);
        if self.cut {
            let gone = if self.back { from < self.left && self.long.carried <= 0 } else { from >= self.right && self.long.carried >= 0 };
            if gone {
                self.y = self.bottom;
                return;
            }
            if self.back {
                (from, to) = (from.min(self.side()), to.max(self.left.wrapping_sub(1)));
            } else {
                (from, to) = (from.max(self.left), to.min(self.right));
            }
        }
        let left = if self.back { from.wrapping_sub(to) } else { to.wrapping_sub(from) };
        self.row = if left > 0 { Some(Row { x: from, y: self.y, left, sum: self.sum }) } else { None };
    }

    /// 辺と色を次の行へ進める。
    pub(super) fn advance(&mut self) -> Result<(), Beyond> {
        let upper = self.y < self.middle;
        self.y = self.y.wrapping_add(1);
        if self.y >= self.bottom {
            return Ok(());
        }
        let carried = self.long.step();
        if upper {
            stepped(&mut self.upper);
        } else {
            stepped(&mut self.lower);
        }
        let along = if carried { self.carry } else { self.plain };
        self.sum.add_scaled(1.0, if self.parked { self.down } else { along });
        let outside = self.outside();
        if self.cut && self.parked != (outside > 0) {
            // 外へ出るときは端の画素まで中へ、戻るときは端の画素から辺まで動かす。
            self.sum.add_scaled(single(outside.wrapping_abs()).ok_or(Beyond)?, self.across);
            self.parked = outside > 0;
        }
        Ok(())
    }
}
