//! MaskBlt のマスクの、転送先の画素と対応するマスクの画素。

use sake_geom::{Point, Size};

/// マスクの置き方。転送先の矩形の左上 `origin` の画素がマスクの `start` の画素に当たる (guest/gdimask.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stencil {
    /// マスクの大きさ。
    pub size: Size<u32>,
    /// 転送先の矩形の左上。
    pub origin: Point<i64>,
    /// 左上に当たるマスクの位置。
    pub start: Point<i32>,
}

impl Stencil {
    /// 転送先の画素 `at` に当たる、マスクの画素を上の行から並べた中の番号。マスクの外は `None` (背景とみなす)。
    #[must_use]
    pub fn index(&self, at: Point<i64>) -> Option<usize> {
        let x = at.x.saturating_sub(self.origin.x).saturating_add(i64::from(self.start.x));
        let y = at.y.saturating_sub(self.origin.y).saturating_add(i64::from(self.start.y));
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        if x >= self.size.width || y >= self.size.height {
            return None;
        }
        usize::try_from(y).ok()?.checked_mul(usize::try_from(self.size.width).ok()?)?.checked_add(usize::try_from(x).ok()?)
    }
}

#[cfg(test)]
mod tests;
