//! 一つの入力の画素ごとに色を変えるエフェクト (彩度、透明度、反転、灰色、色相の回転、透けの掛け外し)。式は Windows 実機の画素
//! (guest/d2dfilter.golden、d2dtone.golden、d2dtransfer.golden) の全てに合う。

use sake_save::Save;

use super::mapped;
use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 彩度の行列の、赤、緑、青の明るさの重み。色相の回転も同じ重みを使う。
const LUMA: [f32; 3] = [0.213, 0.715, 0.072];
/// 灰色にするときの、赤、緑、青の重み。
const GRAY: [f32; 3] = [0.299, 0.587, 0.114];

/// 画素ごとの色の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Tone {
    /// 彩度を倍率だけ変える。
    Saturation(Real),
    /// 透けと色に倍率を掛ける。
    Opacity(Real),
    /// 透けの中で色を反転する。
    Invert,
    /// 灰色にする。
    Grayscale,
    /// 色相を度の角だけ回す。
    Hue(Real),
    /// 色に透けを掛ける。
    Premultiply,
    /// 色を透けで割る。透けが 0 の色は 0。
    Unpremultiply,
}

/// バイトを 0 から 1 の数にする。
pub(crate) fn unit(value: u8) -> Real {
    Real::from_int(i32::from(value)) / Real::of(255.0)
}

/// 三つの重みと赤、緑、青の積の和。
pub(crate) fn weighed(weights: [Real; 3], color: [Real; 3]) -> Real {
    let [r, g, b] = weights;
    let [red, green, blue] = color;
    r * red + g * green + b * blue
}

/// 色相の回転の行列の、出力の赤、緑、青の行。
fn turning(degrees: Real) -> [[Real; 3]; 3] {
    let (sin, cos) = degrees.sin_cos_degrees();
    let [r, g, b] = LUMA.map(Real::of);
    let (one, zero) = (Real::ONE, Real::ZERO);
    let turned = [[one - r, zero - g, zero - b], [zero - r, one - g, zero - b], [zero - r, zero - g, one - b]];
    let skewed = [[zero - r, zero - g, one - b], [Real::of(0.143), Real::of(0.140), Real::of(-0.283)], [zero - (one - r), g, b]];
    let mut made = [[zero; 3]; 3];
    for (made, (turned, skewed)) in made.iter_mut().zip(turned.into_iter().zip(skewed)) {
        for (((made, base), turned), skewed) in made.iter_mut().zip([r, g, b]).zip(turned).zip(skewed) {
            *made = base + cos * turned + sin * skewed;
        }
    }
    made
}

impl Tone {
    /// 透けを掛けた画素 (青、緑、赤、透け) の色を変えた画素。透けを変えるのは透明度だけ。
    ///
    /// # 契約
    /// - 後: 1 倍の彩度と透明度と 0 度の回転は画素を変えない。反転は二回で元に戻り、灰色は三つの色が同じ @test(sake_vector::effect::tones::tests::neutral_tones_keep_pixels) @test(sake_vector::effect::tones::tests::inverting_twice_restores) @test(sake::guests d2dtone::the_default_host_matches_windows)
    #[must_use]
    pub fn applied(self, pixel: Pixel) -> Pixel {
        let [blue, green, red, alpha] = pixel;
        let color = [unit(red), unit(green), unit(blue)];
        let rows = match self {
            Tone::Opacity(amount) => return pixel.map(|held| byte(share(unit(held) * amount))),
            Tone::Premultiply => return [byte(unit(blue) * unit(alpha)), byte(unit(green) * unit(alpha)), byte(unit(red) * unit(alpha)), alpha],
            Tone::Unpremultiply => {
                let straight = |held: u8| if alpha == 0 { 0 } else { byte(share(unit(held) / unit(alpha))) };
                return [straight(blue), straight(green), straight(red), alpha];
            }
            Tone::Invert => return [alpha.saturating_sub(blue), alpha.saturating_sub(green), alpha.saturating_sub(red), alpha],
            Tone::Grayscale => [GRAY.map(Real::of); 3],
            Tone::Saturation(amount) => {
                let luma = LUMA.map(Real::of);
                let mut rows = [[Real::ZERO; 3]; 3];
                for (row, made) in rows.iter_mut().enumerate() {
                    for (column, (made, weight)) in made.iter_mut().zip(luma).enumerate() {
                        *made = if row == column { weight + (Real::ONE - weight) * amount } else { weight - weight * amount };
                    }
                }
                rows
            }
            Tone::Hue(degrees) => turning(degrees),
        };
        let [red, green, blue] = rows.map(|row| byte(share(weighed(row, color))));
        [blue, green, red, alpha]
    }

    /// `image` の全ての画素の色を変えた、同じ大きさの画。
    ///
    /// # 契約
    /// - 後: 画素ごとに [`Tone::applied`] @test(sake_vector::effect::tones::tests::images_are_toned_pixel_by_pixel)
    #[must_use]
    pub fn toned(self, image: &Image) -> Image {
        mapped(image, |pixel| self.applied(pixel))
    }
}
