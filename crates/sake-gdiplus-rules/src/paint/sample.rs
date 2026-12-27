//! 絵を描くときの、描く先の画素と元の画素の対応。

#[cfg(test)]
mod tests;

use sake_vector::real::Real;

/// 固定小数点 16.16 の 1。
const ONE: u64 = 0x1_0000;

/// 一つの向きの、元の `source` 画素を `dest` 画素に伸び縮みさせた対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretched {
    /// 元の画素の数。
    pub source: u32,
    /// 描く先の画素の数。
    pub dest: u32,
}

impl Stretched {
    /// 描く先の端から `offset` 番目の画素が写す、最近傍の元の画素。一画素の進みは `source / dest` を 16.16 の固定小数点に
    /// 四捨五入した値で、`offset` 倍に半分を足して整数部を取る。描く先か元の外なら `None` (guest/gdipdi.golden)。
    #[must_use]
    pub fn nearest(self, offset: i64) -> Option<u32> {
        let offset = u64::try_from(offset).ok().filter(|offset| *offset < u64::from(self.dest))?;
        let twice = u64::from(self.source).saturating_mul(2 * ONE).saturating_add(u64::from(self.dest));
        let step = twice.checked_div(u64::from(self.dest).saturating_mul(2))?;
        let at = offset.saturating_mul(step).saturating_add(ONE / 2) / ONE;
        u32::try_from(at).ok().filter(|at| *at < self.source)
    }

    /// 伸び縮みがあるか。
    #[must_use]
    pub const fn scales(self) -> bool {
        self.source != self.dest
    }
}

/// 一つの向きの、描く先の始まりと対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 描く先の始まりの画素。
    pub corner: i32,
    /// 元と描く先の画素の数。
    pub stretched: Stretched,
}

impl Span {
    /// 描く先の画素 `pixel` が写す元の画素。始まりより前と、外は `None`。
    #[must_use]
    pub fn source_of(self, pixel: u32) -> Option<u32> {
        self.stretched.nearest(i64::from(pixel).saturating_sub(i64::from(self.corner)))
    }
}

/// 長方形 (x, y, 幅, 高さ) の四つが整数なら、その整数。
#[must_use]
pub fn whole_rect(rect: [Real; 4]) -> Option<[i32; 4]> {
    let whole = |value: Real| {
        let near = value.to_int().cast_signed();
        Real::from_int(near).equals(value).then_some(near)
    };
    let [left, top, width, height] = rect;
    Some([whole(left)?, whole(top)?, whole(width)?, whole(height)?])
}
