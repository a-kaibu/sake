//! 大きさ・向き・組の型。

use super::*;

/// em の画素の数 (横と縦)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ppem {
    /// 横。
    pub wide: u32,
    /// 縦。
    pub tall: u32,
}

impl Ppem {
    /// 横と縦が同じ大きさの、画素の数。
    #[must_use]
    pub const fn square(self) -> Option<u32> {
        if self.wide == self.tall { Some(self.tall) } else { None }
    }
}

/// 軸の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 横 (命令の始まりの向き)。
    X,
    /// 縦。
    Y,
}

/// 横と縦の値の組。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Pair<T> {
    /// 横。
    pub(super) wide: T,
    /// 縦。
    pub(super) tall: T,
}

impl<T: Copy> Pair<T> {
    /// 向きの値。
    pub(super) const fn along(self, axis: Axis) -> T {
        match axis {
            Axis::X => self.wide,
            Axis::Y => self.tall,
        }
    }

    /// 向きの値の場所。
    pub(super) const fn along_mut(&mut self, axis: Axis) -> &mut T {
        match axis {
            Axis::X => &mut self.wide,
            Axis::Y => &mut self.tall,
        }
    }
}

/// `value` × `by` / `over` に最も近い整数 (半分は上へ)。
///
/// # 契約
/// - 拒む: `over` が正でないか、溢れれば `None`
/// - 後: 最も近い整数 (半分は大きい方) @kani(gdi_bytecode_scaled)
pub(super) fn scaled(value: i64, by: i64, over: i64) -> Option<i64> {
    let doubled = value.checked_mul(by)?.checked_mul(2)?.checked_add(over)?;
    (over > 0).then(|| floor_div(doubled, over.saturating_mul(2)))
}
