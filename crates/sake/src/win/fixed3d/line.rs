//! 線が光らせる画素 (D3D9.DRAW.LINES・LINEEND・POINTSLINES)。
//!
//! 描画装置の計算の順のままの単精度: 画素の菱形の中にある端を、画素の中心から 1/256 画素だけ外へ (始まりは手前へ、終わりは先へ) 動かし、線が
//! 画素の中心の列か行を横切る所が中心から半画素の内なら光らせる。

use std::ops::Range;

use super::cover::places;
use crate::win::geom::Point;

/// 列を横切る所の上の端 (半画素の次の単精度の数)。
const OVER: f32 = 0.500_000_06;
/// 端を動かす量。
const NUDGE: f32 = 1.0 / 256.0;

/// 光らせる画素を決める線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    /// 始まり (画素の中心を 0.5 とする)。
    start: [f32; 2],
    /// 始まりから終わりまでの差。
    run: [f32; 2],
    /// 横に長いか。
    wide: bool,
}

/// 位置 `at` を菱形の中に持ちうる画素の中心。
///
/// # 契約
/// - 後: 切り上げた整数から 0.5 を引いた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
fn owner(at: f32) -> f32 {
    at.ceil() - 0.5
}

/// 点 `at` が、`center` を中心とする画素の菱形の中か。`wide` は横に長い線か。
///
/// # 契約
/// - 後: 下の半分は縁も、縦に長い線なら右の角も中 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _], bool) -> bool)]
fn in_diamond([x, y]: [f32; 2], [cx, cy]: [f32; 2], wide: bool) -> bool {
    let far = (x - cx).abs() + (y - cy).abs();
    if y > cy || (y == cy && !wide && x > cx) { far <= 0.5 } else { far < 0.5 }
}

/// 菱形の中の端 `at` を、画素の中心 `center` から外へ動かす量。`run` は線の差。
///
/// # 契約
/// - 後: 長い向きに 1/256 画素だけ中心を越え、短い向きは線に沿う量 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _], [f32; _], bool) -> [f32; _])]
fn nudge([x, y]: [f32; 2], [cx, cy]: [f32; 2], [dx, dy]: [f32; 2], wide: bool) -> [f32; 2] {
    let past = |run: f32| if run > 0.0 { NUDGE } else { -NUDGE };
    if wide {
        let u = (x - cx) + past(dx);
        [u, (dy / dx) * u]
    } else {
        let v = (y - cy) + past(dy);
        [(dx / dy) * v, v]
    }
}

impl Line {
    /// 端 `from` から `to` への線。
    ///
    /// # 契約
    /// - 拒む: 両端が一つの画素の菱形の中で、何も光らせなければ `None`
    /// - 後: 端を動かした線 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Point<i32>, Point<i32>) -> Option<Self>)]
    pub(super) fn new(from: Point<i32>, to: Point<i32>) -> Option<Self> {
        let [[x0, y0], [x1, y1]] = [from, to].map(|end| places(end).map(|at| at + 0.5));
        if [x0, y0] == [x1, y1] {
            return None;
        }
        let wide = (x0 - x1).abs() >= (y0 - y1).abs();
        let (first, last) = ([owner(x0), owner(y0)], [owner(x1), owner(y1)]);
        let (starts, ends) = (in_diamond([x0, y0], first, wide), in_diamond([x1, y1], last, wide));
        if starts && ends && first == last {
            return None;
        }
        let ([mut x, mut y], [mut dx, mut dy]) = ([x0, y0], [x1 - x0, y1 - y0]);
        if starts {
            let [u, v] = nudge([x0, y0], first, [dx, dy], wide);
            (x, y, dx, dy) = (x0 - u, y0 - v, dx + u, dy + v);
        }
        if ends {
            let [u, v] = nudge([x + dx, y + dy], last, [dx, dy], wide);
            (dx, dy) = (dx - u, dy - v);
        }
        Some(Line { start: [x, y], run: [dx, dy], wide })
    }

    /// 画素 (`x`, `y`) を光らせるか。
    ///
    /// # 契約
    /// - 後: 線が中心の列か行を、中心から半画素の内で横切れば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどれでも
    #[flux_rs::spec(fn(&Self, u16, u16) -> bool)]
    pub(super) fn lights(&self, x: u16, y: u16) -> bool {
        let ([left, top], [dx, dy]) = (self.start, self.run);
        let (across, down) = (left - (f32::from(x) + 0.5), top - (f32::from(y) + 0.5));
        let crosses = |at: f32, slope: f32, off: f32, most: f32| {
            let off = at * slope + off;
            (0.0..=1.0).contains(&at) && off > -0.5 && off < most
        };
        let over = if self.wide { 0.5 } else { OVER };
        crosses(across * (-1.0 / dx), dy, down, OVER) || crosses(down * (-1.0 / dy), dx, across, over)
    }

    /// 掛かりうる画素の、横は `width`、縦は `height` の中の範囲。
    ///
    /// # 契約
    /// - 後: 光らせる画素を全て含む範囲 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, u16, u16) -> [Range<u16>; _])]
    pub(super) fn reach(&self, width: u16, height: u16) -> [Range<u16>; 2] {
        let ([left, top], [dx, dy]) = (self.start, self.run);
        let along = |from: f32, run: f32, len: u16| {
            let edge = |at: f32| {
                let [low, high, ..] = crate::win::single::trunc_i32(at).clamp(0, i32::from(len)).to_le_bytes();
                u16::from_le_bytes([low, high])
            };
            edge(from.min(from + run) - 2.0)..edge(from.max(from + run) + 2.0)
        };
        [along(left, dx, width), along(top, dy, height)]
    }
}
