//! 輪郭の走査変換: 1/64 の升目の点の輪郭を、細かい標本の行ごとの灯りの範囲にする。
//!
//! 座標は標本の升目の 1/64 (y は上向き)、列か行 k の真ん中は 64k + 32。直線の辺は真ん中を辺に含めて左右とも灯し、
//! 二次曲線は極値で分けた単調な片を整数の陰関数で升目ごとに歩く。頂点が行の真ん中に乗るときは前後の向きで決める。
//! 細くて標本の真ん中に当たらない所は、[`Dropout`] があれば標本を一つ補う。そのために列の交わりも行と同じように持つ。
//! 規則の出どころは project の測定の覚え (曲線の走査変換) で、CI の Windows の画素 (guest/textsys.golden) と合う。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::{ceil_div, floor_div};
use sake_ordered::BTreeMap;
use std::num::Wrapping;

use super::Dropout;
mod lines;
use lines::{Lines, over};
pub use lines::{Over, nearest};
mod curve;
pub use curve::{Bend, corner};
use curve::{center, Walk};
mod turns;
use turns::{bare, opposite, extremum};

/// 標本の升目の 1/64 の座標。計算は 3200 までの片だけで行うので回らない (大きさの上限は [`Walk::new`] が拒む)。
type Units = Wrapping<i64>;

/// 一つの片の横と縦の長さの上限 (標本 50 個分)。超える片は半分に分ける。
const LONGEST: i64 = 3200;
/// 走査できる片の大きさの上限: 端までの長さのビット数。
const SIDE_BITS: u32 = 12;
/// 走査できる片の大きさの上限: 判別の値のビット数。
const CROSS_BITS: u32 = 25;

/// 輪郭の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// 横 (右向き)。
    pub x: i64,
    /// 縦 (上向き)。
    pub y: i64,
    /// 曲線の上の点か (偽なら制御点)。
    pub on: bool,
}

/// 位置 (横, 縦)。
type At = (Units, Units);

/// 灯りの範囲: 列 `start` から `end` の前まで。
pub type Span = (i64, i64);

/// 続く二つの制御点の間の点の丸め方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Midpoint {
    /// 横も縦も半分を大きい方へ (GDI)。
    #[default]
    Upward,
    /// 横も縦も小さい方へ (対称なグリッドフィットの印の無い大きさの DirectWrite)。
    Downward,
}

/// 走査変換の途中: 行ごとの交わりと、歩いている輪郭の頂点。
#[derive(Default)]
pub struct Scan {
    /// 間の点の丸め方。
    midpoint: Midpoint,
    /// 行ごとの列の交わり。
    rows: Lines,
    /// 列ごとの行の交わり。
    columns: Lines,
}

/// 輪郭の一回りの頂点の並び (同じ位置の続きは除く)。
struct Vertices {
    /// 二つ前の頂点 (始点の次へ進むまで `None`)。
    before: Option<At>,
    /// 今の頂点。
    now: At,
    /// 始点の次の頂点。
    second: Option<At>,
}

impl Scan {
    /// 間の点の丸め方が `midpoint` の、交わりの無い走査。
    ///
    /// # 契約
    /// - 後: 交わりは無い @test(a_midpoint_between_two_controls_rounds_by_the_rule)
    #[must_use]
    pub fn rounding(midpoint: Midpoint) -> Scan {
        Scan { midpoint, ..Scan::default() }
    }

    /// `dropout` で補うための交わりの無い走査: smart な補い方は交わりの位置も覚える。
    ///
    /// # 契約
    /// - 後: 交わりは無い @test(the_smart_dropout_lights_the_nearer_sample)
    #[must_use]
    pub fn filling(dropout: Dropout) -> Scan {
        let mut scan = Scan::default();
        if matches!(dropout, Dropout::SmartWithStubs | Dropout::SmartWithoutStubs) {
            scan.rows.positions = Some(BTreeMap::new());
            scan.columns.positions = Some(BTreeMap::new());
        }
        scan
    }

    /// 直線の辺の行と列の交わり。
    ///
    /// # 契約
    /// - 後: 上りの辺と左向きの辺は灯り始め、下りの辺と右向きの辺は灯り終えの交わり ([`Lines::edge`]) を足した @test(straight_edges_light_the_centers_on_both_sides)
    fn edge(&mut self, from: At, to: At) {
        let turned = |at: At| (at.1, at.0);
        self.rows.edge(turned(from), turned(to), to.1 > from.1);
        self.columns.edge(from, to, to.0 < from.0);
    }

    /// 二次曲線を単調な片に分けて、片ごとの交わりを足す。
    ///
    /// # 契約
    /// - 拒む: 片が [`Walk::new`] の上限を超えれば `None`
    /// - 後: 縦の極値、横の極値、[`LONGEST`] の順に分けた片ごとに、終点を頂点にしてから交わりを足した @test(curves_stay_near_the_exact_parabola)
    fn curve(&mut self, vertices: &mut Vertices, from: At, control: At, to: At) -> Option<()> {
        // 分けた後ろ半分は積んでおき、前の半分から順に片付ける。
        let mut rest = vec![(from, control, to)];
        while let Some((from, control, to)) = rest.pop() {
            let (a, b) = (control.0 - from.0, control.1 - from.1);
            let (c, d) = (to.0 - control.0, to.1 - control.1);
            let long = |from: Units, to: Units| (to - from).0.unsigned_abs() > LONGEST.unsigned_abs();
            if opposite(b, d) {
                let (y, left, x, right) = extremum((from.1, from.0), (control.1, control.0), (b, a), (d, c));
                rest.push(((x, y), (right, y), to));
                rest.push((from, (left, y), (x, y)));
            } else if opposite(a, c) {
                let (x, low, y, high) = extremum(from, control, (a, b), (c, d));
                rest.push(((x, y), (x, high), to));
                rest.push((from, (x, low), (x, y)));
            } else if long(from.0, to.0) || long(from.1, to.1) {
                let half = |p: At, q: At| ((p.0 + q.0) >> 1, (p.1 + q.1) >> 1);
                let (left, right) = (half(from, control), half(control, to));
                let middle = half(left, right);
                rest.push((middle, right, to));
                rest.push((from, left, middle));
            } else {
                self.vertex(vertices, to);
                if b * c == a * d {
                    self.edge(from, to);
                } else {
                    Walk::new(from, control, to)?.trace(&mut self.rows, &mut self.columns);
                    let points = [from, control, to];
                    self.rows.curve_positions(points.map(|(x, y)| (y.0, x.0)));
                    self.columns.curve_positions(points.map(|(x, y)| (x.0, y.0)));
                }
            }
        }
        Some(())
    }

    /// 一つの輪郭の交わりを足す。
    ///
    /// # 契約
    /// - 拒む: 曲線の片が走査できる大きさを超えれば `None`
    /// - 後: 点が一つ以下の輪郭は何も足さない。他は終わりの点 (制御点なら前の点か間の点) から一回りの辺と曲線の交わりを足した @test(straight_edges_light_the_centers_on_both_sides)
    #[flux_rs::spec(fn(&mut Self, &[Point]) -> Option<()>)]
    pub fn contour(&mut self, points: &[Point]) -> Option<()> {
        let at = |point: &Point| (Wrapping(point.x), Wrapping(point.y));
        let (Some((last, fore)), true) = (points.split_last(), points.len() > 1) else { return Some(()) };
        let before = fore.last()?;
        // 始点: 終わりの点が曲線の上ならそこ、制御点ならその前の点か間の点で、終わりの点を最初にたどる。
        let start = if last.on { at(last) } else if before.on { at(before) } else { self.middle(at(before), at(last)) };
        let mut path: Vec<Point> = Vec::with_capacity(points.len());
        if last.on {
            path.extend(points);
        } else {
            path.push(*last);
            path.extend(fore);
        }
        let mut vertices = Vertices { before: None, now: start, second: None };
        let mut now = start;
        let mut rest = path.iter().peekable();
        while let Some(point) = rest.next() {
            if point.on {
                self.vertex(&mut vertices, at(point));
                self.edge(now, at(point));
                now = at(point);
                continue;
            }
            let to = match rest.peek() {
                Some(next) if next.on => at(next),
                Some(next) => self.middle(at(point), at(next)),
                None => start,
            };
            if rest.peek().is_some_and(|next| next.on) {
                rest.next();
            }
            self.curve(&mut vertices, now, at(point), to)?;
            now = to;
        }
        if let (Some(before), Some(second)) = (vertices.before, vertices.second) {
            self.turn(before, vertices.now, second);
        }
        Some(())
    }

    /// 行ごとの灯りの範囲 (行の番号の順)。細い所で欠ける標本は `dropout` の決まりで補う。
    ///
    /// # 契約
    /// - 拒む: 灯り始めと灯り終えの数が合わない行か列があれば `None`
    /// - 後: 並べた灯り始めと灯り終えを順に組にした、空でない範囲と、`dropout` の補う標本 ([`Scan::filled`])。範囲は重なることもある @test(straight_edges_light_the_centers_on_both_sides)
    #[must_use]
    pub fn spans(&self, dropout: Dropout) -> Option<Vec<(i64, Vec<Span>)>> {
        let pairs = self.rows.pairs()?;
        let mut lit = bare(&pairs);
        match dropout {
            Dropout::Off => {}
            Dropout::WithStubs | Dropout::WithoutStubs => self.filled(&pairs, &mut lit, dropout)?,
            // 位置を覚えていない走査 ([`Scan::filling`] で作らない走査) は答えない。
            Dropout::SmartWithStubs | Dropout::SmartWithoutStubs => {
                (self.rows.positions.is_some() && self.columns.positions.is_some()).then_some(())?;
                self.filled(&pairs, &mut lit, dropout)?;
            }
        }
        Some(lit.into_iter().collect())
    }

    /// 二つの真ん中の間に落ちた細い所に、左か下の標本を補う。
    ///
    /// # 契約
    /// - 前: `pairs` は行の交わりの組、`lit` は行ごとの灯り
    /// - 拒む: 灯り始めと灯り終えの数が合わない列があれば `None`
    /// - 後: 始めと終わりが同じ番号の組のうち、両側のどちらの標本も灯っておらず、前後の行 (列) のどちらへも輪郭が続くもの (`dropout` が先端を除くものでなければ続かないものも) ごとに、行を下から先に、列は上から、番号の一つ前の標本 (smart な補い方は [`Lines::nearer`] の標本) を灯した (足した標本も灯りに数える) @test(a_thin_stroke_keeps_a_sample) @test(the_upper_of_two_thin_strokes_is_kept)
    #[flux_rs::spec(fn(&Self, &[(i64, Vec<Span>)], &mut BTreeMap<i64, Vec<Span>>, Dropout) -> Option<()>)]
    fn filled(&self, pairs: &[(i64, Vec<Span>)], lit: &mut BTreeMap<i64, Vec<Span>>, dropout: Dropout) -> Option<()> {
        let stubs = !matches!(dropout, Dropout::WithoutStubs | Dropout::SmartWithoutStubs);
        let smart = matches!(dropout, Dropout::SmartWithStubs | Dropout::SmartWithoutStubs);
        let is_lit = |lit: &BTreeMap<i64, Vec<Span>>, row: i64, column: i64| lit.get(&row).is_some_and(|spans| spans.iter().any(|(start, end)| (*start..*end).contains(&column)));
        // 行 (列) `line` の番号 `at` の所から、隣の行 (列) へ続く輪郭があるか。
        let goes_on = |along: &Lines, across: &Lines, line: i64, at: i64| {
            let before = at.wrapping_sub(1);
            let side = |next: i64, between: i64| along.count(next, at).saturating_add(across.count(before, between)).saturating_add(across.count(at, between)) >= 2;
            side(line.wrapping_add(1), line.wrapping_add(1)) && side(line.wrapping_sub(1), line)
        };
        for (row, spans) in pairs {
            for (at, _) in spans.iter().filter(|(start, end)| start == end) {
                let left = at.wrapping_sub(1);
                if !is_lit(lit, *row, left) && !is_lit(lit, *row, *at) && (stubs || goes_on(&self.rows, &self.columns, *row, *at)) {
                    let lone = self.rows.nearer(*row, *at).filter(|_| smart).absent(Absent::Omitted, left);
                    lit.entry(*row).or_default().push((lone, lone.wrapping_add(1)));
                }
            }
        }
        for (column, spans) in self.columns.pairs()? {
            for (at, _) in spans.iter().rev().filter(|(start, end)| start == end) {
                let below = at.wrapping_sub(1);
                if !is_lit(lit, below, column) && !is_lit(lit, *at, column) && (stubs || goes_on(&self.columns, &self.rows, column, *at)) {
                    let lone = self.columns.nearer(column, *at).filter(|_| smart).absent(Absent::Omitted, below);
                    lit.entry(lone).or_default().push((column, column.wrapping_add(1)));
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
