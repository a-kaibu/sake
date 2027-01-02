//! 光も霧も混ぜも無い頂点の変換: ワールド・ビュー・射影の行列と、視野。
//!
//! 節: D3D9.DRAW.XYZ。CI の Windows の描画装置 (guest/d3d9xyz.golden): 行列は左から先に掛けて一つにし、位置は単精度で行列を通して、
//! 同次座標の逆数を掛けて視野に置く (中央に足す値は無い)。

use super::texgen::{Matrix, product, through};
use super::vertex::View;

/// 頂点を画面に置く変換。
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// ワールド・ビュー・射影の積。
    whole: Matrix,
    /// 視野。
    view: View,
}

/// 画面に置いた位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// 画面の横と縦。
    pub screen: [f32; 2],
    /// 同次座標の逆数。
    pub rhw: f32,
}

impl Camera {
    /// ワールドの行列 `world`、ビューの行列 `seen`、射影の行列 `projection` で、視野 `view` に置く変換。
    ///
    /// # 契約
    /// - 後: 左から先に掛けた積 @test(identity_places_clip_space_in_the_view) @test(sake::guests d3d9xyz::the_default_host_matches_windows)
    #[must_use]
    pub fn new([world, seen, projection]: [Matrix; 3], view: View) -> Self {
        Camera { whole: product(&product(&world, &seen), &projection), view }
    }

    /// 位置 `place` の頂点を置いた所。
    ///
    /// # 契約
    /// - 拒む: 同次座標が正の有限の数でないか、奥行きが手前と奥の面の外なら `None`
    /// - 後: 画面の位置と、同次座標の逆数 @test(identity_places_clip_space_in_the_view) @test(depths_outside_the_planes_are_refused)
    #[must_use]
    pub fn place(&self, [x, y, z]: [f32; 3]) -> Option<Placed> {
        let clip = through([x, y, z, 1.0], &self.whole);
        let [_, _, depth, w] = clip;
        if !(w > 0.0 && w.is_finite() && depth >= 0.0 && depth <= w) {
            return None;
        }
        let rhw = 1.0 / w;
        Some(Placed { screen: self.view.screen(clip, rhw, 0.0), rhw })
    }
}

#[cfg(test)]
mod tests;
