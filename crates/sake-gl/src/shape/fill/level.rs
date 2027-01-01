//! 画素の中心の奥行きを平面から直に求める (ドライバーの塗り方)。

use super::{Post, Slant, Tilt};
use crate::number::{narrow, real};

/// 画素の中心の奥行きを、三角形の平面から直に求めるもの。
#[derive(Clone, Copy, Debug)]
pub(super) struct Level {
    /// 一つ目の角の位置。
    base: [f64; 2],
    /// 一つ目の角の奥行きと、ずれ。
    start: f64,
    /// 右と上へ 1/256 画素の変わり方。
    tilt: [f64; 2],
}

impl Level {
    /// 三角形 `posts` の、塗り方 `slant` のもの。
    pub(super) fn new(posts: [Post; 3], slant: Slant) -> Level {
        let [a, b, c] = posts.map(|post| [real(post.spot.x.0), real(post.spot.y.0), f64::from(post.depth)]);
        let ([x0, y0, z0], [x1, y1, z1], [x2, y2, z2]) = (a, b, c);
        let (bx, by, cx, cy) = (x1 - x0, y1 - y0, x2 - x0, y2 - y0);
        let area = bx * cy - cx * by;
        let tilt = [((z1 - z0) * cy - (z2 - z0) * by) / area, (bx * (z2 - z0) - cx * (z1 - z0)) / area];
        Level { base: [x0, y0], start: z0 + f64::from(slant.lift.of(Tilt::new(posts))), tilt }
    }

    /// 画素 (x, y) の中心の奥行き。
    pub(super) fn at(&self, x: u32, y: u32) -> f32 {
        let ([left, bottom], [across, up]) = (self.base, self.tilt);
        let (x, y) = (f64::from(x) * 256.0 + 128.0 - left, f64::from(y) * 256.0 + 128.0 - bottom);
        narrow(self.start + x * across + y * up)
    }
}
