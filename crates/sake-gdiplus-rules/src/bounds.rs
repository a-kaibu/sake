//! 長方形と、長さと画素の間の換算。長方形は [左, 上, 幅, 高さ]、端の並びは [左, 上, 右, 下]。

use crate::grid::first_pixel;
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

    /// 長方形 `rect` の、画素の境へ切り上げた端の並び。
    #[must_use]
    pub fn pixel_ends(self, rect: [Real; 4]) -> [i32; 4] {
        let [left, top, width, height] = rect.map(|value| value * self.0);
        [left, top, left + width, top + height].map(first_pixel)
    }
}
