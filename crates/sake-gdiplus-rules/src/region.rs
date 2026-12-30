//! 領域 (GpRegion) の状態と問い合わせ (guest/gdippen.golden、guest/gdipgfx.golden)。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_vector::real::Real;

use crate::bounds::bounding;
use crate::page::Page;

/// 限りの無い領域の境の長方形 (-2^22 から 2^22)。
const LIMITS: [Real; 4] = [Real::from_bits(0xca80_0000), Real::from_bits(0xca80_0000), Real::from_bits(0x4b00_0000), Real::from_bits(0x4b00_0000)];

/// 領域。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Region {
    /// 限りの無い領域。
    Everything,
    /// 長方形 (x, y, 幅, 高さ)。作る関数は値を確かめない。
    Rect([Real; 4]),
    /// 長方形 (x, y, 幅, 高さ) を合わせた所。一つも無ければ空。
    Rects(Vec<[Real; 4]>),
}


impl Region {
    /// 境の長方形 (x, y, 幅, 高さ)。
    ///
    /// # 契約
    /// - 後: 作ったときの長方形で、限りの無い領域は -2^22 から 2^22。合わせた所はそれを囲む長方形 @test(sake_gdiplus_rules::region::tests::the_bounds_and_emptiness_follow_the_rectangles)
    #[must_use]
    pub fn bounds(&self) -> [Real; 4] {
        match self {
            Region::Everything => LIMITS,
            Region::Rect(rect) => *rect,
            Region::Rects(rects) => bounding(rects),
        }
    }

    /// 描く先の単位 `page` で塗ると一つも画素が無いか。
    ///
    /// # 契約
    /// - 後: 限りの無い領域は偽。他は全ての長方形が画素を持たなければ真 @test(sake_gdiplus_rules::region::tests::the_bounds_and_emptiness_follow_the_rectangles)
    #[must_use]
    pub fn is_empty(&self, page: Page) -> bool {
        match self {
            Region::Everything => false,
            Region::Rect(rect) => page.misses(*rect),
            Region::Rects(rects) => rects.iter().all(|rect| page.misses(*rect)),
        }
    }
}
