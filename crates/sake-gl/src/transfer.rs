//! 画像の画素の値の変え方 (glPixelTransfer と glPixelMap、kikizake の opengl の transfer-*、Windows 実機)。

use crate::maps::Maps;
use crate::pixel::Transfer;

/// 値の変え方と表の組。
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    /// 変え方。
    pub transfer: &'a Transfer,
    /// 表。
    pub maps: &'a Maps,
}

impl Change<'_> {
    /// 色の番号かステンシルの値 `value` をずらして足した値。
    ///
    /// # 契約
    /// - 後: 2 の [`Transfer::index_shift`] 乗 (-64 から 64 乗まで) を掛けて [`Transfer::index_offset`] を足した値 @test(indexes_are_shifted_and_looked_up)
    #[must_use]
    pub fn shifted(&self, value: f64) -> f64 {
        libm::scalbn(value, self.transfer.index_shift.clamp(-64, 64)) + f64::from(self.transfer.index_offset)
    }

    /// 色の番号 `value` を、ずらして表を引いた番号。
    ///
    /// # 契約
    /// - 後: GL_MAP_COLOR が立っていれば番号の表の値 @test(indexes_are_shifted_and_looked_up)
    #[must_use]
    pub fn index(&self, value: f64) -> f64 {
        let value = self.shifted(value);
        if self.transfer.map_color { self.maps.index(false, value) } else { value }
    }

    /// ステンシルの値 `value` を、ずらして表を引いた値。
    ///
    /// # 契約
    /// - 後: GL_MAP_STENCIL が立っていればステンシルの表の値 @test(indexes_are_shifted_and_looked_up)
    #[must_use]
    pub fn stencil(&self, value: f64) -> f64 {
        let value = self.shifted(value);
        if self.transfer.map_stencil { self.maps.index(true, value) } else { value }
    }

    /// 色の番号 `value` の色 (番号の画像を色の面へ、番号の面から色を読むとき)。
    ///
    /// # 契約
    /// - 後: ずらした番号の、番号から成分への表の値 @test(indexes_are_shifted_and_looked_up)
    ///
    /// 篩型で絞らない: どの番号でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, f64) -> [f32; 4])]
    pub fn color_of_index(&self, value: f64) -> [f32; 4] {
        self.maps.color(self.shifted(value))
    }

    /// 色 `color` を変えた色。
    ///
    /// # 契約
    /// - 後: 成分ごとに倍率を掛けて足し、0 から 1 にし、GL_MAP_COLOR が立っていれば成分の表を引いた値 @test(colors_are_scaled_and_looked_up)
    ///
    /// 篩型で絞らない: どの色でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, [f64; 4]) -> [f64; 4])]
    pub fn color(&self, color: [f64; 4]) -> [f64; 4] {
        let ([red, green, blue, alpha], [by_red, by_green, by_blue, by_alpha]) = (color, self.transfer.color);
        let changed = [(red, by_red), (green, by_green), (blue, by_blue), (alpha, by_alpha)].map(|(value, by)| (value * f64::from(by.scale) + f64::from(by.bias)).clamp(0.0, 1.0));
        if self.transfer.map_color { self.maps.levels(changed) } else { changed }
    }
}

#[cfg(test)]
mod tests {
    use super::Change;
    use crate::maps::{MapName, Maps};
    use crate::pixel::{ScaleBias, Transfer};

    #[test]
    fn indexes_are_shifted_and_looked_up() {
        let mut maps = Maps::default();
        maps.set(MapName::IndexToIndex, &[1.0f32, 5.0]);
        maps.set(MapName::StencilToStencil, &[2.0f32, 6.0]);
        maps.set(MapName::IndexToBlue, &[0.0f32, 0.5]);
        let mut transfer = Transfer { index_shift: -1, index_offset: 3, ..Transfer::START };
        assert_eq!((Change { transfer: &transfer, maps: &maps }.index(5.0), Change { transfer: &transfer, maps: &maps }.stencil(4.0)), (5.5, 5.0));
        transfer.map_color = true;
        transfer.map_stencil = true;
        let change = Change { transfer: &transfer, maps: &maps };
        assert_eq!((change.index(5.0), change.stencil(6.0), change.color_of_index(4.0)), (5.0, 2.0, [0.0, 0.0, 0.5, 0.0]));
    }

    #[test]
    fn colors_are_scaled_and_looked_up() {
        let mut maps = Maps::default();
        maps.set(MapName::GreenToGreen, &[0.25f32, 0.75]);
        let mut transfer = Transfer::START;
        transfer.color[0] = ScaleBias { scale: 2.0, bias: -0.5 };
        assert_eq!(Change { transfer: &transfer, maps: &maps }.color([0.5, 0.5, 2.0, -1.0]), [0.5, 0.5, 1.0, 0.0]);
        transfer.map_color = true;
        assert_eq!(Change { transfer: &transfer, maps: &maps }.color([0.5; 4]), [0.0, 0.75, 0.0, 0.0]);
    }
}
