//! 入力を限りなく広げるエフェクト (Tile、Border) の画素。式は Windows 実機の画素 (guest/d2dtile.golden) の全てに合う。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::image::{Area, Image};

#[cfg(test)]
mod tests;

/// 画の外の引き方 (D2D1_BORDER_EDGE_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edge {
    /// 端の画素。
    Clamp,
    /// 繰り返す。
    Wrap,
    /// 折り返して繰り返す。
    Mirror,
}

/// 入力の広げ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Spread {
    /// 入力の座標の左、上、右、下の長方形を繰り返し並べる。入力の外は透けた黒。
    Tile([i32; 4]),
    /// 横と縦の引き方で、入力の外を埋める。
    Border([Edge; 2]),
}

/// 広げた画を描く所。
#[derive(Clone, Copy, Debug)]
pub struct Window {
    /// 入力の画素 (0, 0) が重なる描画先の画素。
    pub origin: [i32; 2],
    /// 描く描画先の範囲。
    pub area: Area,
}

/// 長さ `len` の列の、`at` 番 (列の外も) が引く番号。
fn edged(edge: Edge, at: i32, len: i32) -> Option<i32> {
    match edge {
        Edge::Clamp => Some(at.clamp(0, len.checked_sub(1)?.max(0))),
        Edge::Wrap => at.checked_rem_euclid(len),
        Edge::Mirror => {
            let round = len.checked_mul(2)?;
            let held = at.checked_rem_euclid(round)?;
            if held < len { Some(held) } else { round.checked_sub(held)?.checked_sub(1) }
        }
    }
}

/// `low` から `high` の前までを繰り返すときの、`at` が引く座標。
fn tiled(at: i32, (low, high): (i32, i32)) -> Option<i32> {
    at.checked_sub(low)?.checked_rem_euclid(high.checked_sub(low)?)?.checked_add(low)
}

impl Spread {
    /// 入力の座標 `at` の画素が引く入力の画素。透けた黒になる座標は `None`。
    ///
    /// # 契約
    /// - 後: 答えは入力の中。Border は大きさのある入力のどの座標にも画素がある @test(sake_vector::effect::spread::tests::sources_stay_inside)
    #[must_use]
    pub fn source(self, at: Point<i32>, size: Point<u32>) -> Option<Point<u32>> {
        let (width, height) = (i32::try_from(size.x).ok()?, i32::try_from(size.y).ok()?);
        let (x, y) = match self {
            Spread::Tile([left, top, right, bottom]) => (tiled(at.x, (left, right))?, tiled(at.y, (top, bottom))?),
            Spread::Border([across, down]) => (edged(across, at.x, width)?, edged(down, at.y, height)?),
        };
        let held = Point { x: u32::try_from(x).ok()?, y: u32::try_from(y).ok()? };
        (held.x < size.x && held.y < size.y).then_some(held)
    }

    /// 入力 `image` を広げ、`window` の範囲の大きさに切った画。
    ///
    /// # 契約
    /// - 後: 画素ごとに [`Spread::source`] の画素 @test(sake_vector::effect::spread::tests::windows_read_the_sources) @test(sake::guests d2dtile::the_default_host_matches_windows)
    #[must_use]
    pub fn laid(self, image: &Image, Window { origin: [left, top], area }: Window) -> Option<Image> {
        let [width, height] = image.pixels();
        let size = Point { x: width, y: height };
        let [wide, high] = [area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top)];
        let mut made = Image::new([wide, high], image.format())?;
        for y in 0..high {
            let v = i32::try_from(area.top.saturating_add(y)).ok()?.checked_sub(top)?;
            for x in 0..wide {
                let u = i32::try_from(area.left.saturating_add(x)).ok()?.checked_sub(left)?;
                let pixel = self.source(Point { x: u, y: v }, size).and_then(|at| image.color(at));
                made.paint(Point { x, y }, pixel.absent(Absent::PastEnd, [0; 4]));
            }
        }
        Some(made)
    }
}
