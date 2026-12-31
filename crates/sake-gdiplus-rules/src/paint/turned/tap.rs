//! 一つの装置の画素が拾う元の画素と、その混ぜ方。

use crate::paint::sample::{Blend, Pair};

/// 混ぜる順と、混ぜる二つの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cross {
    /// 列の混ぜ方。
    pub across: Blend,
    /// 行の混ぜ方。
    pub down: Blend,
    /// 先に行の向きを混ぜるか (元の列の向きが装置の縦に沿う時)。
    pub down_first: bool,
    /// 読む行の最初と最後。外の行は透明。
    pub rows: (i64, i64),
}

impl Cross {
    /// 囲む四つの画素の色を `color` に聞いて混ぜた色。
    ///
    /// # 契約
    /// - 拒む: `color` の失敗
    /// - 後: 二つの向きを順に [`Blend::mix`] した色 @proptest(sake_gdiplus_rules::paint::turned::tests::a_flat_picture_stays_flat)
    pub fn mix<E>(self, mut color: impl FnMut(Source) -> Result<u32, E>) -> Result<u32, E> {
        let (column, row) = (self.across.first, self.down.first);
        let (right, below) = (column.saturating_add(1), row.saturating_add(1));
        let (first, last) = self.rows;
        let mut at = |column, row| if (first..=last).contains(&row) { color(Source { column, row }) } else { Ok(0) };
        let (top_left, top_right, bottom_left, bottom_right) = (at(column, row)?, at(right, row)?, at(column, below)?, at(right, below)?);
        Ok(if self.down_first {
            let left = self.down.mix(Pair { first: top_left, next: bottom_left });
            let right = self.down.mix(Pair { first: top_right, next: bottom_right });
            self.across.mix(Pair { first: left, next: right })
        } else {
            let top = self.across.mix(Pair { first: top_left, next: top_right });
            let bottom = self.across.mix(Pair { first: bottom_left, next: bottom_right });
            self.down.mix(Pair { first: top, next: bottom })
        })
    }
}

/// 元の絵の画素の番号。絵の外もある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// 列。
    pub column: i64,
    /// 行。
    pub row: i64,
}

/// 一つの装置の画素が拾う元の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    /// この画素を写す。
    Copy(Source),
    /// 囲む四つの画素を混ぜる。
    Mix(Cross),
    /// この位置の周りの 16 画素を双三次で混ぜる。
    Cubic(Spot),
}

/// 元の絵の中の位置 (16.16)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 列の向き。
    pub across: i64,
    /// 行の向き。
    pub down: i64,
}
