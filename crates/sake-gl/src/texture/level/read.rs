//! 段の画素を読む。

use super::*;

impl Level {
    /// 左から `column` 番目、下から `row` 行目の画素を、`reading` で四つの成分にした値。`is_plain` は持つ数をそのまま写すか。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 単精度の数の、持たない色は 0、持たないアルファは 1。色を変えるときは `reading` の持つ値で、明るさとアルファの両方を持つ画像は、行の数の並びの `column` 番目を両方に使う @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexread::the_default_host_matches_windows)
    pub(super) fn spread(&self, reading: &Reading<'_>, is_plain: bool, column: u32, row: u32) -> Option<[f32; 4]> {
        let Internal { base, keep, .. } = self.looks.internal;
        let pair = (keep, base) == (Keep::Floats, Base::LuminanceAlpha);
        let texel = match self.index_at(At { column, row }) {
            Some(held) => reading.palette.map(|palette| palette.color_by(held, |part| f32::from(part) / 255.0)).absent(Absent::NotFound, Some([1.0; 4]))?,
            None => self.texel_by(if pair && reading.absent.is_some() { column / 2 } else { column }, row, |part| f32::from(part) / 255.0)?,
        };
        let [red, green, blue, alpha] = texel;
        let alpha = if reading.opaque && base == Base::Rgb { 1.0 } else { alpha };
        let texel = [red, green, blue, alpha];
        let texel = match reading.absent {
            Some(_) if pair && column.is_multiple_of(2) => [red; 4],
            Some(_) if pair => [alpha; 4],
            _ => texel,
        };
        let own = match (keep, base) {
            (Keep::Bytes, _) | (Keep::Floats, Base::Rgba | Base::Index) => [true; 4],
            (Keep::Floats, Base::Luminance | Base::Intensity) => [true, false, false, false],
            (Keep::Floats, Base::LuminanceAlpha) => [true, false, false, true],
            (Keep::Floats, Base::Alpha) => [false, false, false, true],
            (Keep::Floats, Base::Rgb) => [true, true, true, false],
        };
        Some(match reading.absent {
            None if is_plain => texel,
            None => reading.scales.round_trip(picked(own, texel, [0.0, 0.0, 0.0, 1.0])),
            Some(absent) => {
                picked(own, reading.change.texel(texel, reading.scales), reading.scales.round_trip(absent))
            }
        })
    }

    /// 読んだ色 `color` の明るさ。
    ///
    /// # 契約
    /// - 後: 1 に止めた三つの色の和。色を変えない (`recolors` が偽の) 単精度の数の明るさと強さは赤のまま @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexread::the_default_host_matches_windows)
    pub(super) fn luminance(&self, color: [f32; 4], recolors: bool) -> f32 {
        let [red, green, blue, _] = color;
        let is_sole = !recolors && self.looks.internal.keep == Keep::Floats && matches!(self.looks.internal.base, Base::Luminance | Base::Intensity);
        if is_sole { red } else { ((green + red) + blue).min(1.0) }
    }

    /// 形式 `format` で読むとき、単精度の数を倍率に通さずに写すか。
    ///
    /// # 契約
    /// - 後: 持つ成分の並びと同じ並びで読むときだけ @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexel::the_default_host_matches_windows)
    pub(super) fn is_plain(&self, format: PixelFormat) -> bool {
        self.looks.internal.keep == Keep::Floats && (self.looks.internal.base.laid_as(format) || matches!((self.looks.internal.base, format), (Base::Luminance | Base::Intensity, PixelFormat::Red)))
    }

    /// 下から `row` 行目を、画像 `image` の並びで `out` へ書く (glGetTexImage)。番号の段の色は `reading` の色の表の色。
    ///
    /// # 契約
    /// - 後: 色の変え方 `reading` を通した値。足りない所は書かない @test(sake-gl texture::upload::tests::images_are_read_back)
    #[flux_rs::spec(fn(&Self, &Reading, &PixelFormat, Element, bool, u32, &mut [u8]))]
    pub fn read(&self, reading: &Reading<'_>, format: &PixelFormat, element: Element, swap: bool, row: u32, out: &mut [u8]) {
        let mut slots = out.chunks_exact_mut(element.bytes());
        if *format == PixelFormat::ColorIndex {
            for (held, slot) in (0..self.looks.width).map_while(|column| self.index_at(At { column, row })).zip(&mut slots) {
                put_word(slot, element.from_index(index_word(reading.change.index(f64::from(held)))), swap);
            }
            return;
        }
        let is_plain = self.is_plain(*format) || (*format == PixelFormat::Bgra && matches!(element, Element::Float | Element::Int | Element::UnsignedInt) && self.looks.internal.keep == Keep::Bytes);
        for color in (0..self.looks.width).map_while(|column| self.spread(reading, is_plain, column, row)) {
            let [red, green, blue, alpha] = color;
            for (part, slot) in format.parts().iter().zip(&mut slots) {
                let value = match part {
                    Part::Red => red,
                    Part::Green => green,
                    Part::Blue => blue,
                    Part::Alpha => alpha,
                    Part::Luminance => self.luminance(color, reading.absent.is_some()),
                    Part::Depth | Part::Stencil | Part::Index => 0.0,
                };
                put_word(slot, element.from_texel(value), swap);
            }
        }
    }
}
