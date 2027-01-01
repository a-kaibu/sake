//! 画素の境に重ならない位置に置くビットマップを、描画先の画素に合わせて引き直す (guest/d2dfraction.golden)。
//! 画の外は透けた黒。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};

use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 置く位置の座標の大きさの限り。
const FAR: f32 = 1_000_000.0;

/// 引き直した画と、その左上が重なる画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Between {
    /// 画。元より一画素広く一画素高い。
    pub image: Image,
    /// 左上の画素。
    pub origin: [i32; 2],
}

/// 一つの軸の引き方。出力の画素 `c` は、`c + step` と次の入力の画素を `256 - weight` と `weight` で混ぜる。
#[derive(Clone, Copy)]
struct Axis {
    step: i64,
    weight: u32,
    /// 最初の画素は、画の左か上の端にちょうど当たるので描かない。
    bare: bool,
}

impl Axis {
    fn of(fraction: Real, linear: bool) -> Axis {
        if linear {
            if fraction.is_zero() {
                return Axis { step: 0, weight: 0, bare: false };
            }
            let weight = ((Real::ONE - fraction) * Real::of(256.0)).floored();
            return Axis { step: -1, weight: weight.unsigned_abs(), bare: false };
        }
        let above = !fraction.at_most(Real::HALF);
        Axis { step: if above { -1 } else { 0 }, weight: 0, bare: fraction.equals(Real::HALF) }
    }
}

/// 画素 (`x`, `y`) の値。画の外は透けた黒。
pub(crate) fn texel(image: &Image, (x, y): (i64, i64)) -> Pixel {
    let held = u32::try_from(x).ok().zip(u32::try_from(y).ok());
    held.and_then(|(x, y)| image.color(Point { x, y })).absent(Absent::PastEnd, [0; 4])
}

/// ビットマップ `image` の左上を `offset` の画素の位置に置いた画。`linear` が偽なら最も近い画素で引く。
/// 位置が大きすぎるか有限でなければ `None`。
///
/// # 契約
/// - 後: 線形は周りの 4 画素の 1/256 の重みの和の切り捨て、最も近い画素は位置を含む画素で、左と上の端にちょうど当たる画素は描かない。
///   整数の位置では元の画素のまま @test(sake_vector::between::tests::whole_positions_keep_the_picture) @test(sake::guests d2dfraction::the_default_host_matches_windows)
#[must_use]
pub fn between(image: &Image, offset: [Real; 2], linear: bool) -> Option<Between> {
    offset.iter().all(|at| at.is_finite() && at.abs().below(Real::of(FAR))).then_some(())?;
    let origin = offset.map(Real::floored);
    let [across, down] = [0, 1].map(|axis| {
        let [at, whole] = [offset.get(axis).copied().absent(Absent::PastEnd, Real::ZERO), Real::from_int(origin.get(axis).copied().absent(Absent::PastEnd, 0))];
        Axis::of(at - whole, linear)
    });
    let [width, height] = image.pixels();
    let mut made = Image::new([width.checked_add(1)?, height.checked_add(1)?], image.format())?;
    for y in 0..=height {
        for x in 0..=width {
            if (x == 0 && across.bare) || (y == 0 && down.bare) {
                continue;
            }
            let (left, top) = (i64::from(x).saturating_add(across.step), i64::from(y).saturating_add(down.step));
            let (right, below) = (left.saturating_add(1), top.saturating_add(1));
            let [fx, fy] = [across.weight, down.weight];
            let [gx, gy] = [256_u32.saturating_sub(fx), 256_u32.saturating_sub(fy)];
            let taps = [((left, top), gx.saturating_mul(gy)), ((right, top), fx.saturating_mul(gy)), ((left, below), gx.saturating_mul(fy)), ((right, below), fx.saturating_mul(fy))];
            let mut sums = [0_u32; 4];
            for (place, weight) in taps {
                for (sum, value) in sums.iter_mut().zip(texel(image, place)) {
                    *sum = sum.saturating_add(u32::from(value).saturating_mul(weight));
                }
            }
            // 切り捨てる。重みの和は 65536。
            made.paint(Point { x, y }, sums.map(|sum| {
                let [_, _, high, _] = sum.to_le_bytes();
                high
            }));
        }
    }
    Some(Between { image: made, origin })
}
