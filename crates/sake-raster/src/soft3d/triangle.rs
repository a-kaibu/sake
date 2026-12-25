//! 三角形の辺の歩みと、行ごとの色の帯。

use super::Beyond;
use crate::division::low32;
use super::float::{FRACTION, ceiling, divide, floor, multiply, single, truncate};
use super::planes::{Below, Span, Values};

/// 横に切らない三角形の帯の長さの上限。これより広い三角形は行ごとに左右の端で切り、この長さごとに色を取り直す。
const CHUNK: i64 = 0x100;
/// 一画素の色の変化 (8.8) がこれ以上なら、一画素ずつ色を取り直す。
const STEEP: f32 = 32768.0;

/// 三角形の頂点。
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    /// 画面の列。
    pub x: f32,
    /// 画面の行。
    pub y: f32,
    /// 混ぜる値。
    pub values: Values,
}

/// 段の深さを、帯の長さによらず一画素の歩みで追う三角形の、頂点の列の幅の上限。
const NARROW: i64 = 16;

/// 歩みを止める矩形 (画素)。右と下は含まない。
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    /// 左の端。
    pub left: i64,
    /// 上の端。
    pub top: i64,
    /// 右の端。
    pub right: i64,
    /// 下の端。
    pub bottom: i64,
}

/// 辺の歩み。今の行の列と、31 ビットの小数部。
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub(super) column: i64,
    pub(super) error: u32,
    /// 小数部が溢れない行で進む列。
    pub(super) whole: i64,
    /// 一行ごとに小数部へ足す量 (2 の補数)。
    pub(super) fraction: u32,
    /// 小数部が溢れた行で進む列。
    pub(super) carried: i64,
}

impl Edge {
    /// 最初の行で列 `x` を通り、一行ごとに `slope` だけ動く辺。
    fn new(x: f32, slope: f32, advances: bool) -> Result<Self, Beyond> {
        let column = ceiling(x).ok_or(Beyond)?;
        let below = floor(x).and_then(single).ok_or(Beyond)?;
        let error = low_31(truncate(multiply(x - below, FRACTION)).ok_or(Beyond)?.wrapping_sub(1));
        let whole = truncate(slope).ok_or(Beyond)?;
        let Some(below) = single(whole) else {
            return if advances { Err(Beyond) } else { Ok(Self { column, error, whole: 0, fraction: 0, carried: 0 }) };
        };
        let fraction = low32(truncate(multiply(slope - below, FRACTION)).ok_or(Beyond)?);
        let carried = if slope < 0.0 { whole.checked_sub(1) } else { whole.checked_add(1) }.ok_or(Beyond)?;
        Ok(Self { column, error, whole, fraction, carried })
    }

    /// 次の行へ進む。
    ///
    /// # 契約
    /// - 後: 列と小数部を合わせた固定小数点の値に傾きを足した。小数部が溢れたら真 @kani(d3d7_an_edge_steps_by_its_slope)
    pub(super) const fn step(&mut self) -> bool {
        let sum = self.error.wrapping_add(self.fraction);
        self.error = sum & 0x7fff_ffff;
        let carried = sum != self.error;
        self.column = self.column.wrapping_add(if carried { self.carried } else { self.whole });
        carried
    }
}

/// 辺があれば、次の行へ進める。
const fn stepped(edge: &mut Option<Edge>) {
    if let Some(edge) = edge {
        edge.step();
    }
}

/// 下 31 ビット。
const fn low_31(value: i64) -> u32 {
    low32(value) & 0x7fff_ffff
}

/// 頂点を行の順に並べる。
fn sorted([a, b, c]: [Corner; 3]) -> [Corner; 3] {
    if b.y >= a.y {
        if c.y >= b.y {
            [a, b, c]
        } else if c.y >= a.y {
            [a, c, b]
        } else {
            [c, a, b]
        }
    } else if c.y > b.y {
        if c.y < a.y { [b, c, a] } else { [b, a, c] }
    } else {
        [c, b, a]
    }
}

/// 描いている行の残り。
#[derive(Clone, Copy, Debug)]
struct Row {
    /// 次の画素の列。
    x: i64,
    y: i64,
    /// 残りの画素の数。
    left: i64,
    /// 次の画素の色 (8.8)。
    sum: Values,
}

/// 三角形の歩み。[`Walk::span`] が帯を一つずつ返す。
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// 上の頂点から下の頂点への辺。
    long: Edge,
    /// 上の台形と下の台形の、反対側の辺。行が無ければ `None`。
    upper: Option<Edge>,
    lower: Option<Edge>,
    /// 次の行、下の台形の最初の行、終わりの行。
    y: i64,
    middle: i64,
    bottom: i64,
    /// 右から左へ塗るか (長い辺が右にある)。
    back: bool,
    /// 行ごとに左右の端で切るか。
    cut: bool,
    /// 塗る列の範囲。右は含まない。
    left: i64,
    right: i64,
    /// 一度に塗る画素の数の上限。
    chunk: i64,
    /// 今の行の最初の画素の色 (8.8)。
    sum: Values,
    /// 塗る向きの一画素、一行、長い辺に沿った一行 (小数部が溢れない行と溢れる行) の色の変化。
    across: Values,
    down: Values,
    plain: Values,
    carry: Values,
    /// 長い辺が描画先の外にあって、色を端の画素で数えている。
    parked: bool,
    /// 左右の端で切らず、頂点の列の幅が [`NARROW`] 以下か。
    narrow: bool,
    row: Option<Row>,
}

/// 色の、横と縦の一画素ごとの変化。
struct Slopes {
    across: Values,
    down: Values,
}

impl Slopes {
    /// 三つの頂点の色の平面。
    fn new([top, middle, bottom]: &[Corner; 3], determinant: f32) -> Self {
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
    const fn side(&self) -> i64 {
        if self.back { self.right.wrapping_sub(1) } else { self.left }
    }

    /// 長い辺の画素が、塗り始める側の端からどれだけ外にあるか。
    const fn outside(&self) -> i64 {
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
    fn piece(&mut self, row: Row) -> Result<Span, Beyond> {
        let length = if self.cut { row.left.min(self.chunk) } else { row.left };
        let left = row.left.wrapping_sub(length);
        let mut sum = row.sum;
        sum.add_scaled(single(self.chunk).ok_or(Beyond)?, self.across);
        let x = if self.back { row.x.wrapping_sub(length) } else { row.x.wrapping_add(length) };
        self.row = if left > 0 { Some(Row { x, y: row.y, left, sum }) } else { None };
        Ok(Span { x: row.x, y: row.y, length, back: self.back, start: row.sum, change: self.across, down: Some(Below { change: self.down, narrow: self.narrow }) })
    }

    /// 今の行 [`Walk::y`] の塗る範囲を [`Walk::row`] に置く。
    fn start_row(&mut self) {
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
    fn advance(&mut self) -> Result<(), Beyond> {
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
