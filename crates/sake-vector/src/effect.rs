//! Direct2D のエフェクトの画素の計算。式は Windows 実機の画素 (guest/d2deffect.golden) の全てに合う。

use sake_save::Save;

use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 一バイトの最も大きい値。
const FULL: Real = Real::of(255.0);

/// ColorMatrix の 5 行 4 列の行列。行は赤、緑、青、透け、定数の順で、列は出力の赤、緑、青、透け。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Recolor(pub [[Real; 4]; 5]);

impl Recolor {
    /// 色を変えない行列 (ColorMatrix の既定)。
    pub const IDENTITY: Recolor = {
        let (o, i) = (Real::ZERO, Real::ONE);
        Recolor([[i, o, o, o], [o, i, o, o], [o, o, i, o], [o, o, o, i], [o, o, o, o]])
    };

    /// 数の全てが有限か。
    ///
    /// # 契約
    /// - 後: 無限と NaN を持たなければ `true` @test(sake_vector::effect::tests::only_finite_matrices_pass)
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.0.iter().flatten().all(|value| value.is_finite())
    }

    /// 透けを掛けた画素 `pixel` (青、緑、赤、透け) に行列を掛けた画素。色は透けで割ってから掛け、出力の透け (0 から 1 に収める) を
    /// 掛け直す。
    ///
    /// # 契約
    /// - 後: 色を変えない行列は画素を変えない。透けが 0 の行列の答えは透けた黒 @test(sake_vector::effect::tests::identity_keeps_premultiplied_pixels) @test(sake::guests d2deffect::the_default_host_matches_windows)
    #[must_use]
    pub fn applied(&self, pixel: Pixel) -> Pixel {
        let [blue, green, red, alpha] = pixel.map(|held| Real::from_int(i32::from(held)) / FULL);
        let straight = |held: Real| if alpha.is_zero() { Real::ZERO } else { held / alpha };
        let input = [straight(red), straight(green), straight(blue), alpha, Real::ONE];
        let mut output = [Real::ZERO; 4];
        for (value, row) in input.iter().zip(&self.0) {
            for (sum, weight) in output.iter_mut().zip(row) {
                *sum = *sum + *value * *weight;
            }
        }
        let [red, green, blue, alpha] = output;
        let alpha = share(alpha);
        [byte(blue * alpha), byte(green * alpha), byte(red * alpha), byte(alpha)]
    }

    /// 絵 `image` の画素の全てに行列を掛けた絵。
    ///
    /// # 契約
    /// - 後: 同じ大きさと形式で、画素ごとに [`Recolor::applied`] @test(sake_vector::effect::tests::images_are_recolored_pixel_by_pixel)
    #[must_use]
    pub fn recolored(&self, image: &Image) -> Image {
        let mut made = image.clone();
        let [width, height] = image.pixels();
        for y in 0..height {
            for x in 0..width {
                let at = sake_geom::Point { x, y };
                if let Some(pixel) = image.color(at) {
                    made.paint(at, self.applied(pixel));
                }
            }
        }
        made
    }
}

/// Flood の色 `color` (赤、緑、青、透け) の画素。色は透けを掛け済みの値として、0 から 1 に収めてそのまま書く。
///
/// # 契約
/// - 後: 数ごとのバイト @test(sake_vector::effect::tests::flood_colors_are_not_multiplied) @test(sake::guests d2deffect::the_default_host_matches_windows)
#[must_use]
pub fn flood(color: [Real; 4]) -> Pixel {
    let [red, green, blue, alpha] = color.map(|value| byte(share(value)));
    [blue, green, red, alpha]
}
