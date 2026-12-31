//! 算術合成と彩度の画素。式は Windows 実機の画素 (guest/d2dfilter.golden) の全てに合う。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};

use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 彩度の行列の、赤、緑、青の明るさの重み。
const LUMA: [f32; 3] = [0.213, 0.715, 0.072];

/// 算術合成の二つの入力。
#[derive(Clone, Copy, Debug)]
pub struct Pair<'a> {
    /// 入力 0。
    pub first: &'a Image,
    /// 入力 1。
    pub second: &'a Image,
}

/// バイトを 0 から 1 の数にする。
fn unit(value: u8) -> Real {
    Real::from_int(i32::from(value)) / Real::of(255.0)
}

/// 同じ大きさの二つの画の画素ごとに `k[0]*a*b + k[1]*a + k[2]*b + k[3]`。透けと色を同じ式で計算し、0 から 1 に収める。
/// 大きさの違う入力は測っていないので `None`。
///
/// # 契約
/// - 後: (0, 1, 0, 0) は入力 0、(0, 0, 1, 0) は入力 1 @test(sake_vector::effect::colors::tests::single_terms_pick_an_input) @test(sake::guests d2dfilter::the_default_host_matches_windows)
#[must_use]
pub fn arithmetic(Pair { first, second }: Pair<'_>, [product, one, two, constant]: [Real; 4]) -> Option<Image> {
    (first.pixels() == second.pixels()).then_some(())?;
    let [width, height] = first.pixels();
    let mut made = Image::new([width, height], first.format())?;
    for y in 0..height {
        for x in 0..width {
            let at = Point { x, y };
            let (held, other) = (first.color(at).absent(Absent::PastEnd, [0; 4]), second.color(at).absent(Absent::PastEnd, [0; 4]));
            let mut pixel: Pixel = [0; 4];
            for ((made, held), other) in pixel.iter_mut().zip(held).zip(other) {
                let (a, b) = (unit(held), unit(other));
                *made = byte(share(product * a * b + one * a + two * b + constant));
            }
            made.paint(at, pixel);
        }
    }
    Some(made)
}

/// 透けを掛けた画素 (青、緑、赤、透け) の彩度を `amount` 倍にする。透けは変えない。
fn saturate(pixel: Pixel, amount: Real) -> Pixel {
    let [blue, green, red, alpha] = pixel;
    let color = [unit(red), unit(green), unit(blue)];
    let luma = LUMA.map(Real::of);
    let mut made = [Real::ZERO; 3];
    for (row, sum) in made.iter_mut().enumerate() {
        for (column, (weight, value)) in luma.iter().zip(color).enumerate() {
            let factor = if row == column { *weight + (Real::ONE - *weight) * amount } else { *weight - *weight * amount };
            *sum = *sum + factor * value;
        }
    }
    let [red, green, blue] = made.map(|value| byte(share(value)));
    [blue, green, red, alpha]
}

/// `image` の全ての画素の彩度を `amount` 倍にした、同じ大きさの画。
///
/// # 契約
/// - 後: 透けは変えず、1 倍は色も変えない @test(sake_vector::effect::colors::tests::full_saturation_keeps_pixels) @test(sake::guests d2dfilter::the_default_host_matches_windows)
#[must_use]
pub fn saturated(image: &Image, amount: Real) -> Image {
    let mut made = image.clone();
    let [width, height] = image.pixels();
    for y in 0..height {
        for x in 0..width {
            let at = Point { x, y };
            if let Some(pixel) = image.color(at) {
                made.paint(at, saturate(pixel, amount));
            }
        }
    }
    made
}
