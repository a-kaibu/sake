//! 色と透けを関数で移すエフェクト (LinearTransfer、GammaTransfer、DiscreteTransfer) の画素。式は Windows 実機の画素
//! (guest/d2dtransfer.golden) の全てに合う。
//!
//! 透けで割った色と透けをそれぞれの関数で移し、色に移した透けを掛ける。途中の値は 0 から 1 に収めず、書くバイトだけを収める。

use sake_save::Save;

use super::{mapped, parted};
use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 変換表の値の数の上限。測ったのは 5 までで、長い表は拒む。
pub const STEPS: usize = 8;

/// `intercept + slope * x`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Line {
    /// x が 0 のときの値。
    pub intercept: Real,
    /// 傾き。
    pub slope: Real,
    /// 移さない。
    pub disabled: bool,
}

/// `amplitude * x^exponent + offset`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Curve {
    /// 掛ける数。
    pub amplitude: Real,
    /// 指数。
    pub exponent: Real,
    /// 足す数。
    pub offset: Real,
}

/// x を `len` 等分した区間ごとの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Steps {
    /// 値の数。
    pub len: u32,
    /// 区間の値。`len` 個目より後は使わない。
    pub values: [Real; STEPS],
}

impl Line {
    /// 値を変えない関数。
    pub const IDENTITY: Line = Line { intercept: Real::ZERO, slope: Real::ONE, disabled: false };

    fn of(self, x: Real) -> Real {
        if self.disabled { x } else { self.intercept + self.slope * x }
    }
}

impl Curve {
    /// 値を変えない関数。
    pub const IDENTITY: Curve = Curve { amplitude: Real::ONE, exponent: Real::ONE, offset: Real::ZERO };

    fn of(self, x: Real) -> Real {
        self.amplitude * x.power(self.exponent) + self.offset
    }
}

impl Steps {
    /// 既定の表 {0, 1}。
    pub const DEFAULT: Steps = Steps { len: 2, values: {
        let mut values = [Real::ZERO; STEPS];
        values[1] = Real::ONE;
        values
    } };

    fn of(self, x: Real) -> Real {
        let last = self.len.min(8).saturating_sub(1);
        let step = (x * Real::from_int(self.len.cast_signed())).floored();
        let mut held = Real::ZERO;
        for (index, value) in (0u32..=last).zip(self.values) {
            if index.cast_signed() <= step {
                held = value;
            }
        }
        held
    }
}

/// 赤、緑、青、透けの順の四つの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Transfer {
    /// 一次関数。
    Linear([Line; 4]),
    /// べき乗。
    Gamma([Curve; 4]),
    /// 変換表。
    Discrete([Steps; 4]),
}

impl Transfer {
    /// 赤、緑、青、透けの値を移した値。
    fn of(self, held: [Real; 4]) -> [Real; 4] {
        let [r, g, b, a] = held;
        match self {
            Transfer::Linear([red, green, blue, alpha]) => [red.of(r), green.of(g), blue.of(b), alpha.of(a)],
            Transfer::Gamma([red, green, blue, alpha]) => [red.of(r), green.of(g), blue.of(b), alpha.of(a)],
            Transfer::Discrete([red, green, blue, alpha]) => [red.of(r), green.of(g), blue.of(b), alpha.of(a)],
        }
    }

    /// 透けを掛けた画素 (青、緑、赤、透け) を移した画素。
    ///
    /// # 契約
    /// - 後: 値を変えない関数は透けた色を変えない。透けは移した透けで、色はそれを超えられる @test(sake_vector::effect::transfer::tests::identity_keeps_pixels) @test(sake::guests d2dtransfer::the_default_host_matches_windows)
    #[must_use]
    pub fn applied(self, pixel: Pixel) -> Pixel {
        let (alpha, [r, g, b]) = parted(pixel);
        let [red, green, blue, alpha] = self.of([r, g, b, alpha]);
        [byte(share(blue * alpha)), byte(share(green * alpha)), byte(share(red * alpha)), byte(share(alpha))]
    }

    /// `image` の全ての画素を移した、同じ大きさの画。
    ///
    /// # 契約
    /// - 後: 画素ごとに [`Transfer::applied`] @test(sake_vector::effect::transfer::tests::images_are_moved_pixel_by_pixel)
    #[must_use]
    pub fn moved(self, image: &Image) -> Image {
        mapped(image, |pixel| self.applied(pixel))
    }
}
