//! 長方形と、長さと画素の間の換算。長方形は [左, 上, 幅, 高さ]、端の並びは [左, 上, 右, 下]。

use crate::grid::first_pixel;
use crate::Point;
use crate::matrix::Matrix;
use sake_vector::real::Real;

#[cfg(test)]
mod tests;

/// 長方形 `rects` を全て含む長方形。一つも無ければ全て 0。
///
/// # 契約
/// - 後: 左上の最も小さい所から、右下の最も大きい所まで @test(sake::guests gdiprange::the_default_host_matches_windows) @test(a_rectangle_bounds_itself)
///
/// 篩型で絞らない: 長方形はどの値でも
#[must_use]
pub fn bounding(rects: &[[Real; 4]]) -> [Real; 4] {
    let mut rects = rects.iter();
    let Some(&[x, y, width, height]) = rects.next() else { return [Real::ZERO; 4] };
    if rects.len() == 0 {
        return [x, y, width, height];
    }
    let (mut left, mut top, mut right, mut bottom) = (x, y, x + width, y + height);
    for &[x, y, width, height] in rects {
        (left, top) = (left.smaller(x), top.smaller(y));
        (right, bottom) = (right.larger(x + width), bottom.larger(y + height));
    }
    [left, top, right - left, bottom - top]
}

/// 描く先の長さ 1 の画素の数。
#[derive(Clone, Copy, Debug)]
pub struct PerUnit(pub Real);

impl PerUnit {
    /// 画素の端の並び `ends` の、描く先の長さの長方形。
    #[must_use]
    pub fn rect_of(self, [left, top, right, bottom]: [Real; 4]) -> [Real; 4] {
        let dots = self.0;
        [left / dots, top / dots, (right - left) / dots, (bottom - top) / dots]
    }

    /// 描く先の長さの値の並びを、画素にしたもの。
    #[must_use]
    pub fn scaled<const N: usize>(self, values: [Real; N]) -> [Real; N] {
        values.map(|value| value * self.0)
    }

    /// 変換 `world` で移した長方形 `rect` の四隅を、画素にしたもの。左上から時計回り。
    #[must_use]
    pub fn corners(self, world: &Matrix, [x, y, width, height]: [Real; 4]) -> [Point; 4] {
        [(x, y), (x + width, y), (x + width, y + height), (x, y + height)].map(|(x, y)| {
            let moved = world.point(Point { x, y });
            Point { x: moved.x * self.0, y: moved.y * self.0 }
        })
    }

    /// 長さ `step` を変換 `world` の拡大で移して、画素にしたもの。
    #[must_use]
    pub fn step(self, world: &Matrix, step: Point) -> Point {
        let [m11, _, _, m22, ..] = world.elements();
        Point { x: step.x * m11 * self.0, y: step.y * m22 * self.0 }
    }

    /// 長方形 `rect` の、画素の境へ切り上げた端の並び。
    #[must_use]
    pub fn pixel_ends(self, rect: [Real; 4]) -> [i32; 4] {
        let [left, top, width, height] = self.scaled(rect);
        [left, top, left + width, top + height].map(first_pixel)
    }
}
