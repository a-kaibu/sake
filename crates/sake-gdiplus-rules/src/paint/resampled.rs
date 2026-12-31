//! 画面と違う解像度の絵を、大きさを省いて整数の位置へ描くときの、描く先の画素と元の画素の対応
//! (guest/gdipdpr.golden)。
//!
//! 元の範囲の角を装置の画素へ写した点から行列を作り直して逆にし、16.16 に丸めた行列で画素ごとの位置を求める。
//! どの計算も単精度で、並びを変えると端の画素が変わる。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake_vector::real::Real;

use crate::matrix::Matrix;
use crate::paint::inverse::{Area, Side, inverse, sixteenths};
use crate::paint::sample::{Blend, Boxed};

/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// 一つの向きの対応。元の画素の位置 (16.16) は `画素 × step + lead`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    /// 描く画素の始まり。
    first: i32,
    /// 描く画素の次。
    end: i32,
    /// 一画素の進み。
    step: i64,
    /// 画素 0 の位置。
    lead: i64,
}

impl Run {
    /// 画素 `pixel` が描く範囲にあれば、元の位置 (16.16)。
    fn position(self, pixel: u32) -> Option<i64> {
        let pixel = i32::try_from(pixel).ok()?;
        if !(self.first..self.end).contains(&pixel) {
            return None;
        }
        i64::from(pixel).checked_mul(self.step)?.checked_add(self.lead)
    }

    /// 一番近い元の画素の番号。元の外にもなる。
    fn nearest(self, pixel: u32) -> Option<i64> {
        Some(self.position(pixel)?.checked_add(ONE / 2)?.div_euclid(ONE))
    }

    /// 混ぜる二つの元の画素。
    fn blend(self, pixel: u32) -> Option<Blend> {
        let position = self.position(pixel)?;
        let [_, weight, ..] = position.to_le_bytes();
        Some(Blend { first: position.div_euclid(ONE), weight })
    }
}

/// 大きさを省いて描く絵の対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resampled {
    /// 横の対応。
    across: Run,
    /// 縦の対応。
    down: Run,
}

/// 描く画素の次。終わりの角を 256 分の 1 に丸めて、切り上げる。
fn past(end: Real) -> Option<i32> {
    let fine = end * Real::of(256.0) + Real::of(0.5);
    fine.below(Real::of(2.0e9)).then(|| fine.floored().checked_add(255).map(|sum| sum.div_euclid(256)))?
}

impl Resampled {
    /// 元の大きさ `source` の絵を、位置 `at` に大きさ `drawn` で置く対応。大きさが正でないか、表せないほど
    /// 大きいか縮めるなら `None`。
    ///
    /// # 契約
    /// - 後: 描く画素は `at` から始まる @proptest(sake_gdiplus_rules::paint::resampled::tests::the_drawn_pixels_start_at_the_place)
    #[must_use]
    pub fn new(at: Point<i32>, drawn: [Real; 2], source: Size<u32>) -> Option<Resampled> {
        let [width, height] = [source.width, source.height].map(|side| i32::try_from(side).ok().map(Real::from_int));
        let (width, height) = (width?, height?);
        let [drawn_width, drawn_height] = drawn;
        if ![drawn_width, drawn_height, width, height].into_iter().all(|side| Real::ZERO.below(side)) {
            return None;
        }
        let [x, y] = [at.x, at.y].map(Real::from_int);
        let dest = Area { across: Side { start: x, length: drawn_width }, down: Side { start: y, length: drawn_height } };
        let taken = Area { across: Side { start: Real::ZERO, length: width }, down: Side { start: Real::ZERO, length: height } };
        let [m11, _, _, m22, dx, dy] = inverse(dest, taken, &Matrix::IDENTITY)?;
        let step_across = sixteenths(m11).filter(|step| *step > 0)?;
        let step_down = sixteenths(m22).filter(|step| *step > 0)?;
        let (lead_across, lead_down) = (sixteenths(dx)?, sixteenths(dy)?);
        Some(Resampled {
            across: Run { first: at.x, end: past(x + drawn_width)?, step: step_across, lead: lead_across },
            down: Run { first: at.y, end: past(y + drawn_height)?, step: step_down, lead: lead_down },
        })
    }

    /// 描く画素の長方形。
    #[must_use]
    pub fn area(self) -> Option<Boxed> {
        let (across, down) = (self.across, self.down);
        Some(Boxed { x: across.first, y: down.first, width: across.end.checked_sub(across.first)?, height: down.end.checked_sub(down.first)? })
    }

    /// 描く先の列 `pixel` が写す、一番近い元の列。
    #[must_use]
    pub fn nearest_column(self, pixel: u32) -> Option<i64> {
        self.across.nearest(pixel)
    }

    /// 描く先の行 `pixel` が写す、一番近い元の行。
    #[must_use]
    pub fn nearest_row(self, pixel: u32) -> Option<i64> {
        self.down.nearest(pixel)
    }

    /// 描く先の列 `pixel` が混ぜる元の列。
    #[must_use]
    pub fn blend_column(self, pixel: u32) -> Option<Blend> {
        self.across.blend(pixel)
    }

    /// 描く先の行 `pixel` が混ぜる元の行。
    #[must_use]
    pub fn blend_row(self, pixel: u32) -> Option<Blend> {
        self.down.blend(pixel)
    }
}
