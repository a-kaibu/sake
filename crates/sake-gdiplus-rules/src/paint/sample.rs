//! 絵を描くときの、描く先の画素と元の画素の対応。

#[cfg(test)]
mod tests;

use sake_vector::real::Real;

/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// 一つの向きの、元の `source` 画素を `dest` 画素に伸び縮みさせた対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretched {
    /// 元の画素の数。
    pub source: u32,
    /// 描く先の画素の数。
    pub dest: u32,
}

impl Stretched {
    /// 伸び縮みがあるか。
    #[must_use]
    pub const fn scales(self) -> bool {
        self.source != self.dest
    }

    /// 描く先の画素 `pixel` まで進んだ元の位置 (16.16 の固定小数点) を、`source × pixel / dest` の 65536 倍に四捨五入した値。
    fn scaled(self, pixel: i64) -> Option<i64> {
        let dest = i128::from(self.dest);
        let twice = i128::from(pixel).checked_mul(i128::from(self.source))?.checked_mul(i128::from(ONE).checked_mul(2)?)?.checked_add(dest)?;
        i64::try_from(twice.checked_div_euclid(dest.checked_mul(2)?)?).ok()
    }
}

/// 一つの向きの、描く先の始まりと元の範囲の始まりと対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 描く先の始まりの画素。
    pub corner: i32,
    /// 元の範囲の始まりの画素。
    pub origin: i32,
    /// 元と描く先の画素の数。
    pub stretched: Stretched,
}

impl Span {
    /// 描く先の画素 `pixel` の、元の位置 (16.16 の固定小数点)。描く先の外は `None`。
    ///
    /// 位置は画面の画素の番号に一画素の進み (`source / dest` を四捨五入した値) を掛け、始まりの画素の分を引く。始まりの分だけは
    /// 掛けてから丸めるので、始まりが右にあるほど、丸めた進みとの差が現れる (guest/gdipdl.golden)。
    fn position(self, pixel: u32) -> Option<i64> {
        let corner = i64::from(self.corner);
        let offset = i64::from(pixel).checked_sub(corner)?;
        if offset < 0 || offset >= i64::from(self.stretched.dest) {
            return None;
        }
        let step = self.stretched.scaled(1)?;
        corner.checked_add(offset)?.checked_mul(step)?.checked_sub(self.stretched.scaled(corner)?)
    }

    /// 描く先の画素 `pixel` が写す、最近傍の元の画素の番号。位置に半分を足した整数部で、元の外にもなる。描く先の外は `None`。
    #[must_use]
    pub fn nearest(self, pixel: u32) -> Option<i64> {
        let at = self.position(pixel)?.checked_add(ONE / 2)?.div_euclid(ONE);
        at.checked_add(i64::from(self.origin))
    }

    /// 縦の向きの、描く先の画素 `pixel` が写す最近傍の元の行。横と違って進みを先に丸めず、描く先の始まりからの番目に
    /// `source / dest` を掛けた値を、半分は大きい方へ丸める (guest/gdipvn.golden)。描く先の外は `None`。
    #[must_use]
    pub fn nearest_row(self, pixel: u32) -> Option<i64> {
        let offset = i64::from(pixel).checked_sub(i64::from(self.corner)).filter(|offset| (0..i64::from(self.stretched.dest)).contains(offset))?;
        let dest = i128::from(self.stretched.dest);
        let twice = i128::from(offset).checked_mul(i128::from(self.stretched.source))?.checked_mul(2)?.checked_add(dest)?;
        let at = i64::try_from(twice.checked_div(dest.checked_mul(2)?)?).ok()?;
        at.checked_add(i64::from(self.origin))
    }

    /// 元の画素の番号 `index` が、元の範囲の中か。
    #[must_use]
    pub fn covers(self, index: i64) -> bool {
        index.checked_sub(i64::from(self.origin)).is_some_and(|offset| (0..i64::from(self.stretched.source)).contains(&offset))
    }

    /// 描く先の画素 `pixel` が混ぜる、隣り合う二つの元の画素と右側の重み。描く先の外は `None`。
    #[must_use]
    pub fn blend(self, pixel: u32) -> Option<Blend> {
        let position = self.position(pixel)?;
        let [_, weight, ..] = position.to_le_bytes();
        Some(Blend { first: position.div_euclid(ONE).checked_add(i64::from(self.origin))?, weight })
    }
}

/// 隣り合う二つの画素の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 手前の画素の色。
    pub first: u32,
    /// 次の画素の色。
    pub next: u32,
}

/// 一つの向きで混ぜる二つの元の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    /// 手前の画素の番号。元の外 (-1 など) もある。
    pub first: i64,
    /// 次の画素の重み (256 分のいくつ)。
    pub weight: u8,
}

impl Blend {
    /// 二つの色を、成分ごとに重みで混ぜて四捨五入した色。
    #[must_use]
    pub fn mix(self, Pair { first, next }: Pair) -> u32 {
        let weight = u32::from(self.weight);
        let mut mixed = first.to_le_bytes();
        for (to, next) in mixed.iter_mut().zip(next.to_le_bytes()) {
            let sum = u32::from(*to).saturating_mul(256_u32.saturating_sub(weight)).saturating_add(u32::from(next).saturating_mul(weight)).saturating_add(128);
            let [_, value, ..] = sum.to_le_bytes();
            *to = value;
        }
        u32::from_le_bytes(mixed)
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
