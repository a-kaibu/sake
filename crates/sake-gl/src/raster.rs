//! ラスタの位置 (glRasterPos と glBitmap の動かす、画像を描く所。kikizake の opengl の other-calls-*・bitmap-*、Windows 実機)。

use crate::enable::Cap;
use crate::state::Groups;

/// Windows が窓の座標に足して持つ数。足して引くので、小さい端数は丸まる。
const BIAS: f32 = 40960.0;

/// ラスタの位置と、そこでの色 (GL_CURRENT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raster {
    /// 使えるか (GL_CURRENT_RASTER_POSITION_VALID)。
    pub valid: bool,
    /// 窓の座標。
    pub window: [f64; 3],
    /// 単精度の窓の座標と切り取りの w (GL_CURRENT_RASTER_POSITION)。
    pub shown: [f32; 4],
    /// 色 (番号の形式では初めの値が番号)。
    pub color: [f32; 4],
    /// 目の座標の奥行き。
    pub eye: f32,
}

impl Raster {
    /// 初めの位置: 窓の左下。
    pub const START: Raster = Raster { valid: true, window: [0.0; 3], shown: [0.0, 0.0, 0.0, 1.0], color: [1.0; 4], eye: 0.0 };

    /// 位置を動かす (glBitmap)。
    ///
    /// # 契約
    /// - 後: 横と縦だけが `by` だけ動く。使えない位置は使えないまま @test(positions_move_in_single_precision)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの渡すどの数でも
    #[flux_rs::spec(fn(&mut Self, [f32; 2]))]
    pub fn advance(&mut self, [right, up]: [f32; 2]) {
        let [x, y, z] = self.window;
        self.window = [x + f64::from(right), y + f64::from(up), z];
        let [x, y, z, w] = self.shown;
        self.shown = [((x + BIAS) + right) - BIAS, ((y + BIAS) + up) - BIAS, z, w];
    }

    /// 色 `color` に、この位置の霧を掛けた色。
    ///
    /// # 契約
    /// - 後: 霧が切れていれば同じ色 @test(images_take_the_fog_of_the_position)
    ///
    /// 篩型で絞らない: どの色でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, &Groups, [f32; 4], bool) -> [f32; 4])]
    pub fn fogged(&self, groups: &Groups, color: [f32; 4], indexed: bool) -> [f32; 4] {
        if groups.enables.has(Cap::Fog) { groups.fog.over(color, groups.fog.factor(self.eye), indexed) } else { color }
    }
}

#[cfg(test)]
mod tests {
    use super::Raster;
    use crate::enable::Cap;
    use crate::format::Number;
    use crate::state::Groups;

    #[test]
    fn positions_move_in_single_precision() {
        let mut raster = Raster::START;
        raster.advance([1.5, 0.001]);
        assert_eq!((raster.window[0], raster.shown[0]), (1.5, 1.5));
        // 40960 の近くの単精度の数の間は 1/256。
        assert_eq!((raster.shown[1], raster.valid), (0.0, true));
    }

    #[test]
    fn images_take_the_fog_of_the_position() {
        let mut groups = Groups::new(Number::new(1).unwrap().format(), 1, 1);
        groups.fog.color = [1.0; 4];
        let raster = Raster { eye: -1000.0, ..Raster::START };
        assert_eq!(raster.fogged(&groups, [0.5; 4], false), [0.5; 4]);
        groups.enables.switch(Cap::Fog, true);
        assert_eq!(raster.fogged(&groups, [0.5; 4], false), [1.0, 1.0, 1.0, 0.5]);
    }
}
