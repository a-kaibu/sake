//! 整数の番地でテクセルを読む (ld)。範囲の外の列・行・奥行き・枚・段は、持つ要素が 0 で、持たない色は 0、持たないアルファは 1 (guest/d3d11fetch.golden)。

use super::*;

impl Texture {
    /// 今のバイト `bytes` の、番地 `at` (画素ごとの列・行・奥行きか枚・段) のテクセル。
    ///
    /// # 契約
    /// - 後: 画素ごとの四つの要素の語 @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    pub(in crate::shading) fn texels_at(&self, bytes: &[u8], at: &Register) -> Register {
        let mut made = [NONE; PARTS];
        let [across, down, deep, level] = at;
        let [red, green, blue, alpha] = &mut made;
        let into = red.iter_mut().zip(green).zip(blue.iter_mut().zip(alpha));
        for ((((across, down), deep), level), ((red, green), (blue, alpha))) in across.iter().zip(down).zip(deep).zip(level).zip(into) {
            let place = [*across, *down, *deep, *level].map(u32::cast_signed);
            [*red, *green, *blue, *alpha] = self.one(bytes, place).map(f32::to_bits);
        }
        made
    }

    /// 番地のテクセル一つ。
    ///
    /// # 契約
    /// - 後: 面の外は持つ要素が 0、面の中は形の値。持たない色は 0 で、持たないアルファは 1 @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    fn one(&self, bytes: &[u8], [across, down, deep, level]: [i32; PARTS]) -> [f32; PARTS] {
        let found = (|| {
            let (across, down) = (u32::try_from(across).ok()?, u32::try_from(down).ok()?);
            let (deep, level) = (usize::try_from(deep).ok()?, usize::try_from(level).ok()?);
            let surface = match &self.surfaces {
                Surfaces::Layers(layers) => layers.get(deep)?.get(level)?,
                Surfaces::Volume(levels) => levels.get(level)?.get(deep)?,
                Surfaces::Cube(..) => return None,
            };
            (across < u32::from(surface.width) && down < u32::from(surface.height)).then_some((*surface, across, down))
        })();
        let Some((surface, across, down)) = found else {
            return match self.texels {
                // 整数の語は単精度のビットのまま運ぶ。
                Texels::Whole(element) => element.read(&[]).map(f32::from_bits),
                Texels::Wide(_) | Texels::Octets(_) | Texels::Packed(_) => wide::filled(self.texels.present(), [0.0; PARTS]),
            };
        };
        let sheet = sheet::Sheet { bytes, surface };
        self.channels(&sheet, across, down)
    }

    /// 面の中のテクセルの四つの要素。8 ビットの値は 255 で割る。
    ///
    /// # 契約
    /// - 後: 形の値 @test(sake::guests d3d11fetch::the_default_host_matches_windows) @test(sake::guests d3d11gather::the_default_host_matches_windows)
    pub(super) fn channels(&self, sheet: &sheet::Sheet<'_>, column: u32, row: u32) -> [f32; PARTS] {
        match self.texels {
            Texels::Wide(kind) => sheet.wide(kind, column, row),
            Texels::Octets(kind) => sheet.octets(kind, column, row).map(|part| f32::from(part) / 255.0),
            Texels::Packed(kind) => sheet.packed(kind, column, row).map(|part| f32::from(part) / 255.0),
            Texels::Whole(element) => sheet.whole(element, column, row).map(f32::from_bits),
        }
    }
}
