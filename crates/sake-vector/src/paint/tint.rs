//! マスクで濃さの変わる単色。

use sake_save::Save;

use crate::blend::solid;
use crate::image::Pixel;
use crate::real::Real;

/// 透けを掛ける前の赤、緑、青、透けの色と、濃さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Tint {
    /// 色。
    pub color: [Real; 4],
    /// 濃さ。
    pub opacity: Real,
}

impl Tint {
    /// マスクの透け `mask` (0 から 255) を濃さに掛けた画素。色を画素にする前に掛ける。
    ///
    /// # 契約
    /// - 後: 濃さと `mask` / 255 を掛けた色の画素 @test(sake_vector::paint::tint::tests::an_opaque_mask_keeps_the_brush_colour) @test(sake::guests d2dopacity::the_default_host_matches_windows)
    #[must_use]
    pub fn masked(self, mask: Real) -> Pixel {
        let share = mask / Real::of(255.0);
        solid(self.color, self.opacity.smaller(Real::ONE).larger(Real::ZERO) * share)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// 透けの無いマスクはブラシの色のまま、透けたマスクは何も塗らない。
        #[test]
        fn an_opaque_mask_keeps_the_brush_colour(channels in prop::array::uniform4(0_u8..=4), opacity in 0_u8..=4) {
            let part = |value: u8| Real::from_int(i32::from(value)) / Real::of(4.0);
            let tint = Tint { color: channels.map(part), opacity: part(opacity) };
            prop_assert_eq!(tint.masked(Real::of(255.0)), solid(tint.color, tint.opacity));
            prop_assert_eq!(tint.masked(Real::ZERO), [0; 4]);
        }
    }
}
