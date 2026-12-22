//! 三角形と点が覆う画素。
//!
//! 節: D3D9.RASTER.TOPLEFT (頂点を 1/256 画素へ、半分は偶数へ丸め、画素の中心が内にあるか、上の辺か左の辺の上にあれば覆う)、
//! D3D9.DRAW.POINTS・POINTSIZE・POINTCULL。

use std::ops::Range;

use super::vertex::PointSize;
use crate::win::division::{ceil_div, floor_div};
use crate::win::geom::Point;
use crate::win::single::trunc_i32;

/// 1 画素の分け方。
const GRID: i64 = 256;

/// 位置 `place` に最も近い 1/256 画素の位置。
///
/// # 契約
/// - 後: 半分は偶数へ丸めた位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn([f32; _]) -> Point<i32>)]
pub(super) fn snap([x, y]: [f32; 2]) -> Point<i32> {
    let along = |at: f32| trunc_i32((at * 256.0).round_ties_even());
    Point { x: along(x), y: along(y) }
}

/// 1/256 画素の位置 `at` の、画素の単位の位置。
///
/// # 契約
/// - 前: 位置は 2^24 より小さい @caller
/// - 後: 256 で割った値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (割るだけ)
#[flux_rs::spec(fn(Point<i32>) -> [f32; _])]
pub(super) fn places(at: Point<i32>) -> [f32; 2] {
    [at.x, at.y].map(|at| crate::win::single::narrow(f64::from(at)) / 256.0)
}

/// 向きを揃えた三角形: 面の上で時計回り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Cover {
    /// 頂点の横と縦。
    corners: [[i64; 2]; 3],
}

/// 点 (`x`, `y`) の、辺 `a` から `b` での値 (右側が正)。
///
/// # 契約
/// - 後: 辺と点の外積 @test(neighbours_share_every_pixel)
///
/// 篩型で絞らない: 位置は描く先の中へ切ってある
#[flux_rs::spec(fn([i64; _], [i64; _], [i64; _]) -> i64)]
const fn side([ax, ay]: [i64; 2], [bx, by]: [i64; 2], [x, y]: [i64; 2]) -> i64 {
    let across = bx.saturating_sub(ax).saturating_mul(y.saturating_sub(ay));
    across.saturating_sub(by.saturating_sub(ay).saturating_mul(x.saturating_sub(ax)))
}

impl Cover {
    /// 頂点 `corners` の三角形。
    ///
    /// # 契約
    /// - 拒む: 面積が無ければ `None`
    /// - 後: 時計回りに並べ直した三角形 @test(neighbours_share_every_pixel)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn([Point<i32>; _]) -> Option<Self>)]
    pub(super) fn new(corners: [Point<i32>; 3]) -> Option<Self> {
        let [a, b, c] = corners.map(|corner| [i64::from(corner.x), i64::from(corner.y)]);
        match side(a, b, c) {
            0 => None,
            1.. => Some(Cover { corners: [a, b, c] }),
            _ => Some(Cover { corners: [a, c, b] }),
        }
    }

    /// 掛かりうる行の、`rows` の中の部分。
    ///
    /// # 契約
    /// - 後: 一番上の頂点から一番下の頂点までの行 @test(neighbours_share_every_pixel)
    ///
    /// 篩型で絞らない: 行はどの値でも (中へ寄せる)
    #[flux_rs::spec(fn(&Self, Range<u16>) -> Range<u16>)]
    pub(super) fn rows(&self, rows: Range<u16>) -> Range<u16> {
        let ys = self.corners.map(|[_, y]| y);
        let (top, bottom) = ys.iter().fold((i64::MAX, i64::MIN), |(top, bottom), y| (top.min(*y), bottom.max(*y)));
        within(ceil_div(top, GRID)..floor_div(bottom, GRID).saturating_add(1), rows)
    }

    /// 行 `row` の覆う画素の、`columns` の中の部分。
    ///
    /// # 契約
    /// - 後: 中心が内か、上の辺か左の辺の上にある画素 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(neighbours_share_every_pixel)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&Self, u16, Range<u16>) -> Range<u16>)]
    pub(super) fn span(&self, row: u16, columns: Range<u16>) -> Range<u16> {
        let y = i64::from(row).saturating_mul(GRID);
        let (mut start, mut end) = (0, i64::from(u16::MAX));
        let [a, b, c] = self.corners;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let ([fx, fy], [tx, ty]) = (from, to);
            let owned = ty < fy || (ty == fy && tx > fx);
            // 右へ 1 画素で値は step だけ変わる。値が least 以上の画素を覆う。
            let least = i64::from(!owned);
            let need = least.saturating_sub(side(from, to, [0, y]));
            let step = fy.saturating_sub(ty).saturating_mul(GRID);
            if step > 0 {
                start = start.max(ceil_div(need, step));
            } else if step < 0 {
                end = end.min(floor_div(need, step).saturating_add(1));
            } else if need > 0 {
                end = 0;
            }
        }
        within(start..end, columns)
    }
}

/// 範囲 `range` の `limit` の中の部分。
///
/// # 契約
/// - 後: 重なり。無ければ空 @test(neighbours_share_every_pixel)
///
/// 篩型で絞らない: 端はどの値でも (中へ寄せる)
#[flux_rs::spec(fn(Range<i64>, Range<u16>) -> Range<u16>)]
fn within(range: Range<i64>, limit: Range<u16>) -> Range<u16> {
    let clamp = |at: i64| {
        let [low, high, ..] = at.clamp(i64::from(limit.start), i64::from(limit.end.max(limit.start))).to_le_bytes();
        u16::from_le_bytes([low, high])
    };
    let start = clamp(range.start);
    start..clamp(range.end).max(start)
}

/// 位置 `at` の、大きさ `size` の点が、範囲 `limit` の中で光らせる画素。
///
/// # 契約
/// - 後: 点が範囲の外なら空。他は、大きさの半分だけ手前から先まで (端は最も近い 1/256 画素。手前の端は含む) の番号 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも
#[flux_rs::spec(fn(f32, PointSize, Range<u16>) -> Range<u16>)]
pub(super) fn point(at: f32, size: PointSize, limit: Range<u16>) -> Range<u16> {
    if at + size.raw < f32::from(limit.start) || at - size.raw >= f32::from(limit.end) {
        return 0..0;
    }
    let half = size.drawn / 2.0;
    let Point { x: start, y: end } = snap([at - half, at + half]);
    within(ceil_div(i64::from(start), GRID)..ceil_div(i64::from(end), GRID), limit)
}

#[cfg(test)]
mod tests {
    use super::Cover;
    use crate::win::geom::Point;

    /// 四角形を、中か辺の上のどの点から四つの三角形に分けても、四角形の中の画素を一度ずつ覆う。
    #[test]
    fn neighbours_share_every_pixel() {
        let [left, top, right, bottom] = [-128, -128, 1408, 1408];
        for (x, y) in (-128..=1408).step_by(64).flat_map(|y| (-128..=1408).step_by(64).map(move |x| (x, y))) {
            let hub = Point { x, y };
            let rim = [(left, top), (right, top), (right, bottom), (left, bottom), (left, top)].map(|(x, y)| Point { x, y });
            let fan: Vec<Cover> = rim.array_windows::<2>().filter_map(|[a, b]| Cover::new([hub, *a, *b])).collect();
            for row in 0..6 {
                let covered: usize = fan.iter().filter(|cover| cover.rows(0..6).contains(&row)).map(|cover| cover.span(row, 0..6).len()).sum();
                assert_eq!(covered, 6, "({x}, {y}) の行 {row}");
                for column in 0..6 {
                    assert!(fan.iter().any(|cover| cover.rows(0..6).contains(&row) && cover.span(row, 0..6).contains(&column)), "({x}, {y}) の ({column}, {row})");
                }
            }
        }
    }
}
