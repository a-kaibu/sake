//! Direct2D のエフェクトの画素の計算。式は Windows 実機の画素 (guest/d2deffect.golden) の全てに合う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::blend::{byte, share};
use crate::blit::Composite;
use sake_geom::Point;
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

/// Crop の長方形の値を画素の左、上、右、下にする。切り抜かない印の ±FLT_MAX はそのまま端にする。整数でない値は測っていないので `None`。
///
/// # 契約
/// - 後: 左右と上下は小さい方が先 @test(sake_vector::effect::tests::crop_areas_are_sorted_whole_pixels) @test(sake::guests d2dcompose::the_default_host_matches_windows)
#[must_use]
pub fn cropping(rect: [Real; 4]) -> Option<[i32; 4]> {
    let [left, top, right, bottom] = rect.map(edge);
    let (left, top, right, bottom) = (left?, top?, right?, bottom?);
    Some([left.min(right), top.min(bottom), left.max(right), top.max(bottom)])
}

/// 長方形の一つの辺の画素。
fn edge(value: Real) -> Option<i32> {
    let far = Real::of(f32::MAX);
    if value.equals(far) {
        return Some(i32::MAX);
    }
    if value.equals(far.minus()) {
        return Some(i32::MIN);
    }
    let whole = value.floored();
    (value.is_finite() && value.abs().at_most(Real::of(WHOLE_LIMIT)) && Real::from_int(whole).equals(value)).then_some(whole)
}

/// 整数の辺として受ける大きさの限り。`f32` が全ての整数を表せる範囲。
const WHOLE_LIMIT: f32 = 16_777_216.0;

/// 二つの範囲の重なり。
///
/// # 契約
/// - 後: 両方の中の画素だけを含む。重ならなければ空 @test(sake_vector::effect::tests::overlaps_are_inside_both)
#[must_use]
pub fn overlap(first: [i32; 4], second: [i32; 4]) -> [i32; 4] {
    let ([a, b, c, d], [e, f, g, h]) = (first, second);
    [a.max(e), b.max(f), c.min(g), d.min(h)]
}

/// Composite の上の入力。
#[derive(Clone, Copy, Debug)]
pub enum Above<'a> {
    /// ビットマップ。外は透けた黒で、BOUNDED_SOURCE_COPY はそこを下のままにする。
    Picture(&'a Image),
    /// Flood の一色。限りなく広がる。
    Solid(Pixel),
}

impl Above<'_> {
    /// 画素 `at` の色。画の外は `None`。
    fn color(self, at: Point<u32>) -> Option<Pixel> {
        match self {
            Above::Picture(image) => image.color(at),
            Above::Solid(color) => Some(color),
        }
    }

    /// 画の大きさ。限りなく広がる色は 0。
    const fn pixels(self) -> [u32; 2] {
        match self {
            Above::Picture(image) => image.pixels(),
            Above::Solid(_) => [0; 2],
        }
    }
}

/// `under` に `above` を重ね方 `mode` で重ねた画。二つを囲む大きさで、限りなく広がる `above` は `under` の大きさに切る
/// (そこは SOURCE_IN の結果が透ける所)。
///
/// # 契約
/// - 後: 画素ごとに [`Composite::mix`]。BOUNDED_SOURCE_COPY は `above` の外を `under` のままにする @test(sake_vector::effect::tests::composed_pixels_follow_the_mode) @test(sake::guests d2dcompose::the_default_host_matches_windows)
#[must_use]
pub fn composed(mode: Composite, under: &Image, above: Above<'_>) -> Option<Image> {
    let ([width, height], [wide, high]) = (under.pixels(), above.pixels());
    let mut image = Image::new([width.max(wide), height.max(high)], under.format())?;
    let [width, height] = image.pixels();
    for y in 0..height {
        for x in 0..width {
            let at = Point { x, y };
            let below = under.color(at).absent(Absent::PastEnd, [0; 4]);
            let pixel = match above.color(at) {
                Some(source) => mode.mix(source, below),
                None if mode == Composite::BoundedCopy => below,
                None => mode.mix([0; 4], below),
            };
            image.paint(at, pixel);
        }
    }
    Some(image)
}
