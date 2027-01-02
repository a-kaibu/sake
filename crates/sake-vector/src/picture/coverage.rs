//! 不透明度のマスクの透け。色の引き方と違い、混ぜた透けを 1 バイトに丸めない。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};

use super::{Picture, Route};
use crate::real::Real;

/// 一画素の重みの段の数。
const LEVELS: u32 = 256;

impl Picture {
    /// 画素 `at` の位置の透け (0 から 255)。
    ///
    /// # 契約
    /// - 拒む: 斜めに移す引き方は `None`
    /// - 後: 混ぜないなら引いた画素の透け、混ぜるなら 1/256 段の重みで混ぜた、丸めない透け @test(sake_vector::picture::coverage::tests::coverage_is_the_unrounded_alpha) @test(sake::guests d2dopacity::the_default_host_matches_windows)
    #[must_use]
    pub fn coverage(&self, at: Point<u32>) -> Option<Real> {
        let Route::Upright { across, down, turned } = &self.route else { return None };
        let alpha = |along: i32, beside: i32| {
            let [_, _, _, alpha] = if *turned { self.texel(beside, along) } else { self.texel(along, beside) };
            u32::from(alpha)
        };
        if !self.drawing.linear {
            return Some(whole(alpha(across.position(at.x) >> 16, down.position(at.y) >> 16)));
        }
        let ((first, across_weight), (second, down_weight)) = (across.weighted(at.x), down.weighted(at.y));
        let mixed = |from: u32, to: u32, weight: u8| from.wrapping_mul(LEVELS.wrapping_sub(u32::from(weight))).wrapping_add(to.wrapping_mul(u32::from(weight)));
        let column = |along: i32| mixed(alpha(along, second), alpha(along, second.wrapping_add(1)), down_weight);
        let sum = mixed(column(first), column(first.wrapping_add(1)), across_weight);
        Some(whole(sum) / whole(LEVELS * LEVELS))
    }
}

/// 24 ビットに収まる数の値。
fn whole(value: u32) -> Real {
    Real::from_int(i32::try_from(value).ok().absent(Absent::PastEnd, 0))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::form::Format;
    use crate::image::{Area, Image};
    use crate::matrix::IDENTITY;
    use crate::paint::Canvas;
    use crate::picture::{Drawing, Extend};

    const SIDE: u32 = 4;

    proptest! {
        /// 2 倍に広げた透けは、周りの 4 画素を画素の中心の距離で混ぜた値。
        #[test]
        fn coverage_is_the_unrounded_alpha(alphas in prop::collection::vec(any::<u8>(), 16)) {
            let Some(mut image) = Image::new([SIDE; 2], Format { code: 87, alpha: 1 }) else { return Err(TestCaseError::fail("image")) };
            for (place, &alpha) in alphas.iter().enumerate() {
                let place = u32::try_from(place).map_err(|_| TestCaseError::fail("place"))?;
                image.paint(Point { x: place % SIDE, y: place / SIDE }, [0, 0, 0, alpha]);
            }
            let drawing = Drawing { image, scale: [Real::ONE; 2], opacity: Real::ONE, linear: true, opaque: false, extend: [Extend::Clamp; 2] };
            let canvas = Canvas { pixels: [SIDE * 2; 2], area: Area::whole([SIDE * 2; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth: false };
            let taken = drawing.taken(Some([Real::ZERO, Real::ZERO, Real::of(8.0), Real::of(8.0)]), None).ok_or_else(|| TestCaseError::fail("taken"))?;
            let placed = canvas.place(taken.place).map_err(|_| TestCaseError::fail("refused"))?.ok_or_else(|| TestCaseError::fail("empty"))?;
            let picture = drawing.picture(&canvas, &placed, &taken).map_err(|_| TestCaseError::fail("refused"))?.ok_or_else(|| TestCaseError::fail("no picture"))?;
            // 描く先の画素 p の中心は、元の画素で (p + 1/2) / 2 - 1/2。4 分の 1 単位の整数で数える。
            let sampled = |x: u32, y: u32| {
                let split = |p: u32| {
                    let quarters = i64::from(p).wrapping_mul(2).wrapping_sub(1);
                    (quarters.div_euclid(4), quarters.rem_euclid(4))
                };
                let ((column, right), (row, below)) = (split(x), split(y));
                let texel = |across: i64, down: i64| {
                    let clamp = |at: i64| at.clamp(0, i64::from(SIDE).wrapping_sub(1));
                    usize::try_from(clamp(down).wrapping_mul(i64::from(SIDE)).wrapping_add(clamp(across))).ok().and_then(|at| alphas.get(at)).map(|&alpha| i64::from(alpha))
                };
                let mixed = |across: i64| Some(texel(across, row)?.wrapping_mul(4_i64.wrapping_sub(below)).wrapping_add(texel(across, row.wrapping_add(1))?.wrapping_mul(below)));
                Some(mixed(column)?.wrapping_mul(4_i64.wrapping_sub(right)).wrapping_add(mixed(column.wrapping_add(1))?.wrapping_mul(right)))
            };
            for (x, y) in (0..SIDE * 2).flat_map(|y| (0..SIDE * 2).map(move |x| (x, y))) {
                let sixteenths = sampled(x, y).and_then(|value| i32::try_from(value).ok()).ok_or_else(|| TestCaseError::fail("sampled"))?;
                prop_assert_eq!(picture.coverage(Point { x, y }), Some(Real::from_int(sixteenths) / Real::of(16.0)));
            }
        }
    }
}
