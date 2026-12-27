//! 双三次と高品質の補間で、絵の一部を元の範囲にした時の、元の画素の拾い方 (guest/gdiphqp.golden)。
//!
//! 横は範囲の外の画素も絵からそのまま拾い、絵の外は絵の端で折り返す。縦は、範囲の上下に核の半径だけ足して絵の中に
//! 切り詰めた帯を一つの絵とみなし、帯の外は折り返す (折り返しの指定が無ければ透明)。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};

use crate::paint::stretch::Kernel;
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
    /// 絵の高さ。
    pub limit: u32,
}

/// 絵の中の元の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    /// 範囲の左上の画素。
    pub origin: Point<i32>,
    /// 範囲の大きさ。
    pub extent: Size<u32>,
    /// 絵の大きさ。
    pub picture: Size<u32>,
}

/// 折り返し指定の番号のうち、繰り返しと、両方の反転。
const TILE: u32 = 0;
const FLIP_XY: u32 = 3;

impl Cut {
    /// 範囲の周りに、絵が `radius` 画素以上あるか。
    fn surrounded(&self, radius: u32) -> bool {
        let side = |at: i32, length: u32, whole: u32| {
            u32::try_from(at).is_ok_and(|at| at >= radius && at.checked_add(length).and_then(|end| end.checked_add(radius)).is_some_and(|end| end <= whole))
        };
        side(self.origin.x, self.extent.width, self.picture.width) && side(self.origin.y, self.extent.height, self.picture.height)
    }

    /// この範囲の拾い方を測ってあるか。`kernel` は高品質の補間の核で、`None` は双三次。
    ///
    /// 周りに核の半径だけの画素がある形は、どの指定でも測った。絵の端に寄った形は、双三次は指定なし・繰り返し・両方の
    /// 反転、高品質の双一次は指定なしと両方の反転を測った。
    ///
    /// # 契約
    /// - 後: 絵からはみ出る範囲は偽 @proptest(sake_gdiplus_rules::paint::part::tests::a_range_outside_the_picture_is_not_measured)
    /// - 後: 周りに画素がある範囲は真 @proptest(sake_gdiplus_rules::paint::part::tests::a_range_with_a_margin_is_measured)
    #[must_use]
    pub fn measured(&self, kernel: Option<Kernel>, wrap: Option<Wrap>) -> bool {
        if self.surrounded(kernel.map(Kernel::radius).absent(Absent::Omitted, Kernel::Cubic.radius())) {
            return true;
        }
        let mode = wrap.map(|wrap| wrap.mode);
        self.surrounded(0)
            && match kernel {
                None => matches!(mode, None | Some(TILE | FLIP_XY)),
                Some(Kernel::Tent) => matches!(mode, None | Some(FLIP_XY)),
                Some(Kernel::Cubic) => false,
            }
    }
}

impl Part {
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
    /// - 後: 拾う行は帯の中で、絵の中 @proptest(sake_gdiplus_rules::paint::part::tests::rows_stay_in_the_band)
    #[must_use]
    pub fn row(&self, at: i64, wrap: Option<Wrap>) -> Option<i64> {
        let (top, radius) = (i64::from(self.origin.y), i64::from(self.radius));
        let low = top.saturating_sub(radius).max(0);
        let high = top.saturating_add(i64::from(self.height)).saturating_add(radius).min(i64::from(self.limit));
        let row = at.saturating_add(top);
        match wrap {
            Some(wrap) => {
                let band = u32::try_from(high.saturating_sub(low)).ok()?;
                Some(low.saturating_add(i64::from(wrap.row(row.saturating_sub(low), band)?)))
            }
            None => Some(row).filter(|row| (low..high).contains(row)),
        }
    }
}
