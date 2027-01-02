//! 多角形の中の画素と、それを塗る要求 (`FillPoly`)。
//!
//! 画素 (x, y) は、行 y を通る辺の交点の左の端以上、右の端未満なら中 (Xorg の `miFillPolygon`)。辺は上の端の行を含み、
//! 下の端の行を含まない。

use sake_geom::{Depth, FillRule};
use sake_geom::{Point, Rect};

use super::id::ContextId;
use super::{Code, Fail, Server};
use crate::wire::Fields;

/// 横でない辺。`top` の行から `bottom` の行の前まで。
struct Edge {
    top: i64,
    bottom: i64,
    /// `top` の行の x。
    x: i64,
    across: i64,
    /// 下へ向かう辺は 1、上へ向かう辺は -1。
    turn: i32,
}

impl Edge {
    fn of(from: Point<i32>, to: Point<i32>) -> Option<Edge> {
        let (upper, lower, turn) = if from.y < to.y { (from, to, 1) } else { (to, from, -1) };
        (upper.y != lower.y).then(|| Edge { top: upper.y.into(), bottom: lower.y.into(), x: upper.x.into(), across: i64::from(lower.x).saturating_sub(upper.x.into()), turn })
    }

    /// 行 `y` の交点より右の、最初の画素の x (丁度の交点はその画素)。
    const fn crossing(&self, y: i64) -> i64 {
        let height = self.bottom.saturating_sub(self.top);
        let gone = self.across.saturating_mul(y.saturating_sub(self.top));
        // 切り上げ。
        self.x.saturating_add(gone.saturating_add(height.saturating_sub(1)).div_euclid(height))
    }
}

/// `points` を順に結んで閉じた多角形の中の画素を、行ごとの長方形にする。中は塗り方 `rule` で決める。
fn inside(points: &[Point<i32>], rule: FillRule) -> Vec<Rect<i32>> {
    let next = points.iter().skip(1).chain(points.first());
    let edges: Vec<Edge> = points.iter().zip(next).filter_map(|(&from, &to)| Edge::of(from, to)).collect();
    let (Some(first), Some(end)) = (edges.iter().map(|edge| edge.top).min(), edges.iter().map(|edge| edge.bottom).max()) else { return Vec::new() };
    let mut rects = Vec::new();
    for y in first..end {
        let mut crossings: Vec<(i64, i32)> = Vec::new();
        for edge in &edges {
            if edge.top <= y && y < edge.bottom {
                crossings.push((edge.crossing(y), edge.turn));
            }
        }
        crossings.sort_unstable();
        let mut depth = Depth::OUTSIDE;
        let mut left = 0;
        let mut within = false;
        for (x, turn) in crossings {
            depth = rule.crossed(depth, turn);
            let now = depth.is_inside();
            if now && !within {
                left = x;
            } else if !now && within && left < x {
                let (Ok(left), Ok(right), Ok(top)) = (i32::try_from(left), i32::try_from(x), i32::try_from(y)) else { continue };
                rects.push(Rect { left, top, right, bottom: top.saturating_add(1) });
            }
            within = now;
        }
    }
    rects
}

impl Server {
    pub(super) fn fill_polygon(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const FILL_POLY: u8 = 69;
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        let [shape, mode, _, _] = fields.array()?;
        // 形は Complex (0)・Nonconvex (1)・Convex (2)、座標の読み方は原点から (0) と前の点から (1)。
        if shape > 2 {
            return Err(Fail::Error(Code::Value, u32::from(shape)));
        }
        if mode > 1 {
            return Err(Fail::Error(Code::Value, u32::from(mode)));
        }
        let points = super::point::points(mode, super::point::Sum::Wraps, fields)?;
        let (target, context) = self.drawing(drawable, id)?;
        let areas = inside(&points, context.rule);
        self.paint(target, drawable, &context, &areas, FILL_POLY)
    }
}
