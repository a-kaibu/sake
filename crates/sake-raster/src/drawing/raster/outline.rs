//! 三角形の辺と、覆う範囲。

use super::*;

/// 範囲 `range` と、`low` から `high` までの重なりの、並びの番号。
///
/// # 契約
/// - 前: 端は 65535 を超えない @caller
/// - 後: 両方にある番号の範囲。重ならなければ空 @test(sake::guests d3d9draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(std::ops::Range<i64>, u32, u32) -> std::ops::Range<usize>)]
pub(super) fn inside(range: std::ops::Range<i64>, low: u32, high: u32) -> std::ops::Range<usize> {
    host_range(range.start.max(i64::from(low))..range.end.min(i64::from(high)))
}

/// 面の中の範囲 `range` を並びの番号にしたもの。
///
/// # 契約
/// - 前: 面の幅と高さは 16 ビットなので、端は 65535 を超えない @caller
/// - 後: 0 より前を除いた同じ範囲。逆さなら空 @test(sake::guests d3d9draw::the_default_host_matches_windows)
pub(super) fn host_range(range: std::ops::Range<i64>) -> std::ops::Range<usize> {
    let [start, end] = [range.start, range.end].map(|at| {
        let [low, high, ..] = at.clamp(0, 65_535).to_le_bytes();
        usize::from(u16::from_le_bytes([low, high]))
    });
    start..end.max(start)
}

/// 三頂点の位置 `places` (1/[`GRID`] 画素) の間の、`len` 個の画素の中の番号。
///
/// # 契約
/// - 後: 一番小さい位置から一番大きい位置までの画素と、0 から `len` までの重なり @test(neighbours_share_every_pixel_exactly_once)
pub(super) fn reach(places: [i64; 3], len: i64) -> std::ops::Range<i64> {
    let least = places.iter().copied().min().absent(Absent::Empty, 0);
    let most = places.iter().copied().max().absent(Absent::Empty, 0);
    let start = ceil_div(least, GRID).clamp(0, len);
    start..floor_div(most, GRID).saturating_add(1).clamp(start, len)
}

/// 三角形の三頂点の位置 (画素の中心を整数とする 1/[`GRID`] 画素)。面の上で時計回り。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Outline(pub(crate) [[i64; 2]; 3]);

impl Outline {
    /// 縦の位置 `row` の行の、幅 `width` の面の中の覆う画素。
    ///
    /// # 契約
    /// - 後: 中心が三角形の内か、上の辺か左の辺の上にある画素の列の範囲 @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(neighbours_share_every_pixel_exactly_once)
    pub(crate) fn span(&self, row: i64, width: i64) -> std::ops::Range<i64> {
        let (mut start, mut end) = (0, width);
        let y = row.saturating_mul(GRID);
        let Outline([a, b, c]) = *self;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let ([from_x, from_y], [to_x, to_y]) = (from, to);
            let (run, rise) = (to_x.saturating_sub(from_x), to_y.saturating_sub(from_y));
            let owned = rise < 0 || (rise == 0 && run > 0);
            // 値は x について 1 画素ごとに -rise × GRID だけ変わる。覆うのは値が least 以上の画素。
            let least = i64::from(!owned);
            let need = least.saturating_sub(edge(from.into(), to.into(), Point { x: 0, y }));
            let step = rise.saturating_neg().saturating_mul(GRID);
            match step.cmp(&0) {
                std::cmp::Ordering::Greater => start = start.max(ceil_div(need, step)),
                std::cmp::Ordering::Less => end = end.min(floor_div(need, step).saturating_add(1)),
                std::cmp::Ordering::Equal if need > 0 => end = 0,
                std::cmp::Ordering::Equal => {}
            }
        }
        start..end.max(start)
    }

    /// 高さ `height` の面の中の、三角形の掛かりうる行。
    ///
    /// # 契約
    /// - 後: 一番上の頂点から一番下の頂点までの行と面の重なり
    pub(crate) fn rows(&self, height: i64) -> std::ops::Range<i64> {
        reach(self.0.map(|[_, y]| y), height)
    }

    /// 幅 `width` の面の中の、三角形の掛かりうる列。
    ///
    /// # 契約
    /// - 後: 一番左の頂点から一番右の頂点までの列と面の重なり ([`Outline::span`] はどの行でもこの中) @test(neighbours_share_every_pixel_exactly_once)
    pub(crate) fn columns(&self, width: i64) -> std::ops::Range<i64> {
        reach(self.0.map(|[x, _]| x), width)
    }
}

impl Piece {
    /// 頂点の位置。
    ///
    /// # 契約
    /// - 後: 時計回りの三頂点 @test(neighbours_share_every_pixel_exactly_once)
    pub(super) fn outline(&self) -> Outline {
        Outline(self.spots.map(|spot| spot.at))
    }

    /// 値 `values` の平面。
    ///
    /// # 契約
    /// - 後: 頂点の位置の [`Plane::new`] @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub(super) fn plane(&self, values: [f32; 3]) -> Plane {
        let [a, b, c] = self.spots.map(|spot| spot.at);
        // 面積の 2 倍は、1/GRID 画素の二乗の数。
        Plane::new(self.spots.map(|spot| spot.place), nearest_f32(edge(a.into(), b.into(), c.into())) / 65536.0, values)
    }

    /// 頂点の色の平面 (青・緑・赤・アルファ、1 が全て)。
    ///
    /// # 契約
    /// - 後: 四つの値ずつの平面 @test(sake::guests d3d9shade::the_default_host_matches_windows)
    pub(super) fn colors(&self) -> [Plane; 4] {
        let of = |pick: fn(Channels<f32>) -> f32| self.plane(self.spots.map(|spot| pick(spot.color)));
        [of(|[blue, _, _, _]| blue), of(|[_, green, _, _]| green), of(|[_, _, red, _]| red), of(|[_, _, _, alpha]| alpha)]
    }

    /// 大きさ `size` のテクスチャの、テクセルの単位の座標の平面 (横と縦)。
    ///
    /// # 契約
    /// - 後: 頂点の座標に `size` を掛けた値の平面 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub(super) fn coordinates(&self, [width, height]: [u16; 2]) -> [Plane; 2] {
        let across = self.spots.map(|Spot { uv: [u, _], .. }| u * f32::from(width));
        let down = self.spots.map(|Spot { uv: [_, v], .. }| v * f32::from(height));
        [self.plane(across), self.plane(down)]
    }
}
