//! 画像の画素の値の変え方 (glPixelTransfer と glPixelMap、kikizake の opengl の transfer-*、Windows 実機)。

use crate::light::Scales;
use crate::maps::Maps;
use crate::number::narrow;
use crate::pixel::{ScaleBias, Transfer};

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
    pub(crate) fn shifted(&self, value: f64) -> f64 {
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
    pub fn color_of_index(&self, value: f64) -> [f32; 4] {
        self.maps.color(self.shifted(value))
    }

    /// 色を変えるか。
    ///
    /// # 契約
    /// - 後: 表を引くか、倍率か足す数が初めの値でない @test(colors_are_scaled_and_looked_up)
    #[must_use]
    pub(crate) fn recolors(&self) -> bool {
        self.transfer.map_color || self.transfer.color != [ScaleBias::NONE; 4]
    }

    /// テクスチャの色 `color` を、面の成分の倍率 `scales` を掛けた数で変えた色。
    ///
    /// # 契約
    /// - 後: 倍率を掛けてから変え、逆数を掛けて戻した値。成分の表を引くなら、引いた値をもう一度往復する @test(texels_are_changed_in_the_channels_scale) @test(sake::guests gltexread::the_default_host_matches_windows)
    #[must_use]
    pub fn texel(&self, color: [f32; 4], scales: Scales) -> [f32; 4] {
        let ([red, green, blue, alpha], [by_red, by_green, by_blue, by_alpha], [wide_red, wide_green, wide_blue, wide_alpha]) = (color, self.transfer.color, scales.get());
        let changed = [(red, by_red, wide_red), (green, by_green, wide_green), (blue, by_blue, wide_blue), (alpha, by_alpha, wide_alpha)]
            .map(|(value, by, wide)| ((value * wide) * by.scale + by.bias * wide).clamp(0.0, wide) * wide.recip());
        if self.transfer.map_color { scales.round_trip(self.maps.levels(changed.map(f64::from)).map(narrow)) } else { changed }
    }

    /// 色 `color` を変えた色。
    ///
    /// # 契約
    /// - 後: 成分ごとに倍率を掛けて足し、0 から 1 にし、GL_MAP_COLOR が立っていれば成分の表を引いた値 @test(colors_are_scaled_and_looked_up)
    ///
    /// 篩型で絞らない: どの色でも
    #[must_use]
    pub fn color(&self, color: [f64; 4]) -> [f64; 4] {
        let ([red, green, blue, alpha], [by_red, by_green, by_blue, by_alpha]) = (color, self.transfer.color);
        let changed = [(red, by_red), (green, by_green), (blue, by_blue), (alpha, by_alpha)].map(|(value, by)| (value * f64::from(by.scale) + f64::from(by.bias)).clamp(0.0, 1.0));
        if self.transfer.map_color { self.maps.levels(changed) } else { changed }
    }
}

#[cfg(test)]
mod tests {
    use super::Change;
    use crate::light::Scales;
    use crate::maps::{MapName, Maps};
    use crate::pixel::{ScaleBias, Transfer};

    #[test]
    fn texels_are_changed_in_the_channels_scale() {
        let mut maps = Maps::default();
        maps.set(MapName::RedToRed, &[0.25f32, 0.9]);
        let mut transfer = Transfer { color: [ScaleBias { scale: 1.0, bias: -0.25 }; 4], ..Transfer::START };
        let changed = |transfer: &Transfer| Change { transfer, maps: &maps }.texel([0.6, 0.1, 1.0, 2.0], Scales::EIGHT);
        assert_eq!(changed(&transfer).map(f32::to_bits), [0x3eb3_3334, 0, 0x3f40_0001, 0x3f80_0000]);
        transfer.map_color = true;
        let [red, ..] = changed(&transfer);
        assert_eq!(red.to_bits(), 0x3e80_0000);
    }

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
