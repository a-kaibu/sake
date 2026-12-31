//! 双三次が使う元の位置。行の描く範囲の両端を変換して、その間を等しく刻む。

use sake_vector::real::Real;

use super::Axis;
use crate::paint::inverse::sixteenths;

impl Axis {
    /// 行 `row` の描く範囲 `drawn` の、列 `column` の 16.16 の位置。始まりは左端の位置を丸め、一画素の進みは
    /// 両端の位置の差を画素の数で割って丸める (guest/gdiprtb.golden)。
    pub(super) fn spanned(self, drawn: &std::ops::Range<u32>, (column, row): (u32, u32)) -> Option<i64> {
        let pixel = |value: u32| Some(Real::from_int(i32::try_from(value).ok()?));
        let along = |x: Real, y: Real| (x * Real::from_bits(self.by_x) + y * Real::from_bits(self.by_y)) + Real::from_bits(self.origin);
        let y = pixel(row)?;
        let (near, far) = (along(pixel(drawn.start)?, y), along(pixel(drawn.end)?, y));
        let count = pixel(drawn.end.checked_sub(drawn.start)?)?;
        let scaled = (far - near) * Real::of(65536.0) / count + Real::of(0.5);
        let held = scaled.below(Real::of(2.0e9)) && Real::of(-2.0e9).below(scaled);
        let step = held.then(|| i64::from(scaled.floored()))?;
        i64::from(column.checked_sub(drawn.start)?).checked_mul(step)?.checked_add(sixteenths(near)?)
    }
}
