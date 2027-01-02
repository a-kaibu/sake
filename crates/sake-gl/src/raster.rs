//! ラスタの位置 (glRasterPos と glBitmap の動かす、画像を描く所。kikizake の opengl の other-calls-*・bitmap-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::enable::Cap;
use crate::number::narrow;
use crate::shape::grid::Window;
use crate::shape::smooth::BIAS;
use crate::state::{FIRST_COORDS, Groups, UNITS, Viewport};

/// ラスタの位置と、そこでの色 (GL_CURRENT_BIT)。縦は面の上からの長さで持つので、面の高さが変わっても上からの所は同じ。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Raster {
    /// 使えるか (GL_CURRENT_RASTER_POSITION_VALID)。
    pub valid: bool,
    /// 左から、上から、奥行き。
    place: [f64; 3],
    /// 単精度の、左から、上から、奥行きと、切り取りの w。
    single: [f32; 4],
    /// 読める色 (番号の形式では初めの値が番号)。
    pub color: [f32; 4],
    /// 単位ごとのテクスチャの座標。
    pub coords: [[f32; 4]; UNITS],
    /// 目の座標の奥行き。
    pub eye: f32,
    /// 光の無い色の、成分の倍率を往復させる前の値。テクスチャを貼る画像はこの値に倍率を掛ける (往復した値に掛けると単位の下の桁がずれる)。
    pub given: Option<[f32; 4]>,
}

impl Raster {

    /// 高さ `height` の面の、窓の座標 `window` と切り取りの w `clip` の位置。色は白、テクスチャの座標は原点。
    ///
    /// # 契約
    /// - 後: 同じ高さで読めば同じ座標 @test(positions_keep_their_distance_from_the_top)
    #[must_use]
    pub fn at([x, y, z]: [f64; 3], clip: f32, height: u32) -> Raster {
        let down = f64::from(height) - y;
        Raster { valid: true, place: [x, down, z], single: [narrow(x), narrow(down), narrow(z), clip], color: [1.0; 4], coords: [FIRST_COORDS; UNITS], eye: 0.0, given: None }
    }

    /// 切り取りの座標 `clip` の点へ動かした位置。`viewport` は高さ `height` の面の窓。
    ///
    /// # 契約
    /// - 後: 使える位置。描く座標は倍精度で計算した窓の座標、読める座標は滑らかな形の座標から数を引いて縦を 1/256 だけ下げたもの @test(positions_come_from_the_clip_coordinates)
    #[must_use]
    pub(crate) fn moved(&self, clip: [f32; 4], viewport: &Viewport, height: u32) -> Raster {
        let window = Window::new(viewport, height);
        let ([x, y], [_, _, z], [_, _, _, w]) = (window.place(clip), Window::divide(clip), clip);
        let (depth, seen) = (window.depth(z), window.biased(clip));
        Raster { valid: true, place: [x, f64::from(height) - y, f64::from(depth)], single: [seen.x - BIAS, (seen.y - BIAS) + 1.0 / 256.0, depth, w], ..*self }
    }

    /// 高さ `height` の面での、窓の座標。
    ///
    /// # 契約
    /// - 後: 縦は面の下からの長さ @test(positions_keep_their_distance_from_the_top)
    #[must_use]
    pub fn window(&self, height: u32) -> [f64; 3] {
        let [x, down, z] = self.place;
        [x, f64::from(height) - down, z]
    }

    /// 高さ `height` の面での、単精度の窓の座標と切り取りの w (GL_CURRENT_RASTER_POSITION)。
    ///
    /// # 契約
    /// - 後: 縦は面の下からの長さ @test(positions_keep_their_distance_from_the_top)
    #[must_use]
    pub fn shown(&self, height: u32) -> [f32; 4] {
        let [x, down, z, w] = self.single;
        [x, narrow(f64::from(height)) - down, z, w]
    }

    /// 高さ `height` の面での、フィードバックに書く窓の座標と切り取りの w。縦は [`Raster::shown`] の下げる前の値。
    ///
    /// # 契約
    /// - 後: [`Raster::shown`] より縦だけが 1/256 高い @test(positions_keep_their_distance_from_the_top)
    #[must_use]
    pub(crate) fn fed(&self, height: u32) -> [f32; 4] {
        let [x, y, z, w] = self.shown(height);
        [x, y + 1.0 / 256.0, z, w]
    }

    /// 位置を、高さ `height` の面の一番下へ下ろす (wglMakeCurrent)。
    ///
    /// # 契約
    /// - 後: 縦だけが、面の下から 0 になる @test(positions_keep_their_distance_from_the_top)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn lower(&mut self, height: u32) {
        let down = f64::from(height);
        let [x, _, z] = self.place;
        self.place = [x, down, z];
        let [x, _, z, w] = self.single;
        self.single = [x, narrow(down), z, w];
    }

    /// 位置を動かす (glBitmap)。
    ///
    /// # 契約
    /// - 後: 横と縦だけが `by` だけ動く。使えない位置は使えないまま @test(positions_move_in_single_precision)
    #[flux_rs::spec(fn(&mut Self, [f32; 2]))]
    pub fn advance(&mut self, [right, up]: [f32; 2]) {
        let [x, down, z] = self.place;
        self.place = [x + f64::from(right), down - f64::from(up), z];
        let [x, down, z, w] = self.single;
        self.single = [((x + BIAS) + right) - BIAS, ((down + BIAS) - up) - BIAS, z, w];
    }

    /// テクスチャを貼る画像の色。
    ///
    /// # 契約
    /// - 後: 往復させる前の値があればその値、無ければ読める色 @test(sake::guests gldecal::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn worn_color(&self) -> [f32; 4] {
        self.given.absent(Absent::Unset, self.color)
    }

    /// 色 `color` に、この位置の霧を掛けた色。
    ///
    /// # 契約
    /// - 後: 霧が切れていれば同じ色 @test(images_take_the_fog_of_the_position)
    #[must_use]
    pub(crate) fn fogged(&self, groups: &Groups, color: [f32; 4], indexed: bool) -> [f32; 4] {
        if groups.enables.has(Cap::Fog) { groups.fog.over(color, groups.fog.factor(self.eye), indexed) } else { color }
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Size;
    use super::Raster;
    use crate::enable::Cap;
    use crate::format::Number;
    use crate::state::{Area, Groups, Viewport};

    #[test]
    fn positions_come_from_the_clip_coordinates() {
        let viewport = Viewport { area: Area { x: 0, y: 0, width: 4, height: 4 }, depth: [0.0, 1.0] };
        let raster = Raster { valid: false, ..Raster::at([0.0; 3], 1.0, 8) }.moved([1.0, 0.0, 0.0, 2.0], &viewport, 8);
        assert_eq!((raster.valid, raster.window(8)), (true, [3.0, 2.0, 0.5]));
        assert_eq!(raster.shown(8), [3.0, 2.0 - 1.0 / 256.0, 0.5, 2.0]);
    }

    #[test]
    fn positions_move_in_single_precision() {
        let mut raster = Raster::at([0.0; 3], 1.0, 4);
        raster.advance([1.5, 0.001]);
        // 40960 の近くの単精度の数の間は 1/256。
        assert_eq!((raster.window(4)[0], raster.shown(4), raster.valid), (1.5, [1.5, 0.0, 0.0, 1.0], true));
    }

    #[test]
    fn positions_keep_their_distance_from_the_top() {
        let mut raster = Raster::at([1.0, 2.5, 0.5], 3.0, 4);
        assert_eq!((raster.window(4), raster.shown(4)), ([1.0, 2.5, 0.5], [1.0, 2.5, 0.5, 3.0]));
        assert_eq!(raster.fed(4), [1.0, 2.5 + 1.0 / 256.0, 0.5, 3.0]);
        assert_eq!((raster.window(6), raster.shown(1)), ([1.0, 4.5, 0.5], [1.0, -0.5, 0.5, 3.0]));
        raster.lower(5);
        assert_eq!((raster.window(5), raster.shown(7)), ([1.0, 0.0, 0.5], [1.0, 2.0, 0.5, 3.0]));
    }

    #[test]
    fn images_take_the_fog_of_the_position() {
        let mut groups = Groups::new(Number::new(1).unwrap().format(), Size { width: 1, height: 1 });
        groups.fog.color = [1.0; 4];
        let raster = Raster { eye: -1000.0, ..Raster::at([0.0; 3], 1.0, 1) };
        assert_eq!(raster.fogged(&groups, [0.5; 4], false), [0.5; 4]);
        groups.enables.switch(Cap::Fog, true);
        assert_eq!(raster.fogged(&groups, [0.5; 4], false), [1.0, 1.0, 1.0, 0.5]);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use super::Raster;

    proptest! {
        /// 右と上へ動かした分だけ、左からは増え、上からは減る。
        #[test]
        fn positions_move_by_the_given_steps(x in -500i16..500, y in -500i16..500, right in -500i16..500, up in -500i16..500) {
            let mut raster = Raster::at([f64::from(x), f64::from(y), 0.0], 1.0, 8);
            let [left, down, depth] = raster.place;
            raster.advance([f32::from(right), f32::from(up)]);
            prop_assert_eq!(raster.place, [left + f64::from(right), down - f64::from(up), depth]);
        }
    }
}
