//! 周りの画素を見るエフェクト (Morphology、ConvolveMatrix) の画素。式は Windows 実機の画素 (guest/d2dkernel.golden) の全てに合う。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::parted;
use super::tones::unit;
use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 3x3 の畳み込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Convolve {
    /// 行ごとに並んだ重み。
    pub weights: [Real; 9],
    /// 重みを割る数。
    pub divisor: Real,
    /// 入力の端の画素を外へ伸ばし、入力の大きさのままにする。偽なら外は透けた黒で、出力は一画素広がる。
    pub hard: bool,
    /// 透けを入力のまま残し、色は透けで割ってから畳み込む。
    pub keep_alpha: bool,
}

impl Convolve {
    /// 画を変えない既定の値。
    pub const IDENTITY: Convolve = Convolve {
        weights: {
            let mut weights = [Real::ZERO; 9];
            weights[4] = Real::ONE;
            weights
        },
        divisor: Real::ONE,
        hard: false,
        keep_alpha: false,
    };
}

/// 周りの画素の見方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Neighborhood {
    /// 窓の中の値の最小 (収縮) か最大 (膨張)。窓の外の画は透けた黒。
    Morphology {
        /// 最大を取る。
        dilate: bool,
        /// 窓の幅と高さ。
        size: [u32; 2],
    },
    /// 畳み込み。
    Convolve(Convolve),
}

/// 画 `image` の座標 (外も) の画素。`hard` は端の画素を伸ばし、他は透けた黒。
fn read(image: &Image, at: Point<i32>, hard: bool) -> Pixel {
    let [width, height] = image.pixels();
    let held = |value: i32, len: u32| {
        let value = if hard { value.clamp(0, len.saturating_sub(1).cast_signed()) } else { value };
        u32::try_from(value).ok()
    };
    let pixel = held(at.x, width).zip(held(at.y, height)).and_then(|(x, y)| image.color(Point { x, y }));
    pixel.absent(Absent::PastEnd, [0; 4])
}

/// 幅 `size` の画を作り、画素 (x, y) に `value` の値を書く。
fn filled(like: &Image, size: [u32; 2], value: impl Fn(Point<i32>) -> Pixel) -> Option<Image> {
    let mut made = Image::new(size, like.format())?;
    let [width, height] = size;
    for y in 0..height {
        for x in 0..width {
            made.paint(Point { x, y }, value(Point { x: x.cast_signed(), y: y.cast_signed() }));
        }
    }
    Some(made)
}

/// `length` 画素の窓を横 (`down` なら縦) に動かして、値ごとの最小か最大を取った画。画は窓の分だけ広がり、
/// 返す数は広がった画の左上が元の画のどこか (0 以下)。
fn swept(image: &Image, dilate: bool, (length, down): (u32, bool)) -> Option<(Image, i32)> {
    let [width, height] = image.pixels();
    let more = length.checked_sub(1)?;
    let before = length.checked_div(2)?.cast_signed();
    let after = more.cast_signed().checked_sub(before)?;
    let size = if down { [width, height.checked_add(more)?] } else { [width.checked_add(more)?, height] };
    let made = filled(image, size, |at| {
        let mut held: Option<Pixel> = None;
        for step in 0..length.cast_signed() {
            let along = |value: i32| value.saturating_sub(after).saturating_sub(before).saturating_add(step);
            let from = if down { Point { x: at.x, y: along(at.y) } } else { Point { x: along(at.x), y: at.y } };
            let next = read(image, from, false);
            held = Some(match held {
                None => next,
                Some(mut kept) => {
                    for (kept, next) in kept.iter_mut().zip(next) {
                        *kept = if dilate { (*kept).max(next) } else { (*kept).min(next) };
                    }
                    kept
                }
            });
        }
        held.absent(Absent::PastEnd, [0; 4])
    })?;
    Some((made, 0i32.saturating_sub(after)))
}

/// 透けで割った色を 8 ビットにした値。
fn straight(pixel: Pixel) -> [Real; 4] {
    let (_, [red, green, blue]) = parted(pixel);
    let [red, green, blue] = [red, green, blue].map(|held| unit(byte(share(held))));
    [blue, green, red, Real::ZERO]
}

impl Convolve {
    /// 入力の座標 `at` の出力の画素。和は窓の列を左から、列の中を上から足す (実機と同じ丸めになる順)。
    fn at(self, image: &Image, at: Point<i32>) -> Pixel {
        let mut sum = [Real::ZERO; 4];
        for (column, dx) in (-1i32..=1).enumerate() {
            for (row, dy) in (-1i32..=1).enumerate() {
                // 重みは上下左右を返して掛ける。
                let index = 8usize.saturating_sub(row.saturating_mul(3)).saturating_sub(column);
                let weight = self.weights.get(index).copied().absent(Absent::PastEnd, Real::ZERO) / self.divisor;
                let pixel = read(image, Point { x: at.x.saturating_add(dx), y: at.y.saturating_add(dy) }, self.hard);
                let held = if self.keep_alpha { straight(pixel) } else { pixel.map(unit) };
                for (sum, held) in sum.iter_mut().zip(held) {
                    *sum = *sum + weight * held;
                }
            }
        }
        if !self.keep_alpha {
            return sum.map(|value| byte(share(value)));
        }
        let [_, _, _, alpha] = read(image, at, false);
        let [blue, green, red, _] = sum.map(|value| byte(share(share(value) * unit(alpha))));
        [blue, green, red, alpha]
    }
}

impl Neighborhood {
    /// `image` にかけた画と、その左上が入力のどこか。透けを残す畳み込みは、端を伸ばすものだけを測ったので、他は `None`。
    ///
    /// # 契約
    /// - 後: 膨張と収縮は窓の分、外が透けた黒の畳み込みは一画素ずつ広がる @test(sake_vector::effect::neighborhood::tests::outputs_grow_with_the_window) @test(sake::guests d2dkernel::the_default_host_matches_windows)
    #[must_use]
    pub fn laid(self, image: &Image) -> Option<(Image, [i32; 2])> {
        match self {
            Neighborhood::Morphology { dilate, size: [across, down] } => {
                let (wide, left) = swept(image, dilate, (across, false))?;
                let (made, top) = swept(&wide, dilate, (down, true))?;
                Some((made, [left, top]))
            }
            Neighborhood::Convolve(convolve) => {
                if convolve.keep_alpha && !convolve.hard {
                    return None;
                }
                let grown = u32::from(!convolve.hard);
                let [width, height] = image.pixels();
                let size = [width.checked_add(grown.checked_mul(2)?)?, height.checked_add(grown.checked_mul(2)?)?];
                let shift = 0i32.checked_sub(grown.cast_signed())?;
                let made = filled(image, size, |at| convolve.at(image, Point { x: at.x.saturating_add(shift), y: at.y.saturating_add(shift) }))?;
                Some((made, [shift, shift]))
            }
        }
    }
}
