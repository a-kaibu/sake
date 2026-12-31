//! 画面と違う解像度の絵を、大きさを省いて整数の位置へ描くときの、描く先の画素と元の画素の対応
//! (guest/gdipdpr.golden)。
//!
//! 元の範囲の角を装置の画素へ写した点から行列を作り直して逆にし、16.16 に丸めた行列で画素ごとの位置を求める。
//! どの計算も単精度で、並びを変えると端の画素が変わる。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake_vector::real::Real;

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

/// 一つの向きの、装置の画素へ写した元の範囲の始まりと終わりの角。
#[derive(Clone, Copy)]
struct Corners {
    /// 元の 0 が写る位置。
    near: Real,
    /// 元の終わりが写る位置。
    far: Real,
}

/// 始まり `at` に大きさ `drawn` で置く向きの角。終わりは始まりに大きさを足した値で、始まりは終わりから
/// 引いて求める。
fn corners(at: Real, drawn: Real, source: Real) -> Corners {
    let end = at + drawn;
    let scale = (end - at) / source;
    let near = end - scale * source;
    Corners { near, far: source * scale + near }
}

/// 単精度の数を、半分を足して切り下げる 16.16 にする。大きすぎれば `None`。
fn sixteenths(value: Real) -> Option<i64> {
    let scaled = value * Real::of(65536.0) + Real::of(0.5);
    let held = scaled.below(Real::of(2.0e9)) && Real::of(-2.0e9).below(scaled);
    held.then(|| i64::from(scaled.floored()))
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
        let (across, down) = (corners(x, drawn_width, width), corners(y, drawn_height, height));
        // 三つの角 (左上、右上、左下) と元の大きさから、元を装置へ写す行列を作る。
        let area = width * height;
        let inverse_area = Real::ONE / area;
        let m11 = (height * across.far - height * across.near) * inverse_area;
        let m22 = (width * down.far - width * down.near) * inverse_area;
        let dx = area * across.near * inverse_area;
        let dy = area * down.near * inverse_area;
        // 逆の行列。
        let inverse = Real::ONE / (m11 * m22);
        let step_across = sixteenths(m22 * inverse).filter(|step| *step > 0)?;
        let step_down = sixteenths(m11 * inverse).filter(|step| *step > 0)?;
        let lead_across = sixteenths(Real::ZERO - dx * m22 * inverse)?;
        let lead_down = sixteenths(Real::ZERO - m11 * dy * inverse)?;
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
