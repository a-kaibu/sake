//! 幅のある実線の画素 (Xorg の `miWideSegment` と、継ぎ目が直角の `miPolyRectangle`)。

use core::num::NonZeroU64;

use sake_geom::{Point, Rect};
use sake_num::Clamped as _;
use sake_raster::single::floor_i64;

/// 線分の両端。
#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    pub(super) from: Point<i32>,
    pub(super) to: Point<i32>,
}

/// 多角形の左右どちらかの辺を、一段ずつ下へたどる状態。
#[derive(Clone, Copy, Debug, Default)]
struct Edge {
    x: i64,
    stepx: i64,
    signdx: i64,
    dx: i64,
    dy: i64,
    e: i64,
    height: i64,
}

/// 辺の通る点の行 (線の始めからの差) と、その点の `x * dy - y * dx` の値 `k`。
#[derive(Clone, Copy, Debug)]
struct Through {
    y: f64,
    k: f64,
}

/// 辺の向き。
#[derive(Clone, Copy, Debug)]
struct Slope {
    dx: i64,
    dy: i64,
}

/// `ICEIL`。
fn ceiling(value: f64) -> i64 {
    floor_i64(-value).saturating_neg()
}

/// `miPolyBuildEdge`。`origin` は線の始め、`left` は左の辺 (右へ 1 ずらす)。辺の始まる行と辺を返す。
fn edge(through: Through, slope: Slope, origin: Point<i64>, left: bool) -> (i64, Edge) {
    let Slope { mut dx, mut dy } = slope;
    let mut k = through.k;
    if dy < 0 {
        dy = dy.saturating_neg();
        dx = dx.saturating_neg();
        k = -k;
    }
    // (水平な向きの辺は無いので、`dy` は正)
    let rows = NonZeroU64::MIN.saturating_add(dy.unsigned_abs().saturating_sub(1));
    let quotient = |value: i64| i64::clamped(value.unsigned_abs() / rows);
    let remainder = |value: i64| i64::clamped(value.unsigned_abs() % rows);
    let y = ceiling(through.y);
    let xady = ceiling(k).saturating_add(y.saturating_mul(dx));
    let x = if xady <= 0 { quotient(xady).saturating_neg().saturating_sub(1) } else { quotient(xady.saturating_sub(1)) };
    let mut e = xady.saturating_sub(x.saturating_mul(dy));
    let (signdx, stepx, dx) = if dx >= 0 {
        (1, quotient(dx), remainder(dx))
    } else {
        e = dy.saturating_sub(e).saturating_add(1);
        (-1, quotient(dx).saturating_neg(), remainder(dx))
    };
    let x = x.saturating_add(i64::from(left)).saturating_add(origin.x);
    (y.saturating_add(origin.y), Edge { x, stepx, signdx, dx, dy, e: e.saturating_sub(dy), height: 0 })
}

impl Edge {
    const fn step(&mut self) {
        self.x = self.x.saturating_add(self.stepx);
        self.e = self.e.saturating_add(self.dx);
        if self.e > 0 {
            self.x = self.x.saturating_add(self.signdx);
            self.e = self.e.saturating_sub(self.dy);
        }
    }
}

fn span(rects: &mut Vec<Rect<i32>>, y: i64, across: (i64, i64)) {
    let top = i32::clamped(y);
    rects.push(Rect { left: i32::clamped(across.0), top, right: i32::clamped(across.1), bottom: top.saturating_add(1) });
}

/// `miFillPolyHelper`。行 `top` から、左右の辺の間を塗る。
fn filled(top: i64, left: [Edge; 2], right: [Edge; 2]) -> Vec<Rect<i32>> {
    let mut rects = Vec::new();
    let (mut lefts, mut rights) = (left.into_iter(), right.into_iter());
    let (mut l, mut r) = (Edge::default(), Edge::default());
    let mut y = top;
    loop {
        if l.height == 0 {
            let Some(next) = lefts.next() else { break };
            l = next;
        }
        if r.height == 0 {
            let Some(next) = rights.next() else { break };
            r = next;
        }
        let height = l.height.min(r.height);
        l.height = l.height.saturating_sub(height);
        r.height = r.height.saturating_sub(height);
        for _ in 0..height {
            if r.x >= l.x {
                span(&mut rects, y, (l.x, r.x.saturating_add(1)));
            }
            y = y.saturating_add(1);
            l.step();
            r.step();
        }
    }
    rects
}

/// 左上 `at` の、横と縦が `size` の長方形。
fn sized(at: Point<i64>, size: (i64, i64)) -> Rect<i32> {
    Rect { left: i32::clamped(at.x), top: i32::clamped(at.y), right: i32::clamped(at.x.saturating_add(size.0)), bottom: i32::clamped(at.y.saturating_add(size.1)) }
}

/// 幅 `width` (1 以上) の線分の画素。`project` なら両端を幅の半分だけ延ばす (cap-style の Projecting)。
///
/// 両端が同じ点なら、延ばす時だけ一辺が幅の正方形になる。
pub(super) fn segment(width: u32, line: Segment, project: bool) -> Vec<Rect<i32>> {
    let lw = i64::from(width);
    let mut a = Point { x: i64::from(line.from.x), y: i64::from(line.from.y) };
    let mut b = Point { x: i64::from(line.to.x), y: i64::from(line.to.y) };
    // 常に上から下へ描く。
    if b.y < a.y || (b.y == a.y && b.x < a.x) {
        core::mem::swap(&mut a, &mut b);
    }
    let (dx, dy) = (b.x.saturating_sub(a.x), b.y.saturating_sub(a.y));
    let (before, after) = if project { (lw >> 1, lw.saturating_add(1) >> 1) } else { (0, 0) };
    if dy == 0 || dx == 0 {
        let (left, top, across, down) = if dy == 0 {
            let left = a.x.saturating_sub(before);
            (left, a.y.saturating_sub(lw >> 1), b.x.saturating_sub(left).saturating_add(after), lw)
        } else {
            let top = a.y.saturating_sub(before);
            (a.x.saturating_sub(lw >> 1), top, lw, b.y.saturating_sub(top).saturating_add(after))
        };
        return if across > 0 && down > 0 { vec![sized(Point { x: left, y: top }, (across, down))] } else { Vec::new() };
    }
    slanted(lw, [a, b], project)
}

/// 斜めの線分 (`a` が上) の画素。
fn slanted(lw: i64, [a, b]: [Point<i64>; 2], project: bool) -> Vec<Rect<i32>> {
    let (dx, dy) = (b.x.saturating_sub(a.x), b.y.saturating_sub(a.y));
    let (across, down) = (float(dx), float(dy));
    let half = float(lw) / 2.0;
    let length = libm::hypot(across, down);
    let r = half / length;
    let slope = Slope { dx, dy };
    let normal = Slope { dx: dy.saturating_neg(), dy: dx };
    // 上の辺の、行が整数になる所。
    let (xa, ya) = (r * down, -r * across);
    let (off_x, off_y) = if project { (-ya, xa) } else { (0.0, 0.0) };
    let k = half * length;
    let (right_y, right) = edge(Through { y: ya - off_y, k }, slope, a, false);
    let (left_y, left) = edge(Through { y: -ya - off_y, k: -k }, slope, a, true);
    // 端の辺。
    let (xa, ya) = if dx > 0 { (xa, ya) } else { (-xa, -ya) };
    let (x, y) = (xa - off_x, ya - off_y);
    let turned = if project { x * across + y * down } else { 0.0 };
    let (top_y, top) = edge(Through { y, k: turned }, normal, a, dx > 0);
    let (x, y) = if project { (xa + off_x, ya + off_y) } else { (xa, ya) };
    let turned = if project { x * across + y * down } else { 0.0 };
    let (bottom_y, bottom) = edge(Through { y, k: turned }, normal, b, dx < 0);
    let end = ceiling(if project { -ya + off_y } else { -ya }).saturating_add(b.y);
    let tall = |edge: Edge, height: i64| Edge { height, ..edge };
    let (lefts, rights) = if dx < 0 {
        ([tall(left, bottom_y.saturating_sub(left_y)), tall(bottom, end.saturating_sub(bottom_y))], [tall(top, right_y.saturating_sub(top_y)), tall(right, end.saturating_sub(right_y))])
    } else {
        ([tall(top, left_y.saturating_sub(top_y)), tall(left, end.saturating_sub(left_y))], [tall(right, bottom_y.saturating_sub(right_y)), tall(bottom, end.saturating_sub(bottom_y))])
    };
    filled(top_y, lefts, rights)
}

fn float(value: i64) -> f64 {
    f64::from(i32::clamped(value))
}

/// 継ぎ目が直角の実線で描く長方形の輪郭を、塗る長方形の並びにする。大きさが無い長方形は長さ 0 の線分なので含まない。
pub(super) fn outline(width: u32, rect: Rect<i16>) -> Vec<Rect<i32>> {
    let lw = i64::from(width);
    let (first, rest) = (lw >> 1, lw.saturating_sub(lw >> 1));
    let (x, y) = (i64::from(rect.left), i64::from(rect.top));
    let (across, down) = (i64::from(rect.right).saturating_sub(x), i64::from(rect.bottom).saturating_sub(y));
    // 座標は 16 bit に収める。
    let low = |value: i64| value.max(i64::from(i16::MIN));
    let high = |value: i64| value.min(i64::from(i16::MAX));
    let long = |value: i64| value.min(i64::from(u16::MAX));
    let filled = |left: i64, top: i64, across: i64, down: i64| sized(Point { x: left, y: top }, (across, down));
    if down < lw || across < first {
        let (left, wide) = if down == 0 { (x, across) } else { (low(x.saturating_sub(first)), long(across.saturating_add(lw))) };
        let (top, tall) = if across == 0 { (y, down) } else { (low(y.saturating_sub(first)), long(down.saturating_add(lw))) };
        return vec![filled(left, top, wide, tall)];
    }
    let (left, right) = (low(x.saturating_sub(first)), high(x.saturating_add(across).saturating_sub(first)));
    let (inner, between) = (high(y.saturating_add(rest)), down.saturating_sub(lw));
    let wide = long(across.saturating_add(lw));
    vec![
        filled(left, low(y.saturating_sub(first)), wide, lw),
        filled(left, inner, lw, between),
        filled(right, inner, lw, between),
        filled(left, high(y.saturating_add(down).saturating_sub(first)), wide, lw),
    ]
}
