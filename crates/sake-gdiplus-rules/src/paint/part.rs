//! 双三次と高品質の補間で、絵の一部を元の範囲にした時の、元の画素の拾い方 (guest/gdiphqp.golden)。
//!
//! 横は範囲の外の画素も絵からそのまま拾う。縦は、範囲の上下に核の半径だけ足した帯を一つの絵とみなし、
//! 帯の外は折り返す (折り返しの指定が無ければ透明)。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};

use crate::paint::turned::Source;
use crate::paint::wrap::Wrap;

/// 元の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 範囲の左上の画素。
    pub origin: Point<i32>,
    /// 範囲の高さ。
    pub height: u32,
    /// 核の半径。
    pub radius: u32,
}

/// 元の範囲の周りに、絵が `radius` 画素以上あるか。無い形の拾い方は分かっていない。
///
/// # 契約
/// - 後: 上下左右の余白が全て `radius` 以上なら真 @proptest(sake_gdiplus_rules::paint::part::tests::a_range_with_a_margin_is_surrounded)
#[must_use]
pub fn surrounded(origin: Point<i32>, extent: Size<u32>, (picture, radius): (Size<u32>, u32)) -> bool {
    let side = |at: i32, length: u32, whole: u32| {
        u32::try_from(at).is_ok_and(|at| at >= radius && at.checked_add(length).and_then(|end| end.checked_add(radius)).is_some_and(|end| end <= whole))
    };
    side(origin.x, extent.width, picture.width) && side(origin.y, extent.height, picture.height)
}

impl Part {
    /// 範囲の中の番号 `at` の画素の、絵の中の番号。帯も折り返しも使わない (双三次)。
    ///
    /// # 契約
    /// - 後: 左上を足した番号 @proptest(sake_gdiplus_rules::paint::part::tests::inside_is_the_picture_itself)
    #[must_use]
    pub fn moved(&self, at: Source) -> Source {
        Source { column: self.column(at.column), row: at.row.saturating_add(i64::from(self.origin.y)) }
    }

    /// 範囲の左端から `at` 列目の、絵の列。
    ///
    /// # 契約
    /// - 後: 左端を足した番号 @proptest(sake_gdiplus_rules::paint::part::tests::inside_is_the_picture_itself)
    #[must_use]
    pub fn column(&self, at: i64) -> i64 {
        at.saturating_add(i64::from(self.origin.x))
    }

    /// 範囲の上端から `at` 行目に拾う、絵の行。拾わなければ `None`。
    ///
    /// # 契約
    /// - 後: 拾う行は帯の中 @proptest(sake_gdiplus_rules::paint::part::tests::rows_stay_in_the_band)
    #[must_use]
    pub fn row(&self, at: i64, wrap: Option<Wrap>) -> Option<i64> {
        let radius = i64::from(self.radius);
        let band = self.height.saturating_add(self.radius.saturating_mul(2));
        let in_band = at.saturating_add(radius);
        let found = match wrap {
            Some(wrap) => i64::from(wrap.row(in_band, band)?),
            None => Some(in_band).filter(|row| (0..i64::from(band)).contains(row))?,
        };
        Some(found.saturating_sub(radius).saturating_add(i64::from(self.origin.y)))
    }
}
