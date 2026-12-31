//! 描く字の基線を画素に揃える計算 (IDWriteTextLayout::Draw)。

use sake_save::Save;

/// 揃える画素の並び: 1 DIP の画素の数と、描き手の変換 (DWRITE_MATRIX)。どちらも単精度の語のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Grid {
    /// 1 DIP の画素の数。
    pub pixels: u32,
    /// 変換の m11・m12・m21・m22・dx・dy。
    pub matrix: [u32; 6],
}

impl Grid {
    /// 縦の位置が写る先の軸の倍率とずらし: 横の線が横のままなら m22 と dy、縦になるなら m21 と dx、斜めになるか潰れるなら `None`
    /// @kani(dwrite_draw_axis)
    #[must_use]
    pub fn axis(self) -> Option<(f32, f32)> {
        let [across, up, along, down, right, below] = self.matrix.map(f32::from_bits);
        if up == 0.0 && down != 0.0 {
            Some((down, below))
        } else if across == 0.0 && along != 0.0 {
            Some((along, right))
        } else {
            None
        }
    }

    /// 縦の位置 `y` の、写した先で最も近い (ちょうど半分なら大きい方の) 画素の境へ写る位置。斜めになる変換か、画素の数が 0 より大きくなければ
    /// `y` のまま @test(baselines_land_on_whole_pixels) @test(a_snapped_baseline_is_the_nearest_pixel_edge)
    #[must_use]
    pub fn snapped(self, y: f32) -> f32 {
        let pixels = f32::from_bits(self.pixels);
        match self.axis() {
            Some((scale, shift)) if pixels > 0.0 => {
                // 変換のずらしは、画素の数を掛けた後の画素の長さ (guest/dwsign.golden の laid)。
                let back = (scale * pixels).recip();
                ((y * scale * pixels + shift + 0.5).floor() - shift) * back
            }
            Some(_) | None => y,
        }
    }

    /// 基線からの下向きのずれ `depth` の、最も近い画素の数の長さ。0 より大きいずれは、0 に丸まるなら一画素にする (guest/dwruled.golden の small)。
    /// 揃えない変換と画素の数では `depth` のまま @test(underlines_stay_below_the_baseline) @test(an_offset_below_stays_below)
    #[must_use]
    pub fn sunk(self, depth: f32) -> f32 {
        let sunk = Grid { matrix: self.unmoved(), ..self }.snapped(depth);
        let pixels = f32::from_bits(self.pixels);
        match self.axis() {
            Some((scale, _)) if depth > 0.0 && sunk == 0.0 && pixels > 0.0 => (pixels * scale.abs()).recip(),
            Some(_) | None => sunk,
        }
    }

    /// ずらしを除いた変換。
    const fn unmoved(self) -> [u32; 6] {
        let [across, up, along, down, _, _] = self.matrix;
        [across, up, along, down, 0, 0]
    }
}

#[cfg(test)]
mod tests;
