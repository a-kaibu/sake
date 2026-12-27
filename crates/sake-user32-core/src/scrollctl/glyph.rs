//! 矢印の三角 (DrawFrameControl の DFC_SCROLL)。一辺 5 から 17 の正方形ごとの位置を Windows 実機で測った
//! (guest/scrollctl.golden)。

use sake_geom::Rect;

/// 矢印の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toward {
    /// 上。
    Up,
    /// 下。
    Down,
    /// 左。
    Left,
    /// 右。
    Right,
}

/// 三角の形: 一辺の正方形の中の先か底の中心 `tip`・`base` と段の数。
#[derive(Clone, Copy)]
struct Triangle {
    /// 正方形の中の、長い向きに直角な軸の中心。
    center: i32,
    /// 正方形の中の、三角の始まりの行か列。
    start: i32,
    /// 段の数 (幅は 1、3、5、…)。
    steps: i32,
}

/// 一辺 5 から 17 の上・下・左・右の三角 (中心、始まり、段の数)。
const SHAPES: [[(i32, i32, i32); 4]; 13] = [
    [(2, 3, 1), (2, 2, 1), (2, 3, 1), (2, 2, 1)],
    [(2, 3, 1), (2, 2, 1), (2, 3, 1), (2, 2, 1)],
    [(3, 3, 1), (3, 3, 1), (3, 3, 1), (3, 3, 1)],
    [(4, 3, 2), (4, 3, 2), (3, 3, 1), (3, 4, 1)],
    [(4, 4, 2), (4, 3, 2), (4, 3, 2), (4, 3, 2)],
    [(4, 4, 2), (4, 4, 2), (4, 4, 2), (4, 4, 2)],
    [(5, 4, 2), (5, 5, 2), (5, 4, 2), (5, 5, 2)],
    [(5, 4, 3), (5, 4, 3), (5, 4, 3), (5, 5, 3)],
    [(6, 5, 3), (6, 5, 3), (6, 4, 3), (6, 5, 3)],
    [(6, 4, 3), (6, 7, 3), (6, 5, 3), (6, 6, 3)],
    [(7, 5, 3), (7, 7, 3), (7, 5, 3), (7, 7, 3)],
    [(7, 6, 4), (7, 6, 4), (7, 5, 4), (7, 6, 4)],
    [(8, 6, 4), (8, 7, 4), (8, 5, 4), (8, 7, 4)],
];

/// 一辺の一番小さいもの。
pub const LEAST_SIDE: i32 = 5;
/// 一辺の一番大きいもの。
pub const MOST_SIDE: i32 = 17;

/// 矢印の箱 `area` の中の三角の行 (上下) か列 (左右) の矩形。箱の短い辺を一辺にした正方形を中央に置く。一辺が 5 より短ければ空。
#[must_use]
pub fn runs(toward: Toward, area: Rect<i32>) -> Vec<Rect<i32>> {
    let width = area.right.saturating_sub(area.left);
    let height = area.bottom.saturating_sub(area.top);
    let side = width.min(height).min(MOST_SIDE);
    let Some(row) = usize::try_from(side.saturating_sub(LEAST_SIDE)).ok().and_then(|at| SHAPES.get(at)) else { return Vec::new() };
    let [up, down, left, right] = *row;
    let (center, start, steps) = match toward {
        Toward::Up => up,
        Toward::Down => down,
        Toward::Left => left,
        Toward::Right => right,
    };
    let triangle = Triangle { center, start, steps };
    let x = area.left.saturating_add(width.saturating_sub(side) / 2);
    let y = area.top.saturating_add(height.saturating_sub(side) / 2);
    (0..triangle.steps)
        .map(|step| {
            let half = match toward {
                Toward::Up | Toward::Left => step,
                Toward::Down | Toward::Right => triangle.steps.saturating_sub(1).saturating_sub(step),
            };
            let along = triangle.start.saturating_add(step);
            let (low, high) = (triangle.center.saturating_sub(half), triangle.center.saturating_add(half).saturating_add(1));
            match toward {
                Toward::Up | Toward::Down => Rect { left: x.saturating_add(low), top: y.saturating_add(along), right: x.saturating_add(high), bottom: y.saturating_add(along).saturating_add(1) },
                Toward::Left | Toward::Right => Rect { left: x.saturating_add(along), top: y.saturating_add(low), right: x.saturating_add(along).saturating_add(1), bottom: y.saturating_add(high) },
            }
        })
        .collect()
}
